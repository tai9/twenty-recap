import AVFoundation
import Accelerate

/// Every source is converted to this rate, placed on the timeline, then mixed.
let mixRate = 48_000.0

/// Any PCM format in, 48 kHz mono float out. Keeps the resampler state between buffers.
final class MonoConverter {
    private var converter: AVAudioConverter?
    private var source: AudioStreamBasicDescription?

    func convert(_ sample: CMSampleBuffer) -> [Float]? {
        guard let desc = CMSampleBufferGetFormatDescription(sample),
              var asbd = CMAudioFormatDescriptionGetStreamBasicDescription(desc)?.pointee else { return nil }
        let frames = AVAudioFrameCount(CMSampleBufferGetNumSamples(sample))
        guard frames > 0, asbd.mSampleRate > 0, asbd.mChannelsPerFrame > 0 else { return nil }
        if converter == nil || !same(source, asbd) {
            // More than two channels need an explicit layout.
            let layout = asbd.mChannelsPerFrame == 1 ? kAudioChannelLayoutTag_Mono
                : asbd.mChannelsPerFrame == 2 ? kAudioChannelLayoutTag_Stereo
                : kAudioChannelLayoutTag_DiscreteInOrder | asbd.mChannelsPerFrame
            guard let channels = AVAudioChannelLayout(layoutTag: layout),
                  let input = AVAudioFormat(streamDescription: &asbd, channelLayout: channels) else { return nil }
            let output = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: mixRate, interleaved: false, channelLayout: channels)
            converter = AVAudioConverter(from: input, to: output)
            converter?.primeMethod = .none
            source = asbd
        }
        guard let converter,
              let input = AVAudioPCMBuffer(pcmFormat: converter.inputFormat, frameCapacity: frames) else { return nil }
        input.frameLength = frames
        guard CMSampleBufferCopyPCMDataIntoAudioBufferList(
            sample, at: 0, frameCount: Int32(frames), into: input.mutableAudioBufferList) == noErr else { return nil }
        let capacity = AVAudioFrameCount(Double(frames) * mixRate / asbd.mSampleRate) + 256
        guard let output = AVAudioPCMBuffer(pcmFormat: converter.outputFormat, frameCapacity: capacity) else { return nil }
        var given = false
        let status = converter.convert(to: output, error: nil) { _, state in
            state.pointee = given ? .noDataNow : .haveData
            defer { given = true }
            return given ? nil : input
        }
        guard status != .error, let data = output.floatChannelData else { return nil }
        let count = Int(output.frameLength)
        var mono = Array(UnsafeBufferPointer(start: data[0], count: count))
        // Audio interfaces can expose many unused inputs, so only the first two count.
        if asbd.mChannelsPerFrame >= 2 {
            for i in 0..<count { mono[i] = (mono[i] + data[1][i]) / 2 }
        }
        return mono
    }

    private func same(_ a: AudioStreamBasicDescription?, _ b: AudioStreamBasicDescription) -> Bool {
        guard let a else { return false }
        return a.mSampleRate == b.mSampleRate && a.mChannelsPerFrame == b.mChannelsPerFrame
            && a.mFormatFlags == b.mFormatFlags && a.mBitsPerChannel == b.mBitsPerChannel
    }
}

/// 48 kHz to 16 kHz: low-pass filter, keep one sample in three. Gives exactly ceil(n / 3) samples for n in total.
struct Decimator {
    private static let taps = 63
    private static let filter: [Float] = {
        let middle = Double(taps - 1) / 2, cutoff = 7_000 / mixRate
        let raw = (0..<taps).map { i -> Double in
            let x = Double(i) - middle
            let sinc = x == 0 ? 2 * cutoff : sin(2 * .pi * cutoff * x) / (.pi * x)
            return sinc * (0.54 - 0.46 * cos(2 * .pi * Double(i) / Double(taps - 1)))
        }
        let sum = raw.reduce(0, +)
        return raw.map { Float($0 / sum) }
    }()
    private var buffer = [Float](repeating: 0, count: taps - 1)

    mutating func process(_ samples: [Float]) -> [Float] {
        buffer += samples
        guard buffer.count >= Self.taps else { return [] }
        let count = (buffer.count - Self.taps) / 3 + 1
        var out = [Float](repeating: 0, count: count)
        vDSP_desamp(buffer, 3, Self.filter, &out, vDSP_Length(count), vDSP_Length(Self.taps))
        buffer.removeFirst(count * 3)
        return out
    }
}

/// One source on the recording timeline: always continuous from 0, holes are silence.
final class TrackTimeline {
    /// Timestamps wobble by a few ms; only a larger difference is a real hole or overlap.
    private static let tolerance = Int(0.02 * mixRate)

    let converter = MonoConverter()
    private(set) var written = 0
    private(set) var unmixed: [Float] = []
    private var decimator = Decimator()
    private let onPCM: ([Float]) -> Void

    init(onPCM: @escaping ([Float]) -> Void) { self.onPCM = onPCM }

    func push(_ samples: [Float], at time: Double) {
        let offset = Int((time * mixRate).rounded()) - written
        if offset > Self.tolerance {
            fill(to: written + offset)
            append(samples)
        } else if offset < -Self.tolerance {
            // Older than what is already on the timeline.
            if -offset < samples.count { append(Array(samples[(-offset)...])) }
        } else {
            append(samples)
        }
    }

    func fill(to end: Int) {
        while written < end { append([Float](repeating: 0, count: min(end - written, Int(mixRate)))) }
    }

    /// Cuts what was received past the end of the recording. The 16 kHz stream may keep a few extra ms.
    func trimUnmixed(to count: Int) {
        if unmixed.count > count { unmixed.removeLast(unmixed.count - count) }
    }

    func take(_ count: Int) -> [Float] {
        defer { unmixed.removeFirst(count) }
        return Array(unmixed[..<count])
    }

    private func append(_ samples: [Float]) {
        written += samples.count
        unmixed += samples
        let pcm = decimator.process(samples)
        if !pcm.isEmpty { onPCM(pcm) }
    }
}
