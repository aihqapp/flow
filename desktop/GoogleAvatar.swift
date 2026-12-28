import Combine
import Darwin
import Foundation
import ImageIO
import UniformTypeIdentifiers

/// One small, opaque sRGB bitmap shared by the native account sheet and Rune.
/// The local cache contains no Google URL, account identifier or credential.
@MainActor
final class GoogleAvatar: ObservableObject {
  private struct Cache: Codable {
    let owner: String
    let source: String
    let rgba: Data
  }

  private let store: SettingsStore
  private var file: URL { store.folder.appendingPathComponent("google-avatar.json") }
  private var pending: Task<Void, Never>?
  private(set) var revision: UInt64 = 0
  @Published private var cache: Cache? {
    didSet { revision &+= 1 }
  }

  init(store: SettingsStore) { self.store = store }

  func restore(for account: LinkedAccount) {
    pending?.cancel()
    guard let cached: Cache = try? store.read(file),
      cached.owner == SettingsStore.digest(account.binding),
      cached.rgba.count == Self.byteCount
    else {
      clear()
      return
    }
    cache = cached
  }

  @discardableResult
  func clear() -> Bool {
    pending?.cancel()
    pending = nil
    if cache != nil { cache = nil }
    // Never remove a directory if an unexpected item occupies the cache path.
    return Darwin.unlink(file.path) == 0 || errno == ENOENT
  }

  /// Only called after the Drive identity matches the account binding. Never
  /// make sync wait for a public picture or repeat a Keychain lookup for it.
  @discardableResult
  func refresh(
    for account: LinkedAccount, link: String?, force: Bool = false,
    fetch: @escaping (String) async -> Data? = GoogleProfilePhoto.fetch
  ) -> Task<Void, Never>? {
    pending?.cancel()
    guard let link, !link.isEmpty else {
      clear()
      return nil
    }
    let owner = SettingsStore.digest(account.binding)
    let source = SettingsStore.digest(link)
    if let cache {
      if cache.owner != owner || cache.source != source {
        clear()
      } else if !force {
        return nil
      }
    }
    pending = Task { [weak self] in
      guard let data = await fetch(link), !Task.isCancelled,
        let rgba = await Self.thumbnail(data), !Task.isCancelled, let self
      else { return }
      let value = Cache(owner: owner, source: source, rgba: rgba)
      self.cache = value
      if let bytes = try? JSONEncoder().encode(value) {
        try? self.store.write(bytes, to: self.file)
      }
    }
    return pending
  }

  // 42pt at Retina scale. Keep in step with integration/flow_header.rs.
  nonisolated private static let side = 84
  nonisolated private static let byteCount = side * side * 4

  func copyPixels(to buffer: UnsafeMutablePointer<UInt8>, capacity: Int) -> Int {
    guard let bytes = cache?.rgba, capacity >= bytes.count else { return 0 }
    bytes.copyBytes(to: buffer, count: bytes.count)
    return bytes.count
  }

  var image: CGImage? {
    guard let bytes = cache?.rgba, let provider = CGDataProvider(data: bytes as CFData),
      let space = CGColorSpace(name: CGColorSpace.sRGB)
    else { return nil }
    return CGImage(
      width: Self.side, height: Self.side, bitsPerComponent: 8, bitsPerPixel: 32,
      bytesPerRow: Self.side * 4, space: space,
      bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.last.rawValue),
      provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
  }

  // Check the actual image type and dimensions before asking ImageIO to decode.
  nonisolated private static func thumbnail(_ data: Data) async -> Data? {
    guard let source = CGImageSourceCreateWithData(data as CFData, nil),
      let type = CGImageSourceGetType(source) as String?,
      [UTType.jpeg, .png, .webP].contains(where: { $0.identifier == type }),
      let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
      let width = info[kCGImagePropertyPixelWidth] as? Int, (1...4096).contains(width),
      let height = info[kCGImagePropertyPixelHeight] as? Int, (1...4096).contains(height)
    else { return nil }
    let options: [CFString: Any] = [
      kCGImageSourceCreateThumbnailFromImageAlways: true,
      kCGImageSourceCreateThumbnailWithTransform: true,
      kCGImageSourceThumbnailMaxPixelSize: min(512, side * max(width, height) / min(width, height)),
    ]
    guard let sourceImage = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary),
      let space = CGColorSpace(name: CGColorSpace.sRGB),
      let context = CGContext(
        data: nil, width: side, height: side, bitsPerComponent: 8, bytesPerRow: side * 4,
        space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue),
      let bytes = context.data
    else { return nil }
    let edge = CGFloat(side)
    let scale = edge / CGFloat(min(sourceImage.width, sourceImage.height))
    let w = CGFloat(sourceImage.width) * scale, h = CGFloat(sourceImage.height) * scale
    context.setFillColor(gray: 1, alpha: 1)
    context.fill(CGRect(x: 0, y: 0, width: edge, height: edge))
    context.interpolationQuality = .high
    context.draw(sourceImage, in: CGRect(x: (edge - w) / 2, y: (edge - h) / 2, width: w, height: h))
    return Data(bytes: bytes, count: byteCount)
  }
}
