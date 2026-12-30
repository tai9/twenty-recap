import AppKit
import AVFoundation
import ScreenCaptureKit

func hostTime() -> Double { CMClockGetTime(CMClockGetHostTimeClock()).seconds }

struct DisplayInfo: Encodable {
    let id: UInt32, name: String, width: Int, height: Int, isMain: Bool

    /// Core Graphics lists the displays even without the screen recording permission.
    static func all() throws -> [DisplayInfo] {
        var ids = [CGDirectDisplayID](repeating: 0, count: 16), count: UInt32 = 0
        guard CGGetActiveDisplayList(16, &ids, &count) == .success, count > 0 else { throw Failure(tr("No screen was found.", "Không tìm thấy màn hình nào.")) }
        let key = NSDeviceDescriptionKey("NSScreenNumber")
        return ids.prefix(Int(count)).enumerated().map { index, id in
            let screen = NSScreen.screens.first { ($0.deviceDescription[key] as? NSNumber)?.uint32Value == id }
            let mode = CGDisplayCopyDisplayMode(id)
            return DisplayInfo(id: id, name: screen?.localizedName ?? tr("Screen \(index + 1)", "Màn hình \(index + 1)"),
                               width: mode?.pixelWidth ?? CGDisplayPixelsWide(id), height: mode?.pixelHeight ?? CGDisplayPixelsHigh(id),
                               isMain: CGDisplayIsMain(id) != 0)
        }
    }
}

/// Feeds a Session from one SCStream.
final class Capture: NSObject, SCStreamOutput, SCStreamDelegate {
    private let session: Session
    private var stream: SCStream?
    /// Made once the recording runs: releasing one that was never activated ends the process.
    private var clock: DispatchSourceTimer?
    private var activity: NSObjectProtocol?

    init(display id: UInt32?, video: URL, shotsDir: URL, events: Events) throws {
        let id = id ?? CGMainDisplayID()
        guard let info = try DisplayInfo.all().first(where: { $0.id == id }) else {
            throw Failure(tr("The selected screen was not found. Choose a screen again.", "Không tìm thấy màn hình đã chọn. Hãy chọn lại màn hình."))
        }
        let content: SCShareableContent
        do {
            content = try wait(seconds: 30) { done in
                SCShareableContent.getExcludingDesktopWindows(false, onScreenWindowsOnly: true) { done($0, $1) }
            }
        } catch { throw Failure(Self.explain(error)) }
        guard let display = content.displays.first(where: { $0.displayID == id }) else {
            throw Failure(tr("The selected screen cannot be recorded. Choose a screen again.", "Không ghi được màn hình đã chọn. Hãy chọn lại màn hình."))
        }

        let scale = min(1, 1920 / Double(info.width))
        let width = Int(Double(info.width) * scale) & ~1, height = Int(Double(info.height) * scale) & ~1
        session = try Session(video: video, shotsDir: shotsDir, width: width, height: height, events: events)
        super.init()

        let hasMic = AVCaptureDevice.authorizationStatus(for: .audio) == .authorized && AVCaptureDevice.default(for: .audio) != nil
        let filter = SCContentFilter(display: display, excludingWindows: [])
        do {
            do {
                try open(filter, width, height, mic: hasMic)
            } catch where hasMic && (error as NSError).code != SCStreamError.userDeclined.rawValue {
                // A broken microphone must not prevent the recording.
                NSLog("recap: starting again without the microphone: \(error)")
                try open(filter, width, height, mic: false)
            }
        } catch {
            session.movie.cancel()
            throw Failure(Self.explain(error))
        }
        // The system must not sleep or slow the app down in the middle of a meeting.
        activity = ProcessInfo.processInfo.beginActivity(
            options: [.userInitiated, .idleSystemSleepDisabled, .idleDisplaySleepDisabled], reason: "Recording a meeting")
        let clock = DispatchSource.makeTimerSource(queue: DispatchQueue(label: "recap.clock", qos: .userInitiated))
        clock.schedule(deadline: .now(), repeating: 0.1)
        clock.setEventHandler { [session] in
            // The time is read before queueing: audio that arrived earlier is then always handled first.
            let now = hostTime()
            session.queue.async { session.tick(at: now) }
        }
        clock.activate()
        self.clock = clock
    }

    private func open(_ filter: SCContentFilter, _ width: Int, _ height: Int, mic: Bool) throws {
        let config = SCStreamConfiguration()
        config.width = width
        config.height = height
        config.minimumFrameInterval = CMTime(value: 1, timescale: 10)
        config.pixelFormat = kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
        config.colorMatrix = CGDisplayStream.yCbCrMatrix_ITU_R_709_2
        config.colorSpaceName = CGColorSpace.sRGB
        config.queueDepth = 6
        config.showsCursor = true
        config.capturesAudio = true
        config.excludesCurrentProcessAudio = true
        config.sampleRate = Int(mixRate)
        config.channelCount = 2
        config.captureMicrophone = mic
        let stream = SCStream(filter: filter, configuration: config, delegate: self)
        try stream.addStreamOutput(self, type: .screen, sampleHandlerQueue: session.queue)
        try stream.addStreamOutput(self, type: .audio, sampleHandlerQueue: session.queue)
        if mic { try stream.addStreamOutput(self, type: .microphone, sampleHandlerQueue: session.queue) }
        self.stream = stream
        let _: Bool = try wait(seconds: 30) { done in stream.startCapture { done($0 == nil, $0) } }
        let now = hostTime()
        session.queue.sync { session.begin(at: now, mic: mic) }
    }

    func stop() throws -> Double {
        let end = hostTime()
        clock?.cancel()
        // Fails when the system already ended the stream; the file still has to be closed.
        if let stream { let _: Bool? = try? wait(seconds: 3) { done in stream.stopCapture { done($0 == nil, $0) } } }
        defer { if let activity { ProcessInfo.processInfo.endActivity(activity) } }
        return try session.finish(at: end)
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of type: SCStreamOutputType) {
        guard sample.isValid else { return }
        let now = hostTime()
        var time = sample.presentationTimeStamp.seconds
        // A device that uses another clock must not send its sound far off the timeline.
        if !time.isFinite || abs(time - now) > 10 { time = now - max(0, sample.duration.seconds.isFinite ? sample.duration.seconds : 0) }
        switch type {
        case .screen:
            let info = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]]
            guard info?.first?[.status] as? Int == SCFrameStatus.complete.rawValue, let frame = sample.imageBuffer else { return }
            session.push(frame: frame, at: time)
        case .audio: session.push(audio: sample, mic: false, at: time)
        case .microphone: session.push(audio: sample, mic: true, at: time)
        @unknown default: break
        }
    }

    func stream(_ stream: SCStream, didStopWithError error: Error) {
        let now = hostTime()
        session.queue.async { [session] in
            // The first attempt with a broken microphone also ends up here.
            guard stream === self.stream else { return }
            session.interrupt(Self.explain(error), at: now)
        }
    }

    private static func explain(_ error: Error) -> String {
        if let failure = error as? Failure { return failure.localizedDescription }
        let error = error as NSError
        guard error.domain == SCStreamErrorDomain, let code = SCStreamError.Code(rawValue: error.code) else {
            return tr("Could not record the screen: \(error.localizedDescription)", "Không ghi được màn hình: \(error.localizedDescription)")
        }
        switch code {
        case .userDeclined:
            return tr("Screen recording is not allowed yet. Open System Settings > Privacy & Security > Screen & System Audio Recording, turn on Twenty Recap, then reopen the app.",
                      "Chưa có quyền ghi màn hình. Mở Cài đặt hệ thống > Quyền riêng tư & Bảo mật > Ghi màn hình, bật cho Twenty Recap rồi mở lại app.")
        case .userStopped: return tr("Screen recording was stopped from the macOS menu bar.", "Việc ghi màn hình đã bị dừng từ thanh menu của macOS.")
        case .systemStoppedStream: return tr("macOS stopped the screen recording.", "macOS đã dừng việc ghi màn hình.")
        case .noDisplayList, .noCaptureSource: return tr("The screen being recorded was disconnected.", "Màn hình đang ghi đã bị ngắt kết nối.")
        case .failedToStartAudioCapture: return tr("Could not capture the computer's sound.", "Không thu được âm thanh của máy.")
        case .failedToStartMicrophoneCapture: return tr("Could not capture the microphone.", "Không thu được micro.")
        default: return tr("Screen recording stopped: \(error.localizedDescription)", "Việc ghi màn hình bị dừng: \(error.localizedDescription)")
        }
    }
}

/// Runs a completion-handler call and blocks until it answers.
func wait<T>(seconds: Double, _ call: (@escaping (T?, Error?) -> Void) -> Void) throws -> T {
    let done = DispatchSemaphore(value: 0)
    var answer: (T?, Error?) = (nil, nil)
    call { answer = ($0, $1); done.signal() }
    guard done.wait(timeout: .now() + seconds) == .success else { throw Failure(tr("macOS did not respond to the screen recording request. Try again.", "macOS không phản hồi khi ghi màn hình. Hãy thử lại.")) }
    if let error = answer.1 { throw error }
    guard let value = answer.0 else { throw Failure(tr("macOS did not respond to the screen recording request. Try again.", "macOS không phản hồi khi ghi màn hình. Hãy thử lại.")) }
    return value
}
