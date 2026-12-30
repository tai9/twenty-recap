// Draws the background of the installer window, at 1x or 2x. scripts/build-mac.sh joins both into one Retina TIFF.
// usage: swift background.swift <fonts folder> <out.png> <scale> [--unnotarized]
// Colours are the app's (src/index.css). The positions match scripts/dmg/layout.py.
import AppKit

let args = CommandLine.arguments
guard args.count >= 4, let scale = Double(args[3]) else { fatalError("usage: background.swift <fonts> <out.png> <scale>") }
let fonts = URL(fileURLWithPath: args[1])
let unnotarized = args.contains("--unnotarized")

let width = 660.0, height = 400.0
let iconY = 206.0, appX = 170.0, applicationsX = 490.0

func rgb(_ hex: Int) -> CGColor {
    CGColor(srgbRed: Double(hex >> 16 & 0xff) / 255, green: Double(hex >> 8 & 0xff) / 255, blue: Double(hex & 0xff) / 255, alpha: 1)
}
let white = rgb(0xffffff), ink = rgb(0x0b0b0c), ink2 = rgb(0x54575d), side = rgb(0xf3f4f5), signal = rgb(0xe22b08)

// Archivo, the app's typeface; `stretch` is its width axis (100 to 125).
func archivo(_ size: Double, weight: Double, stretch: Double) -> CTFont {
    let url = fonts.appendingPathComponent("archivo-latin.woff2") as CFURL
    guard let base = (CTFontManagerCreateFontDescriptorsFromURL(url) as? [CTFontDescriptor])?.first else {
        fatalError("cannot read \(url)")
    }
    let axes: [NSNumber: NSNumber] = [0x77676874: NSNumber(value: weight), 0x77647468: NSNumber(value: stretch)]
    let descriptor = CTFontDescriptorCreateCopyWithAttributes(base, [kCTFontVariationAttribute: axes] as CFDictionary)
    return CTFontCreateWithFontDescriptor(descriptor, size, nil)
}

let context = CGContext(
    data: nil, width: Int(width * scale), height: Int(height * scale), bitsPerComponent: 8, bytesPerRow: 0,
    space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
context.scaleBy(x: scale, y: scale)

// Everything below is written with y from the top, as Finder counts.
func rect(_ x: Double, _ y: Double, _ w: Double, _ h: Double) -> CGRect { CGRect(x: x, y: height - y - h, width: w, height: h) }
func fill(_ r: CGRect, radius: Double, _ color: CGColor) {
    context.addPath(CGPath(roundedRect: r, cornerWidth: radius, cornerHeight: radius, transform: nil))
    context.setFillColor(color)
    context.fillPath()
}
func text(_ string: String, _ font: CTFont, _ color: CGColor, centreX: Double, baseline: Double) {
    let line = CTLineCreateWithAttributedString(NSAttributedString(
        string: string, attributes: [.init(kCTFontAttributeName as String): font, .init(kCTForegroundColorAttributeName as String): color]))
    let w = CTLineGetTypographicBounds(line, nil, nil, nil)
    context.textPosition = CGPoint(x: centreX - w / 2, y: height - baseline)
    CTLineDraw(line, context)
}

fill(rect(0, 0, width, height), radius: 0, white)

text("Drag Twenty Recap to Applications", archivo(25, weight: 700, stretch: 116), ink, centreX: width / 2, baseline: 66)
text("Then open it from your Applications folder.", archivo(14, weight: 400, stretch: 100), ink2, centreX: width / 2, baseline: 94)

// Finder draws the icon names in black or in white, as the system decides. Signal red reads with both.
for x in [appX, applicationsX] {
    fill(rect(x - 70, iconY + 65, 140, 28), radius: 14, signal)
}

// The arrow: two short bars that pick up speed, then the head, like the lines in the app icon.
fill(rect(262, iconY - 5, 14, 10), radius: 5, signal)
fill(rect(286, iconY - 5, 28, 10), radius: 5, signal)
context.setStrokeColor(signal)
context.setLineWidth(10)
context.setLineCap(.round)
context.setLineJoin(.round)
context.move(to: CGPoint(x: 328, y: height - iconY))
context.addLine(to: CGPoint(x: 392, y: height - iconY))
context.move(to: CGPoint(x: 374, y: height - iconY + 20))
context.addLine(to: CGPoint(x: 395, y: height - iconY))
context.addLine(to: CGPoint(x: 374, y: height - iconY - 20))
context.strokePath()

// Until the app is notarized, macOS stops the first launch. Say what to do where the person is looking.
if unnotarized {
    fill(rect(40, 326, width - 80, 52), radius: 12, side)
    text("If macOS will not open it the first time:", archivo(12.5, weight: 600, stretch: 100), ink, centreX: width / 2, baseline: 347)
    text("System Settings  ›  Privacy & Security  ›  Open Anyway", archivo(12.5, weight: 400, stretch: 100), ink2,
         centreX: width / 2, baseline: 366)
}

let image = NSBitmapImageRep(cgImage: context.makeImage()!)
image.size = NSSize(width: width, height: height) // 144 dpi at 2x
try image.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: args[2]))
