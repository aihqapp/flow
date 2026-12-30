#if FLOW_COMPUTER_PLANS
import AppKit
import AVFoundation
import ScreenCaptureKit

/// An explicit demo export shows the actual control and Flow's guidance.
/// Limit pixels at the source. Surrounding document content, other windows,
/// the pointer, microphone and system sound are never part of this capture.
enum ConversationMedia {
    // Use the bundled controller's complete privacy scan before sampling
    // and again before publication. Never accept the reduced toolbar-only
    // outline that is sufficient for a read-only point.
    private static func screened(by executable: URL, pid: Int32, window: UInt32) async -> Bool {
        await Task.detached(priority: .userInitiated) {
            guard executable.standardizedFileURL == Bundle.main.executableURL?
                .deletingLastPathComponent().appendingPathComponent("flow-control").standardizedFileURL else { return false }
            let proc = Process(), input = Pipe(), output = Pipe()
            proc.executableURL = executable
            proc.standardInput = input
            proc.standardOutput = output
            proc.standardError = FileHandle.nullDevice
            do {
                var data = try JSONSerialization.data(withJSONObject: [
                    "id": 1, "cmd": "check_capture", "pid": pid, "window_id": window
                ] as [String: Any])
                data.append(10)
                try input.fileHandleForWriting.write(contentsOf: data)
                try input.fileHandleForWriting.close()
                try proc.run()
                let deadline = ContinuousClock.now + .seconds(3)
                while proc.isRunning {
                    guard ContinuousClock.now < deadline else { proc.terminate(); return false }
                    try await Task.sleep(for: .milliseconds(8))
                }
                guard proc.terminationStatus == 0,
                      let reply = try output.fileHandleForReading.readToEnd(),
                      let result = try JSONSerialization.jsonObject(with: reply) as? [String: Any] else { return false }
                return result["ok"] as? Bool == true && result["screened"] as? Bool == true
            } catch { return false }
        }.value
    }

    private enum Failure: Error { case unavailable, capture, encode, verify, changed }
    struct Sample: Sendable {
        let image: CGImage
        let controlPixels: CGRect
        let seconds: Double

        // Verify the data after decoding. In particular, a playable file
        // containing only our high-contrast arrow is not a valid capture.
        func verifies(_ decoded: CGImage) -> Bool {
            guard decoded.width == image.width, decoded.height == image.height,
                  let original = image.cropping(to: controlPixels),
                  let received = decoded.cropping(to: controlPixels),
                  let expected = detail(original), let actual = detail(received) else { return false }
            let difference = zip(expected, actual).reduce(0) { $0 + abs(Int($1.0) - Int($1.1)) }
            return difference < 12 * expected.count
        }
    }

    /// AX uses global, top-down points. An independent window stream uses
    /// top-down offsets from its own origin. The panel uses AppKit points.
    struct Crop: Equatable {
        let window: CGRect
        let control: CGRect
        let source: CGRect
        let arrow: CGRect

        init?(_ hint: TaskGuidance, panel: CGRect, primaryHeight: CGFloat) {
            guard hint.pid > 0, hint.window_id > 0, hint.launched > 0,
                  hint.operation == "point", let role = hint.role,
                  ["button", "switch", "tool", "tab"].contains(role),
                  let generation = hint.generation, generation > 0, hint.identity?.isEmpty == false,
                  !hint.label.isEmpty, hint.label.utf8.count <= 48,
                  hint.label.allSatisfy({ $0.isLetter || $0 == " " || $0 == "-" }) else { return nil }
            func rect(_ box: WindowControl.Bounds) -> CGRect {
                CGRect(x: box.x, y: box.y, width: box.width, height: box.height)
            }
            window = rect(hint.window_bounds)
            control = rect(hint.bounds)
            arrow = CGRect(x: panel.minX, y: primaryHeight - panel.maxY, width: panel.width, height: panel.height)
            guard [window, control, arrow].allSatisfy({ box in
                box.size.width > 0 && box.size.height > 0 &&
                    [box.minX, box.minY, box.width, box.height].allSatisfy { $0.isFinite && abs($0) < 100_000 }
            }), window.contains(control), control.width <= 480, control.height <= 180,
                arrow.width <= 512, arrow.height <= 256,
                !control.intersects(arrow), arrow.minY <= control.midY, control.midY <= arrow.maxY,
                min(abs(arrow.maxX - control.minX), abs(control.maxX - arrow.minX)) <= 4 else { return nil }
            source = control.offsetBy(dx: -window.minX, dy: -window.minY)
        }

        func matches(_ hint: TaskGuidance, pid: Int32?, id: UInt32, frame: CGRect, visible: Bool) -> Bool {
            visible && hint.pid == pid && hint.window_id == id && frame == window
        }

        /// Keep the arrow's original relationship to the control. Only
        /// the live control pixels fill the window portion of the image.
        func compose(control image: CGImage, arrow marker: CGImage, reveal: CGFloat, seconds: Double) throws -> Sample {
            let bounds = control.union(arrow).insetBy(dx: -18, dy: -18)
            let width = Int(ceil(bounds.width)) * 2, height = Int(ceil(bounds.height)) * 2
            guard let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8,
                                          bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
                                          bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { throw Failure.encode }
            context.scaleBy(x: 2, y: 2)
            context.setFillColor(red: 0.07, green: 0.09, blue: 0.13, alpha: 1)
            context.fill(CGRect(origin: .zero, size: CGSize(width: ceil(bounds.width), height: ceil(bounds.height))))
            func local(_ rect: CGRect) -> CGRect {
                CGRect(x: rect.minX - bounds.minX, y: bounds.maxY - rect.maxY, width: rect.width, height: rect.height)
            }
            let item = local(control), guide = local(arrow)
            context.draw(image, in: item)
            // Reveal the recorded arrow from its tail towards the target.
            // The tip never moves relative to the observed control.
            context.saveGState()
            let amount = min(max(reveal, 0), 1)
            let length = guide.width * amount
            let start = guide.midX < item.midX ? guide.minX : guide.maxX - length
            context.clip(to: CGRect(x: start, y: guide.minY, width: length, height: guide.height))
            context.draw(marker, in: guide)
            context.restoreGState()
            if amount > 0 {
                context.setStrokeColor(red: 0.54, green: 0.9, blue: 1, alpha: amount)
                context.setLineWidth(1.5)
                context.stroke(item.insetBy(dx: -2, dy: -2))
            }
            guard let result = context.makeImage() else { throw Failure.encode }
            let pixels = CGRect(x: item.minX * 2, y: CGFloat(height) - item.maxY * 2,
                                width: item.width * 2, height: item.height * 2)
            return Sample(image: result, controlPixels: pixels, seconds: seconds)
        }
    }

    @MainActor
    static func capture(_ task: FlowTask, mark: ResultMark, current: () -> Bool) async {
        guard let request = task.requestedMedia, task.demonstration != nil,
              task.stage == .finished, task.outcome == "verified" else { return }
        // Claim the request once, even if SwiftUI reconstructs the view.
        task.requestedMedia = nil
        guard !task.options.browser, let hint = task.recentGuidance, hint.pid == task.target.id,
              let panel = mark.visiblePanel, let view = panel.contentView,
              let control = task.guidedElement, let primary = NSScreen.screens.first,
              let crop = Crop(hint, panel: panel.frame, primaryHeight: primary.frame.maxY) else {
            task.finishDemonstration("I couldn't isolate a safe control for the recording.")
            return
        }
        let originalFrame = panel.frame
        func valid() -> Bool {
            !Task.isCancelled && current() && task.recentGuidance != nil &&
                mark.visiblePanel === panel && panel.frame == originalFrame && panel.contentView === view &&
                mark.lastElement.map { CFEqual($0, control) } == true
        }
        func check() async throws {
            guard valid(), await mark.confirms(hint, element: control), valid() else { throw Failure.changed }
            guard CGPreflightScreenCaptureAccess() else { throw Failure.unavailable }
        }
        do {
            try await check()
            guard await screened(by: task.controller, pid: hint.pid, window: hint.window_id) else {
                throw Failure.unavailable
            }
            let available = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
            guard let window = available.windows.first(where: {
                crop.matches(hint, pid: $0.owningApplication?.processID, id: $0.windowID,
                             frame: $0.frame, visible: $0.isOnScreen && $0.windowLayer == 0)
            }) else { throw Failure.changed }
            let filter = SCContentFilter(desktopIndependentWindow: window)
            guard filter.pointPixelScale.isFinite, (1...3).contains(filter.pointPixelScale) else { throw Failure.capture }
            let config = SCStreamConfiguration()
            config.sourceRect = crop.source
            config.width = Int(ceil(crop.source.width * CGFloat(filter.pointPixelScale)))
            config.height = Int(ceil(crop.source.height * CGFloat(filter.pointPixelScale)))
            config.showsCursor = false
            config.ignoreShadowsSingleWindow = true
            if #available(macOS 14.2, *) { config.includeChildWindows = false }
            guard let buffer = view.bitmapImageRepForCachingDisplay(in: view.bounds) else { throw Failure.capture }
            view.cacheDisplay(in: view.bounds, to: buffer)
            guard let marker = buffer.cgImage, detail(marker) != nil else { throw Failure.capture }
            let begin = ContinuousClock.now
            var samples: [Sample] = []
            let count = request.movie ? 15 : request.images
            for index in 0..<count {
                if index > 0 {
                    try await Task.sleep(until: begin + .milliseconds(120 * index), clock: .continuous)
                }
                try await check()
                let image = try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: config)
                try await check()
                guard image.width == config.width, image.height == config.height,
                      detail(image) != nil else { throw Failure.capture }
                let seconds = begin.duration(to: .now) / .seconds(1)
                let reveal = index == count - 1 ? 1 : min(1, CGFloat(index) / 6)
                samples.append(try crop.compose(control: image, arrow: marker, reveal: reveal,
                                                seconds: index == 0 ? 0 : seconds))
            }
            let files = FileManager.default
            let destination = try files.url(for: request.movie ? .moviesDirectory : .picturesDirectory,
                                            in: .userDomainMask, appropriateFor: nil, create: true)
            let work = destination.appendingPathComponent(".flow-demo-" + UUID().uuidString)
            try files.createDirectory(at: work, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
            defer { try? files.removeItem(at: work) }
            let encoder = Task.detached(priority: .utility) { [samples] in
                try await encode(samples, request, into: work)
            }
            try await withTaskCancellationHandler(operation: { try await encoder.value }, onCancel: { encoder.cancel() })
            try await check()
            guard await screened(by: task.controller, pid: hint.pid, window: hint.window_id) else {
                throw Failure.changed
            }
            try await check()
            let folder = destination.appendingPathComponent("Flow Demo " + String(UUID().uuidString.prefix(8)))
            try files.moveItem(at: work, to: folder)
            let images = request.images == 1 ? "a screenshot" : "\(request.images) screenshots"
            let contents = request.movie && request.images > 0 ? "\(images) and a silent clip" :
                request.movie ? "a silent clip" : images
            let location = request.movie ? "Movies" : "Pictures"
            task.finishDemonstration("I pointed without clicking. I saved \(contents) showing the control and my guidance in \(location).", folder: folder)
        } catch {
            guard current(), !Task.isCancelled else { return }
            switch error {
            case Failure.unavailable: task.finishDemonstration("I couldn't verify screen access and privacy for this window. No capture was saved.")
            case Failure.changed: task.finishDemonstration("The target changed before I could save the recording.")
            default: task.finishDemonstration("I found a control, but I couldn't verify the requested media.")
            }
        }
    }

    /// A black or transparent protected surface must never become a
    /// successful demo based on the overlay pixels alone.
    static func detail(_ image: CGImage) -> [UInt8]? {
        var pixels = [UInt8](repeating: 0, count: 32 * 32)
        let distinctive = pixels.withUnsafeMutableBytes { bytes in
            guard let context = CGContext(data: bytes.baseAddress, width: 32, height: 32, bitsPerComponent: 8,
                                          bytesPerRow: 32, space: CGColorSpaceCreateDeviceGray(),
                                          bitmapInfo: CGImageAlphaInfo.none.rawValue) else { return false }
            context.draw(image, in: CGRect(x: 0, y: 0, width: 32, height: 32))
            let samples = bytes.bindMemory(to: UInt8.self)
            return Int(samples.max() ?? 0) - Int(samples.min() ?? 0) > 12
        }
        return distinctive ? pixels : nil
    }

    static func encode(_ frames: [Sample], _ request: DesktopConversation.MediaRequest, into work: URL) async throws {
        guard let first = frames.first, let last = frames.last, frames.count >= request.images else { throw Failure.capture }
        let stills = request.images == 1 ? [last] : (0..<request.images).map {
            frames[$0 * (frames.count - 1) / (request.images - 1)]
        }
        for (index, sample) in stills.prefix(request.images).enumerated() {
            try Task.checkCancellation()
            let url = work.appendingPathComponent("Guidance-\(index + 1).png")
            guard let data = NSBitmapImageRep(cgImage: sample.image).representation(using: .png, properties: [:]) else {
                throw Failure.encode
            }
            try data.write(to: url, options: .withoutOverwriting)
            guard let check = NSBitmapImageRep(data: try Data(contentsOf: url))?.cgImage,
                  sample.verifies(check) else { throw Failure.verify }
        }
        guard request.movie else { return }
        let url = work.appendingPathComponent("Guidance.mp4")
        let width = first.image.width, height = first.image.height
        let writer = try AVAssetWriter(outputURL: url, fileType: .mp4)
        let input = AVAssetWriterInput(mediaType: .video, outputSettings: [
            AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: width, AVVideoHeightKey: height
        ])
        let adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: input, sourcePixelBufferAttributes: [
            kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA,
            kCVPixelBufferWidthKey as String: width, kCVPixelBufferHeightKey as String: height
        ])
        guard writer.canAdd(input) else { throw Failure.encode }
        writer.add(input)
        guard writer.startWriting() else { throw Failure.encode }
        writer.startSession(atSourceTime: .zero)
        defer { if writer.status == .writing { writer.cancelWriting() } }
        guard let pool = adaptor.pixelBufferPool else { throw Failure.encode }
        let deadline = ContinuousClock.now + .seconds(2)
        for sample in frames {
            try Task.checkCancellation()
            while !input.isReadyForMoreMediaData {
                guard writer.status == .writing, ContinuousClock.now < deadline else { throw Failure.encode }
                try await Task.sleep(for: .milliseconds(5))
            }
            var buffer: CVPixelBuffer?
            guard CVPixelBufferPoolCreatePixelBuffer(nil, pool, &buffer) == kCVReturnSuccess, let pixel = buffer,
                  CVPixelBufferLockBaseAddress(pixel, []) == kCVReturnSuccess else { throw Failure.encode }
            do {
                defer { CVPixelBufferUnlockBaseAddress(pixel, []) }
                guard let context = CGContext(data: CVPixelBufferGetBaseAddress(pixel), width: width, height: height,
                                              bitsPerComponent: 8, bytesPerRow: CVPixelBufferGetBytesPerRow(pixel),
                                              space: CGColorSpaceCreateDeviceRGB(), bitmapInfo:
                                                CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.premultipliedFirst.rawValue)
                else { throw Failure.encode }
                context.draw(sample.image, in: CGRect(x: 0, y: 0, width: width, height: height))
            }
            guard adaptor.append(pixel, withPresentationTime: CMTime(seconds: sample.seconds, preferredTimescale: 600))
                else { throw Failure.encode }
        }
        input.markAsFinished()
        await writer.finishWriting()
        guard writer.status == .completed else { throw Failure.encode }
        let asset = AVURLAsset(url: url)
        guard try await asset.load(.isPlayable), try await asset.load(.duration).seconds > 1,
              try await asset.loadTracks(withMediaType: .video).count == 1,
              try await asset.loadTracks(withMediaType: .audio).isEmpty else { throw Failure.verify }
        let decoder = AVAssetImageGenerator(asset: asset)
        decoder.requestedTimeToleranceBefore = .zero
        decoder.requestedTimeToleranceAfter = .zero
        for frame in [first, frames[frames.count * 3 / 4]] {
            try Task.checkCancellation()
            let time = CMTime(seconds: frame.seconds, preferredTimescale: 600)
            let (decoded, _) = try await decoder.image(at: time)
            guard frame.verifies(decoded) else { throw Failure.verify }
        }
    }
}
#endif
