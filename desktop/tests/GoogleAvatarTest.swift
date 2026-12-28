import Foundation
import ImageIO
import UniformTypeIdentifiers

@main
struct GoogleAvatarTest {
  // Green margins should disappear. Red above blue checks channel and row order.
  static func fixture() -> Data {
    var pixels = Data()
    for y in 0..<84 {
      for x in 0..<168 {
        let color: [UInt8] = !(42..<126).contains(x)
          ? [0, 255, 0, 255] : (y < 42 ? [255, 0, 0, 255] : [0, 0, 255, 255])
        pixels.append(contentsOf: color)
      }
    }
    let image = CGImage(
      width: 168, height: 84, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: 168 * 4,
      space: CGColorSpace(name: CGColorSpace.sRGB)!,
      bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.last.rawValue),
      provider: CGDataProvider(data: pixels as CFData)!, decode: nil,
      shouldInterpolate: false, intent: .defaultIntent)!
    let result = NSMutableData()
    let destination = CGImageDestinationCreateWithData(
      result, UTType.png.identifier as CFString, 1, nil)!
    CGImageDestinationAddImage(destination, image, nil)
    precondition(CGImageDestinationFinalize(destination))
    return result as Data
  }

  @MainActor static func main() async throws {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? FileManager.default.removeItem(at: folder) }
    let store = SettingsStore(folder: folder, executable: URL(fileURLWithPath: "/unused"))
    let first = LinkedAccount(client: "example-client", user: "first-account")
    let second = LinkedAccount(client: first.client, user: "second-account")
    let photo = fixture()
    let avatar = GoogleAvatar(store: store)
    let link = "https://lh3.googleusercontent.com/example"
    await avatar.refresh(for: first, link: link) { _ in photo }?.value
    precondition(avatar.image?.width == 84 && avatar.image?.height == 84)
    var bytes = [UInt8](repeating: 0, count: 84 * 84 * 4)
    let size = bytes.count
    precondition(avatar.copyPixels(to: &bytes, capacity: size - 1) == 0)
    precondition(avatar.copyPixels(to: &bytes, capacity: size) == size)
    precondition(bytes[0...3].elementsEqual([255, 0, 0, 255]))
    precondition(bytes.suffix(4).elementsEqual([0, 0, 255, 255]))
    let file = folder.appendingPathComponent("google-avatar.json")
    let serialized = try Data(contentsOf: file)
    for value in [first.user, first.client, link] {
      precondition(serialized.range(of: Data(value.utf8)) == nil)
    }
    let restarted = GoogleAvatar(store: store)
    restarted.restore(for: first)
    precondition(restarted.image != nil)
    let revision = restarted.revision
    await restarted.refresh(for: first, link: link) { _ in fatalError("unneeded fetch") }?.value
    await restarted.refresh(for: first, link: link, force: true) { _ in nil }?.value
    precondition(restarted.image != nil && restarted.revision == revision)
    restarted.restore(for: second)
    precondition(restarted.image == nil)
    await restarted.refresh(for: second, link: link) { _ in Data("bad image".utf8) }?.value
    precondition(restarted.image == nil)
    await restarted.refresh(for: second, link: link) { _ in photo }?.value
    precondition(restarted.image != nil)
    restarted.refresh(for: second, link: nil)
    precondition(restarted.image == nil && !FileManager.default.fileExists(atPath: file.path))
    let late = restarted.refresh(for: second, link: link) { _ in photo }
    restarted.clear()
    await late?.value
    precondition(restarted.image == nil && !FileManager.default.fileExists(atPath: file.path))
    precondition(restarted.clear())
    try FileManager.default.createDirectory(at: file, withIntermediateDirectories: true)
    let marker = file.appendingPathComponent("keep")
    try Data().write(to: marker)
    restarted.restore(for: first)
    precondition(!restarted.clear() && FileManager.default.fileExists(atPath: marker.path))
    print("Google avatar crop, offline cache, account changes and sign-out passed.")
  }
}
