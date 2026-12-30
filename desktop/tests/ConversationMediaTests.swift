#if FLOW_COMPUTER_PLANS
import AppKit
import AVFoundation

/// Isolated image/encoder tests. Never enumerate windows or request screen access.
@main
enum ConversationMediaTests {
    typealias Crop = ConversationMedia.Crop

    static func bitmap(_ width: Int, _ height: Int, detail: Bool) -> CGImage {
        let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8,
                                bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
                                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        context.setFillColor(gray: 0.2, alpha: 1)
        context.fill(CGRect(x: 0, y: 0, width: width, height: height))
        if detail {
            context.setFillColor(gray: 1, alpha: 1)
            context.fill(CGRect(x: 4, y: 4, width: width - 8, height: height - 8))
        }
        return context.makeImage()!
    }

    static func bright(_ image: CGImage, _ x: Int, _ y: Int) -> Bool {
        guard let pixel = image.cropping(to: CGRect(x: x, y: y, width: 1, height: 1)) else {
            preconditionFailure("Frame truncated")
        }
        let ii = NSBitmapImageRep(cgImage: pixel)
        return ii.colorAt(x: 0, y: 0)!.usingColorSpace(.deviceRGB)!.redComponent > 0.8
    }

    static func geometry() -> Crop {
        let window = WindowControl.Bounds(x: -1300, y: 90, width: 500, height: 300)
        let item = WindowControl.Bounds(x: -1050, y: 95, width: 48, height: 36)
        var mark = TaskGuidance(pid: 36, window_id: 77, launched: 23, bounds: item,
                                window_bounds: window, label: "Format", role: "button",
                                identity: "item", operation: "point", generation: 1)
        let panel = CGRect(x: -1291, y: 743, width: 238, height: 88)
        let crop = Crop(mark, panel: panel, primaryHeight: 900)!
        precondition(crop.source == CGRect(x: 250, y: 5, width: 48, height: 36))
        precondition(crop.matches(mark, pid: 36, id: 77, frame: crop.window, visible: true))
        precondition(!crop.matches(mark, pid: 35, id: 77, frame: crop.window, visible: true))
        precondition(!crop.matches(mark, pid: 36, id: 76, frame: crop.window, visible: true))
        precondition(!crop.matches(mark, pid: 36, id: 77, frame: crop.window, visible: false))
        precondition(!crop.matches(mark, pid: 36, id: 77, frame: crop.window.offsetBy(dx: 1, dy: 0), visible: true))
        precondition(Crop(mark, panel: panel.offsetBy(dx: -5, dy: 0), primaryHeight: 900) == nil)
        precondition(Crop(mark, panel: panel.offsetBy(dx: 0, dy: 90), primaryHeight: 900) == nil)
        mark.role = "field"
        precondition(Crop(mark, panel: panel, primaryHeight: 900) == nil)
        mark.role = "button"
        mark.operation = "activate"
        precondition(Crop(mark, panel: panel, primaryHeight: 900) == nil)
        return crop
    }

    @MainActor static func main() async throws {
        let crop = geometry()
        let control = bitmap(96, 72, detail: true)
        let marker = bitmap(476, 176, detail: true)
        precondition(ConversationMedia.detail(control) != nil)
        precondition(ConversationMedia.detail(bitmap(96, 72, detail: false)) == nil)
        let frames = try (0...14).map { index -> ConversationMedia.Sample in
            try crop.compose(control: control, arrow: marker, reveal: CGFloat(index) / 6,
                             seconds: Double(index) * 0.12)
        }
        let omitted = try crop.compose(control: bitmap(96, 72, detail: false), arrow: marker, reveal: 1, seconds: 0)
        precondition(!frames[14].verifies(omitted.image))
        let files = FileManager.default
        let work = files.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try files.createDirectory(at: work, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
        defer { try? files.removeItem(at: work) }
        let request = DesktopConversation.MediaRequest("Show your capabilities, take screenshots and make a video.")!
        try await ConversationMedia.encode(frames, request, into: work)
        for index in 1...2 {
            let url = work.appendingPathComponent("Guidance-\(index).png")
            let decoded = NSBitmapImageRep(data: try Data(contentsOf: url))!.cgImage!
            precondition(bright(decoded, 566, 124), "The verified control was omitted.")
            precondition(bright(decoded, 200, 124) == (index == 2), "The guidance did not appear beside the control.")
        }
        let movie = AVURLAsset(url: work.appendingPathComponent("Guidance.mp4"))
        let decoder = AVAssetImageGenerator(asset: movie)
        decoder.requestedTimeToleranceBefore = .zero
        decoder.requestedTimeToleranceAfter = .zero
        for index in [0, 10] {
            let time = CMTime(seconds: Double(index) * 0.12, preferredTimescale: 600)
            let (decoded, _) = try await decoder.image(at: time)
            precondition(bright(decoded, 566, 124))
            precondition(bright(decoded, 200, 124) == (index > 0))
        }
        print("Verified isolated control crops, stale scope rejection, screenshots and playable motion video")
    }
}
#endif
