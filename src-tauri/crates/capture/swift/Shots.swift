import CoreImage
import CoreVideo

/// Saves a JPEG when the picture has changed and settled (a new slide, another window).
final class Shots {
    static let interval = 2.0
    private static let columns = 64, rows = 36, minimumGap = 5.0, limit = 120, maxWidth = 1600.0
    /// Shares of the picture that differ. A webcam tile moves all the time, so "still" cannot mean identical.
    private static let changed = 0.05, still = 0.03

    private let dir: URL
    private let queue = DispatchQueue(label: "recap.shots", qos: .utility)
    private let context = CIContext(options: [.cacheIntermediates: false])
    private var saved: [UInt8]?
    private var previous: [UInt8]?
    private var savedAt = 0.0
    private var count = 0

    init(dir: URL) { self.dir = dir }

    func check(_ frame: CVPixelBuffer, at time: Double) {
        queue.async { self.compare(frame, time) }
    }

    func wait() { queue.sync {} }

    private func compare(_ frame: CVPixelBuffer, _ time: Double) {
        guard count < Self.limit else { return }
        let thumbnail = Self.thumbnail(frame)
        defer { previous = thumbnail }
        if let saved, let previous {
            guard time - savedAt >= Self.minimumGap,
                  Self.difference(thumbnail, saved) > Self.changed,
                  Self.difference(thumbnail, previous) < Self.still else { return }
        }
        guard save(frame, time) else { return }
        saved = thumbnail
        savedAt = time
        count += 1
    }

    private func save(_ frame: CVPixelBuffer, _ time: Double) -> Bool {
        let s = Int(time)
        let name = String(format: "%02d-%02d-%02d.jpg", s / 3600, s / 60 % 60, s % 60)
        var image = CIImage(cvPixelBuffer: frame)
        if image.extent.width > Self.maxWidth {
            let scale = Self.maxWidth / image.extent.width
            image = image.applyingFilter("CILanczosScaleTransform", parameters: [kCIInputScaleKey: scale])
            image = image.cropped(to: CGRect(x: 0, y: 0, width: Self.maxWidth, height: (Double(CVPixelBufferGetHeight(frame)) * scale).rounded(.down)))
        }
        let quality = CIImageRepresentationOption(rawValue: kCGImageDestinationLossyCompressionQuality as String)
        do {
            try context.writeJPEGRepresentation(
                of: image, to: dir.appendingPathComponent(name), colorSpace: CGColorSpace(name: CGColorSpace.sRGB)!, options: [quality: 0.75])
            return true
        } catch {
            NSLog("recap: cannot save screenshot: \(error)")
            return false
        }
    }

    /// Average brightness of each cell, from 64 points per cell.
    private static func thumbnail(_ frame: CVPixelBuffer) -> [UInt8] {
        CVPixelBufferLockBaseAddress(frame, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(frame, .readOnly) }
        let luma = CVPixelBufferGetBaseAddressOfPlane(frame, 0)!.assumingMemoryBound(to: UInt8.self)
        let stride = CVPixelBufferGetBytesPerRowOfPlane(frame, 0)
        let xs = (0..<columns * 8).map { $0 * CVPixelBufferGetWidth(frame) / (columns * 8) }
        let ys = (0..<rows * 8).map { $0 * CVPixelBufferGetHeight(frame) / (rows * 8) }
        var sums = [Int](repeating: 0, count: columns * rows)
        for (j, y) in ys.enumerated() {
            for (i, x) in xs.enumerated() { sums[j / 8 * columns + i / 8] += Int(luma[y * stride + x]) }
        }
        return sums.map { UInt8($0 / 64) }
    }

    private static func difference(_ a: [UInt8], _ b: [UInt8]) -> Double {
        Double(zip(a, b).filter { abs(Int($0) - Int($1)) > 10 }.count) / Double(a.count)
    }
}
