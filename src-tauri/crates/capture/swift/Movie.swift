import AVFoundation
import VideoToolbox

struct Failure: LocalizedError {
    let errorDescription: String?
    init(_ message: String) { errorDescription = message }
}

/// The MP4 file: HEVC video and one AAC track.
final class Movie {
    private let writer: AVAssetWriter
    private let video: AVAssetWriterInput
    private let audio: AVAssetWriterInput
    private let adaptor: AVAssetWriterInputPixelBufferAdaptor
    private let audioFormat: CMAudioFormatDescription
    private var audioQueue: [CMSampleBuffer] = []
    private var audioPosition = 0
    private(set) var lastVideoTime = -1.0

    var failure: Error? { writer.status == .failed ? (writer.error ?? Failure(tr("unknown error", "lỗi không rõ"))) : nil }
    var takesVideo: Bool { flushAudio(); return video.isReadyForMoreMediaData }
    var takesAudio: Bool { audioQueue.isEmpty && audio.isReadyForMoreMediaData }
    var ready: Bool { video.isReadyForMoreMediaData && audio.isReadyForMoreMediaData && audioQueue.isEmpty }

    /// `live`: what comes faster than it can be written is dropped.
    init(url: URL, width: Int, height: Int, live: Bool = true) throws {
        writer = try AVAssetWriter(outputURL: url, fileType: .mp4)
        // The file stays readable up to the last fragment if the app crashes.
        writer.movieFragmentInterval = CMTime(seconds: 5, preferredTimescale: 600)
        video = AVAssetWriterInput(mediaType: .video, outputSettings: [
            AVVideoCodecKey: AVVideoCodecType.hevc,
            AVVideoWidthKey: width,
            AVVideoHeightKey: height,
            AVVideoColorPropertiesKey: [
                AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2,
                AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2,
                AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2,
            ],
            AVVideoCompressionPropertiesKey: [
                AVVideoAverageBitRateKey: 800_000,
                // The average alone is exceeded a lot by hard content. Bytes, then seconds: 900 kbit/s over 10 s.
                kVTCompressionPropertyKey_DataRateLimits as String: [1_125_000, 10],
                AVVideoExpectedSourceFrameRateKey: 10,
                AVVideoMaxKeyFrameIntervalDurationKey: 10,
                AVVideoAllowFrameReorderingKey: false,
            ],
        ])
        audio = AVAssetWriterInput(mediaType: .audio, outputSettings: [
            AVFormatIDKey: kAudioFormatMPEG4AAC,
            AVSampleRateKey: mixRate,
            AVNumberOfChannelsKey: 1,
            AVEncoderBitRateKey: 64_000,
        ])
        video.expectsMediaDataInRealTime = live
        audio.expectsMediaDataInRealTime = live
        adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: video)
        audioFormat = AVAudioFormat(standardFormatWithSampleRate: mixRate, channels: 1)!.formatDescription
        writer.add(video)
        writer.add(audio)
        guard writer.startWriting() else { throw writer.error ?? Failure(tr("unknown error", "lỗi không rõ")) }
        writer.startSession(atSourceTime: .zero)
    }

    /// A frame is skipped when the encoder is busy; the caller repeats the latest frame later.
    func append(_ frame: CVPixelBuffer, at time: Double) {
        guard writer.status == .writing, video.isReadyForMoreMediaData else { return }
        let time = max(time, lastVideoTime + 0.01, 0)
        if adaptor.append(frame, withPresentationTime: CMTime(seconds: time, preferredTimescale: 1000)) { lastVideoTime = time }
    }

    /// Audio is never skipped: it waits in memory while the encoder is busy.
    func append(_ samples: [Float]) {
        guard !samples.isEmpty else { return }
        var timing = CMSampleTimingInfo(
            duration: CMTime(value: 1, timescale: CMTimeScale(mixRate)),
            presentationTimeStamp: CMTime(value: CMTimeValue(audioPosition), timescale: CMTimeScale(mixRate)),
            decodeTimeStamp: .invalid)
        audioPosition += samples.count
        let bytes = samples.count * MemoryLayout<Float>.size
        var block: CMBlockBuffer?
        var sample: CMSampleBuffer?
        CMBlockBufferCreateWithMemoryBlock(
            allocator: nil, memoryBlock: nil, blockLength: bytes, blockAllocator: nil, customBlockSource: nil,
            offsetToData: 0, dataLength: bytes, flags: kCMBlockBufferAssureMemoryNowFlag, blockBufferOut: &block)
        guard let block else { return }
        CMBlockBufferReplaceDataBytes(with: samples, blockBuffer: block, offsetIntoDestination: 0, dataLength: bytes)
        CMSampleBufferCreateReady(
            allocator: nil, dataBuffer: block, formatDescription: audioFormat, sampleCount: samples.count,
            sampleTimingEntryCount: 1, sampleTimingArray: &timing, sampleSizeEntryCount: 1,
            sampleSizeArray: [MemoryLayout<Float>.size], sampleBufferOut: &sample)
        if let sample { audioQueue.append(sample) }
        flushAudio()
    }

    func flushAudio() {
        while let next = audioQueue.first, writer.status == .writing, audio.isReadyForMoreMediaData {
            audio.append(next)
            audioQueue.removeFirst()
        }
    }

    func finish(at end: Double, lastFrame: CVPixelBuffer) throws {
        poll { self.video.isReadyForMoreMediaData }
        // This frame lasts until the end of the session, so the video is as long as the meeting.
        append(lastFrame, at: end - 0.1)
        if writer.status == .writing { video.markAsFinished() }
        poll { self.flushAudio(); return self.audioQueue.isEmpty }
        if writer.status == .writing {
            audio.markAsFinished()
            writer.endSession(atSourceTime: CMTime(seconds: end, preferredTimescale: 1000))
            let done = DispatchSemaphore(value: 0)
            writer.finishWriting { done.signal() }
            guard done.wait(timeout: .now() + 60) == .success else { throw Failure(tr("timed out", "hết thời gian chờ")) }
        }
        if writer.status != .completed { throw writer.error ?? Failure(tr("unknown error", "lỗi không rõ")) }
    }

    func waitForAudio() { poll { self.flushAudio(); return self.audioQueue.isEmpty } }

    /// Deletes the file: only for one that is not wanted.
    func cancel() { writer.cancelWriting() }

    private func poll(_ condition: () -> Bool) {
        let limit = Date().addingTimeInterval(10)
        while writer.status == .writing, !condition(), Date() < limit { usleep(2_000) }
    }
}

/// 420v, the format the encoder and ScreenCaptureKit use. Black until something is drawn in it.
func makeFrame(width: Int, height: Int) -> CVPixelBuffer {
    var frame: CVPixelBuffer?
    CVPixelBufferCreate(nil, width, height, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
                        [kCVPixelBufferIOSurfacePropertiesKey: [:]] as CFDictionary, &frame)
    let buffer = frame!
    CVPixelBufferLockBaseAddress(buffer, [])
    memset(CVPixelBufferGetBaseAddressOfPlane(buffer, 0), 16, CVPixelBufferGetBytesPerRowOfPlane(buffer, 0) * height)
    memset(CVPixelBufferGetBaseAddressOfPlane(buffer, 1), 128,
           CVPixelBufferGetBytesPerRowOfPlane(buffer, 1) * CVPixelBufferGetHeightOfPlane(buffer, 1))
    CVPixelBufferUnlockBaseAddress(buffer, [])
    return buffer
}
