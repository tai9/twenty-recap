// The C interface used by src/macos.rs. Strings returned here are freed with recap_free.
import AVFoundation
import CoreGraphics
import os

/// The app's language, set from Rust. Read on the capture queues.
private let vietnamese = OSAllocatedUnfairLock(initialState: false)

/// The text in the app's language.
func tr(_ english: String, _ other: String) -> String { vietnamese.withLock { $0 } ? other : english }

@_cdecl("recap_set_vietnamese")
public func recapSetVietnamese(_ on: Bool) { vietnamese.withLock { $0 = on } }

typealias ErrorOut = UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>

private func attempt<T>(_ error: ErrorOut, _ body: () throws -> T) -> T? {
    do { return try autoreleasepool(invoking: body) } catch let failure {
        error.pointee = strdup(failure.localizedDescription)
        return nil
    }
}

private func url(_ path: UnsafePointer<CChar>) -> URL { URL(fileURLWithPath: String(cString: path)) }

// 0 granted, 1 denied, 2 undetermined
private func screenPermission(_ granted: Bool) -> Int32 { granted ? 0 : 2 }

@_cdecl("recap_free")
public func recapFree(_ text: UnsafeMutablePointer<CChar>?) { free(text) }

@_cdecl("recap_permission")
public func recapPermission(_ mic: Bool) -> Int32 {
    guard mic else { return screenPermission(CGPreflightScreenCaptureAccess()) }
    switch AVCaptureDevice.authorizationStatus(for: .audio) {
    case .authorized: return 0
    case .notDetermined: return 2
    default: return 1
    }
}

@_cdecl("recap_request_permission")
public func recapRequestPermission(_ mic: Bool) -> Int32 {
    guard mic else { return screenPermission(CGRequestScreenCaptureAccess()) }
    if AVCaptureDevice.authorizationStatus(for: .audio) == .notDetermined {
        let done = DispatchSemaphore(value: 0)
        AVCaptureDevice.requestAccess(for: .audio) { _ in done.signal() }
        done.wait()
    }
    return recapPermission(true)
}

@_cdecl("recap_displays")
public func recapDisplays(_ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>) -> UnsafeMutablePointer<CChar>? {
    attempt(error) { strdup(String(decoding: try JSONEncoder().encode(DisplayInfo.all()), as: UTF8.self)) } ?? nil
}

/// `display` 0 is the main display.
@_cdecl("recap_start")
public func recapStart(
    _ display: UInt32, _ video: UnsafePointer<CChar>, _ shots: UnsafePointer<CChar>, _ context: UnsafeMutableRawPointer?,
    _ callback: @escaping @convention(c) (UnsafeMutableRawPointer?, Int32, UnsafePointer<Float>?, Int, UnsafePointer<CChar>?) -> Void,
    _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>
) -> UnsafeMutableRawPointer? {
    attempt(error) {
        let capture = try Capture(display: display == 0 ? nil : display, video: url(video), shotsDir: url(shots),
                                  events: Events(context: context, callback: callback))
        return Unmanaged.passRetained(capture).toOpaque()
    }
}

/// Releases the handle. Returns a negative number on error.
@_cdecl("recap_stop")
public func recapStop(_ handle: UnsafeMutableRawPointer, _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>) -> Double {
    let capture = Unmanaged<Capture>.fromOpaque(handle).takeRetainedValue()
    return attempt(error) { try capture.stop() } ?? -1
}

// MARK: - Files

@_cdecl("recap_media_info")
public func recapMediaInfo(_ path: UnsafePointer<CChar>, _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>) -> UnsafeMutablePointer<CChar>? {
    attempt(error) { strdup(String(decoding: try JSONEncoder().encode(try Media(url(path)).info), as: UTF8.self)) } ?? nil
}

/// `copy`: also written as an M4A file, or null.
@_cdecl("recap_sound_open")
public func recapSoundOpen(_ path: UnsafePointer<CChar>, _ copy: UnsafePointer<CChar>?, _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>) -> UnsafeMutableRawPointer? {
    attempt(error) { Unmanaged.passRetained(try Sound(try Media(url(path)), copy: copy.map(url))).toOpaque() }
}

/// Hands over 16 kHz samples through `receive`. 1: there may be more, 0: the end, -1: an error.
@_cdecl("recap_sound_next")
public func recapSoundNext(
    _ handle: UnsafeMutableRawPointer, _ context: UnsafeMutableRawPointer?, _ receive: @convention(c) (UnsafeMutableRawPointer?, UnsafePointer<Float>?, Int) -> Void,
    _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>
) -> Int32 {
    let sound = Unmanaged<Sound>.fromOpaque(handle).takeUnretainedValue()
    guard let more = attempt(error, { try sound.next() != nil }) else { return -1 }
    receive(context, sound.pcm, sound.pcm.count)
    return more ? 1 : 0
}

/// Closes the copy and releases the handle.
@_cdecl("recap_sound_close")
public func recapSoundClose(_ handle: UnsafeMutableRawPointer) {
    let sound = Unmanaged<Sound>.fromOpaque(handle).takeRetainedValue()
    sound.cancel()
    sound.close()
}

public typealias GoOnCallback = @convention(c) (UnsafeMutableRawPointer?, Double) -> Bool

@_cdecl("recap_media_screenshots")
public func recapMediaScreenshots(
    _ path: UnsafePointer<CChar>, _ dir: UnsafePointer<CChar>, _ context: UnsafeMutableRawPointer?, _ goOn: @escaping GoOnCallback,
    _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>
) -> Bool {
    attempt(error) { try Media(url(path)).screenshots(in: url(dir)) { goOn(context, $0) } } != nil
}

@_cdecl("recap_media_convert")
public func recapMediaConvert(
    _ path: UnsafePointer<CChar>, _ to: UnsafePointer<CChar>, _ context: UnsafeMutableRawPointer?, _ goOn: @escaping GoOnCallback,
    _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>
) -> Bool {
    attempt(error) { try Media(url(path)).convert(to: url(to)) { goOn(context, $0) } } != nil
}

// MARK: - Synthetic source, for the tests: a Session without ScreenCaptureKit, on a clock that starts at 0.

@_cdecl("recap_session_new")
public func recapSessionNew(
    _ video: UnsafePointer<CChar>, _ shots: UnsafePointer<CChar>, _ width: Int, _ height: Int, _ mic: Bool,
    _ context: UnsafeMutableRawPointer?,
    _ callback: @escaping @convention(c) (UnsafeMutableRawPointer?, Int32, UnsafePointer<Float>?, Int, UnsafePointer<CChar>?) -> Void,
    _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>
) -> UnsafeMutableRawPointer? {
    attempt(error) {
        let session = try Session(video: url(video), shotsDir: url(shots), width: width, height: height,
                                  events: Events(context: context, callback: callback))
        session.queue.sync { session.begin(at: 0, mic: mic) }
        return Unmanaged.passRetained(session).toOpaque()
    }
}

/// Runs `body` once the encoder has caught up: tests feed much faster than real time.
private func feed(_ handle: UnsafeMutableRawPointer, _ body: (Session) -> Void) {
    let session = Unmanaged<Session>.fromOpaque(handle).takeUnretainedValue()
    autoreleasepool {
        for _ in 0..<2_000 where !session.queue.sync(execute: { session.movie.flushAudio(); return session.movie.ready }) { usleep(1_000) }
        session.queue.sync { body(session) }
    }
}

/// `luma` is width * height bytes, without padding.
@_cdecl("recap_session_frame")
public func recapSessionFrame(_ handle: UnsafeMutableRawPointer, _ time: Double, _ luma: UnsafePointer<UInt8>, _ width: Int, _ height: Int) {
    let frame = makeFrame(width: width, height: height)
    CVPixelBufferLockBaseAddress(frame, [])
    for y in 0..<height {
        memcpy(CVPixelBufferGetBaseAddressOfPlane(frame, 0)! + y * CVPixelBufferGetBytesPerRowOfPlane(frame, 0), luma + y * width, width)
    }
    CVPixelBufferUnlockBaseAddress(frame, [])
    feed(handle) { $0.push(frame: frame, at: time) }
}

/// Interleaved 16-bit samples, `frames` per channel.
@_cdecl("recap_session_audio")
public func recapSessionAudio(
    _ handle: UnsafeMutableRawPointer, _ mic: Bool, _ time: Double, _ rate: Double, _ channels: UInt32, _ pcm: UnsafePointer<Int16>, _ frames: Int
) {
    let bytes = 2 * channels
    var asbd = AudioStreamBasicDescription(
        mSampleRate: rate, mFormatID: kAudioFormatLinearPCM, mFormatFlags: kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked,
        mBytesPerPacket: bytes, mFramesPerPacket: 1, mBytesPerFrame: bytes, mChannelsPerFrame: channels, mBitsPerChannel: 16, mReserved: 0)
    var format: CMAudioFormatDescription?, block: CMBlockBuffer?, sample: CMSampleBuffer?
    CMAudioFormatDescriptionCreate(allocator: nil, asbd: &asbd, layoutSize: 0, layout: nil, magicCookieSize: 0,
                                   magicCookie: nil, extensions: nil, formatDescriptionOut: &format)
    let size = frames * Int(bytes)
    CMBlockBufferCreateWithMemoryBlock(allocator: nil, memoryBlock: nil, blockLength: size, blockAllocator: nil, customBlockSource: nil,
                                       offsetToData: 0, dataLength: size, flags: kCMBlockBufferAssureMemoryNowFlag, blockBufferOut: &block)
    CMBlockBufferReplaceDataBytes(with: pcm, blockBuffer: block!, offsetIntoDestination: 0, dataLength: size)
    CMAudioSampleBufferCreateReadyWithPacketDescriptions(
        allocator: nil, dataBuffer: block!, formatDescription: format!, sampleCount: frames,
        presentationTimeStamp: CMTime(seconds: time, preferredTimescale: 1_000_000_000), packetDescriptions: nil, sampleBufferOut: &sample)
    feed(handle) { $0.push(audio: sample!, mic: mic, at: time) }
}

@_cdecl("recap_session_tick")
public func recapSessionTick(_ handle: UnsafeMutableRawPointer, _ time: Double) { feed(handle) { $0.tick(at: time) } }

@_cdecl("recap_session_interrupt")
public func recapSessionInterrupt(_ handle: UnsafeMutableRawPointer, _ time: Double, _ message: UnsafePointer<CChar>) {
    feed(handle) { $0.interrupt(String(cString: message), at: time) }
}

@_cdecl("recap_session_finish")
public func recapSessionFinish(_ handle: UnsafeMutableRawPointer, _ time: Double, _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>) -> Double {
    let session = Unmanaged<Session>.fromOpaque(handle).takeRetainedValue()
    return attempt(error) { try session.finish(at: time) } ?? -1
}
