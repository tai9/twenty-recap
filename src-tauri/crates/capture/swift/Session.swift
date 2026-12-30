import AVFoundation
import Accelerate

typealias EventCallback = @convention(c) (UnsafeMutableRawPointer?, Int32, UnsafePointer<Float>?, Int, UnsafePointer<CChar>?) -> Void

/// Events leave on their own queue, so a slow receiver never holds up the recording.
struct Events {
    enum Kind: Int32 { case mic = 0, system, interrupted }
    let context: UnsafeMutableRawPointer?
    let callback: EventCallback
    let queue = DispatchQueue(label: "recap.events", qos: .userInitiated)

    func audio(_ kind: Kind, _ pcm: [Float]) {
        queue.async { [context, callback] in callback(context, kind.rawValue, pcm, pcm.count, nil) }
    }

    func interrupted(_ message: String) {
        queue.async { [context, callback] in callback(context, Kind.interrupted.rawValue, nil, 0, message) }
    }
}

/// Puts frames and audio from any source on one timeline and writes the outputs. Knows nothing about ScreenCaptureKit.
/// Times are seconds on the source clock. Everything except `finish` runs on `queue`.
final class Session {
    /// A source further behind than this counts as silent, so that it cannot hold up the file.
    private static let patience = 1.0

    let queue = DispatchQueue(label: "recap.session", qos: .userInitiated)
    let events: Events
    let movie: Movie
    private let shots: Shots
    private let system: TrackTimeline
    private var mic: TrackTimeline?
    private var mixed = 0
    private var start: Double?
    private var frozen: Double?
    private var finished = false
    private var frame: CVPixelBuffer?
    private let black: CVPixelBuffer
    private var lastShotCheck = -Double.infinity

    init(video: URL, shotsDir: URL, width: Int, height: Int, events: Events) throws {
        self.events = events
        guard !FileManager.default.fileExists(atPath: video.path) else {
            throw Failure(tr("There is already a video where this meeting is saved, so it was not overwritten.", "Đã có sẵn một video ở chỗ lưu cuộc họp này, nên không ghi đè."))
        }
        do {
            try FileManager.default.createDirectory(at: video.deletingLastPathComponent(), withIntermediateDirectories: true)
            try FileManager.default.createDirectory(at: shotsDir, withIntermediateDirectories: true)
            movie = try Movie(url: video, width: width, height: height)
        } catch {
            throw Failure(tr("Could not create the video file: \(error.localizedDescription)", "Không tạo được file video: \(error.localizedDescription)"))
        }
        shots = Shots(dir: shotsDir)
        black = makeFrame(width: width, height: height)
        system = TrackTimeline { events.audio(.system, $0) }
    }

    private var active: Bool { start != nil && frozen == nil && !finished }

    /// `time` becomes 0 in the video, the audio and the screenshot names.
    func begin(at time: Double, mic hasMic: Bool) {
        start = time
        if hasMic { mic = TrackTimeline { [events] in events.audio(.mic, $0) } }
        if let frame { movie.append(frame, at: 0) }
    }

    func push(frame new: CVPixelBuffer, at time: Double) {
        guard frozen == nil, !finished else { return }
        let first = frame == nil
        frame = new
        guard let start else { return }
        // The first frame can be late; it also stands for the time before it unless black was already written.
        movie.append(new, at: first && movie.lastVideoTime < 0 ? 0 : time - start)
    }

    func push(audio sample: CMSampleBuffer, mic isMic: Bool, at time: Double) {
        guard active, let start, let track = isMic ? mic : system,
              let samples = track.converter.convert(sample) else { return }
        track.push(samples, at: time - start)
        mix(minimum: 4_800)
    }

    /// Call several times a second.
    func tick(at time: Double) {
        guard active, let start else { return }
        let now = time - start
        let due = Int((now - Self.patience) * mixRate)
        system.fill(to: due)
        mic?.fill(to: due)
        mix(minimum: 4_800)
        movie.flushAudio()
        // The system sends no frame while the picture does not change. Half a second back leaves room for one on its way.
        if now - movie.lastVideoTime > 1 { movie.append(frame ?? black, at: now - 0.5) }
        if let frame, now - lastShotCheck >= Shots.interval {
            lastShotCheck = now
            shots.check(frame, at: now)
        }
        if let error = movie.failure {
            interrupt(tr("Recording stopped because the video could not be written: \(error.localizedDescription)", "Không ghi tiếp được video nên đã dừng: \(error.localizedDescription)"), at: time)
        }
    }

    /// The recording ends here; `finish` still has to close the file.
    func interrupt(_ message: String, at time: Double) {
        guard frozen == nil, !finished else { return }
        frozen = time
        events.interrupted(message)
    }

    /// Returns the duration. No event is sent after it returns.
    func finish(at time: Double) throws -> Double {
        defer {
            shots.wait()
            events.queue.sync {}
        }
        return try queue.sync {
            finished = true
            let end = max((frozen ?? time) - (start ?? time), 0.1)
            let samples = Int((end * mixRate).rounded())
            for track in [system, mic].compactMap({ $0 }) {
                track.fill(to: samples)
                track.trimUnmixed(to: samples - mixed)
            }
            mix(minimum: 1)
            // A failure in the middle was already reported, and the file is readable up to there.
            if movie.failure != nil { return end }
            do {
                try movie.finish(at: end, lastFrame: frame ?? black)
            } catch {
                throw Failure(tr("Could not close the video file: \(error.localizedDescription)", "Không đóng được file video: \(error.localizedDescription)"))
            }
            return end
        }
    }

    private func mix(minimum: Int) {
        let count = min(system.unmixed.count, mic?.unmixed.count ?? .max)
        guard count >= minimum else { return }
        var out = system.take(count)
        if let voice = mic?.take(count) {
            var low: Float = -1, high: Float = 1
            vDSP.add(out, voice, result: &out)
            vDSP_vclip(out, 1, &low, &high, &out, 1, vDSP_Length(count))
        }
        mixed += count
        movie.append(out)
    }
}
