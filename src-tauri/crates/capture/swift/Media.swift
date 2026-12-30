// Files the user already has. The original is only ever read.
import AVFoundation

// The calls that block are deprecated in favor of async ones. Those would link the Swift concurrency library, which a Rust
// program does not find when it starts, and every caller here is a Rust thread that may block.

struct Media {
    struct Info: Encodable {
        let video: Bool, duration: Double
        /// WebKit and WebView2 play it as it is.
        let plays: Bool
    }

    let asset: AVURLAsset
    let audio: AVAssetTrack
    /// None too when macOS cannot decode the picture: the sound is still worth having.
    let video: AVAssetTrack?
    let info: Info

    init(_ url: URL) throws {
        // Without this the length of an MP3 is a guess.
        let asset = AVURLAsset(url: url, options: [AVURLAssetPreferPreciseDurationAndTimingKey: true])
        do {
            if asset.hasProtectedContent { throw Self.protected }
            if Self.isLongAVI(url) { throw Failure(tr("macOS can only read the beginning of this AVI file. Convert it to MP4 first.", "macOS chỉ đọc được phần đầu của tệp AVI này. Hãy đổi sang MP4 trước.")) }
            // What a player plays: the first track that is on.
            let sounds = asset.tracks(withMediaType: .audio)
            var failure: NSError?
            if asset.statusOfValue(forKey: "tracks", error: &failure) == .failed { throw failure ?? Self.unreadable }
            guard let audio = sounds.first(where: \.isEnabled) ?? sounds.first else { throw Failure(tr("This file has no sound that can be read, so there is nothing to transcribe.", "Tệp này không có tiếng nào đọc được, nên không có gì để chép lời.")) }
            let video = asset.tracks(withMediaType: .video).first(where: \.isDecodable)
            let duration = asset.duration.seconds
            guard duration.isFinite, duration > 0 else { throw Self.unreadable }
            let soundFormat = (audio.formatDescriptions as? [CMFormatDescription])?.first?.mediaSubType
            let aac: [CMFormatDescription.MediaSubType] = [.mpeg4AAC, .mpeg4AAC_HE, .mpeg4AAC_HE_V2]
            let brand = Self.brand(url)
            let hasAAC = soundFormat.map(aac.contains) == true
            let pictureFormat = (video?.formatDescriptions as? [CMFormatDescription])?.first?.mediaSubType
            // WebKit opens more kinds, but plays some of them without their sound (PCM in a video). The app's web server
            // tells the kind of a sound file by these brands; a video goes by its name.
            let plays = hasAAC && (video != nil ? asset.isPlayable && brand != nil && [.h264, .hevc].contains(pictureFormat)
                                                : ["M4A ", "mp41", "mp42", "isom"].contains(brand))
            (self.asset, self.audio, self.video) = (asset, audio, video)
            info = Info(video: video != nil, duration: duration, plays: plays)
        } catch let failure as Failure {
            throw failure
        } catch { throw Self.explain(error) }
    }

    /// Of an MP4, M4A or MOV file.
    private static func brand(_ url: URL) -> String? {
        guard let file = try? FileHandle(forReadingFrom: url), let head = try? file.read(upToCount: 12), head.count == 12,
              head[4..<8].elementsEqual("ftyp".utf8) else { return nil }
        return String(decoding: head[8..<12], as: UTF8.self)
    }

    /// Over 1 GB, AVI goes on in further parts, which macOS leaves out without an error.
    private static func isLongAVI(_ url: URL) -> Bool {
        guard let file = try? FileHandle(forReadingFrom: url), let head = try? file.read(upToCount: 12), head.count == 12,
              head[0..<4].elementsEqual("RIFF".utf8), head[8..<12].elementsEqual("AVI ".utf8) else { return false }
        let end = head[4..<8].reversed().reduce(UInt64(0)) { $0 << 8 | UInt64($1) } + 8
        guard (try? file.seek(toOffset: end + end % 2)) != nil, let next = try? file.read(upToCount: 4) else { return false }
        return next.elementsEqual("RIFF".utf8)
    }

    static var unreadable: Failure {
        Failure(tr("This file cannot be opened. It may be damaged, or of a kind that macOS cannot play. MP4, MOV, M4A, MP3 and WAV work.",
                   "Không mở được tệp này. Tệp có thể bị hỏng, hoặc thuộc loại macOS không phát được. Các loại dùng được: MP4, MOV, M4A, MP3, WAV."))
    }
    private static var protected: Failure {
        Failure(tr("This file is protected against copying, so it cannot be transcribed.", "Tệp này có bảo vệ bản quyền nên không chép lời được."))
    }

    static func explain(_ error: Error) -> Failure {
        let error = error as NSError
        NSLog("recap: \(error.domain) \(error.code)")
        if error.domain == AVFoundationErrorDomain, let code = AVError.Code(rawValue: error.code) {
            switch code {
            case .contentIsProtected, .contentIsNotAuthorized, .applicationIsNotAuthorized: return protected
            case .diskFull: return Failure(tr("The disk is full.", "Ổ đĩa đã đầy."))
            default: return unreadable
            }
        }
        return Failure(error.localizedDescription)
    }
}

/// Silence that a file only notes as one long packet. macOS decodes the packets one after the other and leaves it out, so
/// everything after it would come too early.
struct Gap {
    /// Seconds in the decoded sound, where it is missing.
    let at: Double
    let length: Double

    /// As for the timeline: shorter ones are only inexact times.
    private static let shortest = 0.02

    /// Looks at the times of the packets, which are in the index of the file: nothing is decoded.
    static func all(in track: AVAssetTrack) -> [Gap] {
        // A file that was cut together from several parts has times of its own for each.
        let segments = ((track.segments as [Any]?) ?? []).compactMap { $0 as? AVAssetTrackSegment }.filter { !$0.isEmpty }
        guard track.canProvideSampleCursors, segments.count == 1, let map = segments.first?.timeMapping,
              abs(map.source.duration.seconds - map.target.duration.seconds) < shortest,
              let format = (track.formatDescriptions as? [CMFormatDescription])?.first?.audioStreamBasicDescription,
              format.mFramesPerPacket > 0, format.mSampleRate > 0,
              let cursor = track.makeSampleCursorAtFirstSampleInDecodeOrder() else { return [] }
        let packet = Double(format.mFramesPerPacket) / format.mSampleRate
        var gaps: [Gap] = [], missing = 0.0, packets = 0
        var time = cursor.presentationTimeStamp.seconds
        while time.isFinite, let ahead = cursor.copy() as? AVSampleCursor {
            let count = Int(ahead.stepInDecodeOrder(byCount: 1024))
            if count <= 0 { break }
            packets += count
            let end = ahead.presentationTimeStamp.seconds
            if end - time - Double(count) * packet > shortest {
                for _ in 0..<count {
                    guard cursor.stepInDecodeOrder(byCount: 1) == 1 else { break }
                    let next = cursor.presentationTimeStamp.seconds, length = next - time - packet
                    // What is before the start of the track is not played.
                    if length > shortest, time + packet >= map.source.start.seconds {
                        gaps.append(Gap(at: time + packet - missing - map.source.start.seconds + map.target.start.seconds, length: length))
                        missing += length
                    }
                    time = next
                }
            } else {
                _ = cursor.stepInDecodeOrder(byCount: Int64(count))
                time = end
            }
        }
        // Then the packets are longer than the file says, and nothing is missing.
        return gaps.count * 2 > packets ? [] : gaps
    }
}

/// The sound of a file on its own timeline: continuous from 0, holes are silence. 48 kHz mono.
final class Sound {
    /// A piece this many seconds after the end of the file has a broken time, which must not become hours of silence.
    private static let slack = 30.0
    private let reader: AVAssetReader
    private let output: AVAssetReaderTrackOutput
    private let duration: Double
    private var timeline: TrackTimeline!
    private var gaps: ArraySlice<Gap>
    /// Seconds missing so far, and how many of them the times of the decoder include.
    private var late = 0.0, noticed = 0.0
    /// Where the latest decoded sound ended, without any gap.
    private var decoded = 0.0
    /// Read and not on the timeline yet.
    private var waiting: [(samples: [Float], time: Double)] = []
    /// What the latest piece is at 16 kHz.
    private(set) var pcm: [Float] = []
    /// A copy to listen to.
    private let copy: AVAudioFile?

    init(_ media: Media, copy: URL? = nil) throws {
        do {
            reader = try AVAssetReader(asset: media.asset)
            output = AVAssetReaderTrackOutput(track: media.audio, outputSettings: [
                AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: mixRate, AVNumberOfChannelsKey: 1,
                AVLinearPCMBitDepthKey: 32, AVLinearPCMIsFloatKey: true, AVLinearPCMIsBigEndianKey: false, AVLinearPCMIsNonInterleaved: false,
            ])
            output.alwaysCopiesSampleData = false
            guard reader.canAdd(output) else { throw Media.unreadable }
            self.copy = try copy.map {
                try AVAudioFile(forWriting: $0, settings: [
                    AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: mixRate, AVNumberOfChannelsKey: 1, AVEncoderBitRateKey: 64_000,
                ], commonFormat: .pcmFormatFloat32, interleaved: false)
            }
            duration = media.info.duration
            gaps = Gap.all(in: media.audio)[...]
            reader.add(output)
            guard reader.startReading() else { throw reader.error ?? Media.unreadable }
        } catch let failure as Failure {
            throw failure
        } catch { throw Media.explain(error) }
        timeline = TrackTimeline { [unowned self] in pcm += $0 }
    }

    /// About a second at a time; nil at the end.
    func next() throws -> [Float]? {
        pcm = []
        while timeline.unmixed.count < Int(mixRate) {
            if let (samples, time) = waiting.first {
                // A long silence comes in pieces, too.
                if time * mixRate - Double(timeline.written) > 2 * mixRate {
                    timeline.fill(to: timeline.written + Int(mixRate))
                } else {
                    timeline.push(samples, at: time)
                    waiting.removeFirst()
                }
                continue
            }
            guard let sample = output.copyNextSampleBuffer() else {
                if reader.status == .failed { throw Media.explain(reader.error ?? Media.unreadable) }
                break
            }
            let time = sample.presentationTimeStamp.seconds
            guard let samples = Self.floats(sample), time.isFinite, time - noticed + late < max(duration, Double(timeline.written) / mixRate) + Self.slack else { continue }
            place(samples, at: time)
        }
        let piece = timeline.take(timeline.unmixed.count)
        if piece.isEmpty { return nil }
        if let copy { try write(piece, to: copy) }
        return piece
    }

    /// `time` is the decoder's. Cuts the sound where some is missing and moves the rest to where it belongs.
    private func place(_ samples: [Float], at time: Double) {
        var samples = samples, time = time - noticed
        // The decoder left room for this one itself.
        if let gap = gaps.first, time - decoded > gap.length / 2, abs(gap.at - decoded) < 0.1 {
            noticed += gap.length
            time -= gap.length
        }
        decoded = time + Double(samples.count) / mixRate
        while let gap = gaps.first, gap.at < decoded {
            gaps.removeFirst()
            guard time + late + gap.length < duration + Self.slack else { continue }
            let count = min(max(Int(((gap.at - time) * mixRate).rounded()), 0), samples.count)
            if count > 0 { waiting.append((Array(samples[..<count]), time + late)) }
            samples.removeFirst(count)
            time += Double(count) / mixRate
            late += gap.length
        }
        if !samples.isEmpty { waiting.append((samples, time + late)) }
    }

    func close() { copy?.close() }
    func cancel() { reader.cancelReading() }

    private func write(_ piece: [Float], to file: AVAudioFile) throws {
        guard let buffer = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: AVAudioFrameCount(piece.count)) else { throw Media.unreadable }
        buffer.frameLength = buffer.frameCapacity
        piece.withUnsafeBufferPointer { buffer.floatChannelData![0].update(from: $0.baseAddress!, count: piece.count) }
        do { try file.write(from: buffer) } catch { throw Failure(tr("Could not save the sound: \(error.localizedDescription)", "Không lưu được âm thanh: \(error.localizedDescription)")) }
    }

    private static func floats(_ sample: CMSampleBuffer) -> [Float]? {
        guard let data = sample.dataBuffer, data.dataLength > 0 else { return nil }
        var out = [Float](repeating: 0, count: data.dataLength / 4)
        let status = out.withUnsafeMutableBytes { CMBlockBufferCopyDataBytes(data, atOffset: 0, dataLength: $0.count, destination: $0.baseAddress!) }
        return status == noErr ? out : nil
    }
}

/// The picture of a file the right way up, `rate` times a second whatever the file has.
final class Frames {
    private let reader: AVAssetReader
    private let output: AVAssetReaderVideoCompositionOutput
    let width: Int, height: Int

    init(_ media: Media, rate: CMTime, limit: Double) throws {
        guard let track = media.video else { throw Media.unreadable }
        do {
            let asset = media.asset
            let composition = AVMutableVideoComposition(propertiesOf: asset)
            let size = composition.renderSize, scale = min(1, limit / max(size.width, size.height, 1))
            guard size.width >= 2, size.height >= 2 else { throw Media.unreadable }
            (width, height) = (max(Int(size.width * scale) & ~1, 2), max(Int(size.height * scale) & ~1, 2))
            composition.sourceTrackIDForFrameTiming = kCMPersistentTrackID_Invalid
            composition.frameDuration = rate
            // Also brings the bright colors of a phone's HDR video into the usual range.
            composition.colorPrimaries = AVVideoColorPrimaries_ITU_R_709_2
            composition.colorTransferFunction = AVVideoTransferFunction_ITU_R_709_2
            composition.colorYCbCrMatrix = AVVideoYCbCrMatrix_ITU_R_709_2
            reader = try AVAssetReader(asset: asset)
            output = AVAssetReaderVideoCompositionOutput(videoTracks: [track], videoSettings: [
                kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
                kCVPixelBufferWidthKey as String: width, kCVPixelBufferHeightKey as String: height,
            ])
            output.videoComposition = composition
            output.alwaysCopiesSampleData = false
            guard reader.canAdd(output) else { throw Media.unreadable }
            reader.add(output)
            guard reader.startReading() else { throw reader.error ?? Media.unreadable }
        } catch let failure as Failure {
            throw failure
        } catch { throw Media.explain(error) }
    }

    /// nil at the end.
    func next() throws -> (frame: CVPixelBuffer, time: Double)? {
        while let sample = output.copyNextSampleBuffer() {
            if let frame = sample.imageBuffer, sample.presentationTimeStamp.seconds.isFinite { return (frame, max(0, sample.presentationTimeStamp.seconds)) }
        }
        if reader.status == .failed { throw Media.explain(reader.error ?? Media.unreadable) }
        return nil
    }

    func cancel() { reader.cancelReading() }
}

/// Is told how far the work is, in seconds of the file; false ends it.
typealias GoOn = (Double) -> Bool

extension Media {
    /// The same screenshots as when recording.
    func screenshots(in dir: URL, goOn: GoOn) throws {
        let frames = try Frames(self, rate: CMTime(seconds: Shots.interval, preferredTimescale: 600), limit: 1920)
        defer { frames.cancel() }
        let shots = Shots(dir: dir)
        while let (frame, time) = try autoreleasepool(invoking: { try frames.next() }) {
            guard goOn(time) else { return }
            shots.check(frame, at: time)
            // One at a time: pictures are large.
            shots.wait()
        }
    }

    /// Writes it again the way recordings are written.
    func convert(to url: URL, goOn: GoOn) throws {
        let sound = try Sound(self), frames = try Frames(self, rate: CMTime(value: 1, timescale: 10), limit: 1920)
        let movie: Movie
        do { movie = try Movie(url: url, width: frames.width, height: frames.height, live: false) } catch { throw Self.explain(error) }
        var done = false
        defer {
            sound.cancel()
            frames.cancel()
            if !done { movie.cancel() }
        }
        var heard = 0.0, ended = false, last: CVPixelBuffer?
        func hear() {
            // Whether damaged sound matters is for the one who transcribes it to say.
            var piece = ended ? nil : autoreleasepool { try? sound.next() }
            // The writer waits for sound as long as there are pictures.
            if piece == nil { (piece, ended) = ([Float](repeating: 0, count: Int(mixRate)), true) }
            guard let piece else { return }
            heard += Double(piece.count) / mixRate
            movie.append(piece)
        }
        // After a damaged part the picture stands still.
        while let (frame, time) = try autoreleasepool(invoking: { last == nil ? try frames.next() : (try? frames.next()) ?? nil }) {
            guard goOn(time) else { return }
            while heard < time + 1 { hear() }
            // The writer takes pictures only as long as the sound keeps up.
            while !movie.takesVideo {
                if let error = movie.failure { throw Self.explain(error) }
                guard goOn(time) else { return }
                if movie.takesAudio { hear() } else { usleep(1_000) }
            }
            movie.append(frame, at: time)
            last = frame
        }
        while !ended {
            guard goOn(heard) else { return }
            hear()
            movie.waitForAudio()
        }
        guard let last else { throw Self.unreadable }
        do { try movie.finish(at: max(info.duration, 0.1), lastFrame: last) } catch { throw Self.explain(error) }
        done = true
    }
}
