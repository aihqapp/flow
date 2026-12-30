import CoreGraphics
import CoreText
import Foundation
import ImageIO

// Draw synthetic UI labels into an offscreen bitmap. No screen permissions,
// running app, AppKit window, persistent sample or external asset.
let name = CommandLine.arguments[1]
let scale = Int(CommandLine.arguments[2])!
let x = Double(CommandLine.arguments[3])!
let y = Double(CommandLine.arguments[4])!
let context = CGContext(data: nil, width: 360 * scale, height: 116 * scale, bitsPerComponent: 8,
                        bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
                        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
context.scaleBy(x: Double(scale), y: Double(scale))
context.setFillColor(CGColor(gray: 1, alpha: 1))
context.fill(CGRect(x: 0, y: 0, width: 360, height: 116))
let font = CTFontCreateWithName("Helvetica" as CFString, 22, nil)
let style: [String: Any] = [kCTFontAttributeName as String: font]
let attributed = CFAttributedStringCreate(nil, name as CFString, style as CFDictionary)!
let line = CTLineCreateWithAttributedString(attributed)
context.textPosition = CGPoint(x: x, y: 116 - y)
// Independent label geometry in normalized, top-left coordinates.
let bounds = CTLineGetImageBounds(line, context)
let center = [bounds.midX / 360, 1 - bounds.midY / 116]
FileHandle.standardError.write(try JSONEncoder().encode(center))
if name.hasPrefix("symbol-") {
    context.setStrokeColor(CGColor(gray: 0, alpha: 1))
    context.setFillColor(CGColor(gray: 0, alpha: 1))
    context.setLineWidth(3)
    let icon = CGRect(x: x, y: 116 - y, width: 32, height: 22)
    switch name {
    case "symbol-outline": context.stroke(icon)
    case "symbol-pair":
        context.stroke(icon)
        context.stroke(icon.offsetBy(dx: 92, dy: 0))
    case "symbol-ellipse": context.strokeEllipse(in: icon)
    case "symbol-solid": context.fill(icon)
    case "symbol-gap":
        context.stroke(icon)
        context.setFillColor(CGColor(gray: 1, alpha: 1))
        context.fill(CGRect(x: icon.midX - 4, y: icon.minY - 3, width: 8, height: 8))
    default: preconditionFailure("Unknown test symbol")
    }
} else {
    CTLineDraw(line, context)
}
let output = NSMutableData()
let destination = CGImageDestinationCreateWithData(output, "public.png" as CFString, 1, nil)!
CGImageDestinationAddImage(destination, context.makeImage()!, nil)
precondition(CGImageDestinationFinalize(destination))
FileHandle.standardOutput.write(output as Data)
