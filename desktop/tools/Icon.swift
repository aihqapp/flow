import SwiftUI

@main
struct Icon {
    @MainActor static func main() throws {
        let folder = URL(fileURLWithPath: CommandLine.arguments[1])
        for size in [16, 32, 128, 256, 512] {
            for scale in [1, 2] {
                let renderer = ImageRenderer(content: FlowMark().padding(4))
                renderer.scale = CGFloat(size * scale) / 44
                guard let image = renderer.cgImage,
                      let bytes = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])
                else { throw CocoaError(.fileWriteUnknown) }
                let filename = "icon_\(size)x\(size)" + (scale == 2 ? "@2x" : "") + ".png"
                try bytes.write(to: folder.appending(path: filename))
            }
        }
    }
}
