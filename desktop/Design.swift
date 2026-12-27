import SwiftUI

extension Color {
    static let ink = adaptive(0x20202b, 0xf2f2fa)
    static let muted = adaptive(0x686978, 0xb8b8ca)
    static let paper = adaptive(0xffffff, 0x191919)
    static let rail = adaptive(0xf6f6fa, 0x202020)
    static let hairline = adaptive(0xe5e5ed, 0x303030)
    static let violet = adaptive(0x5941cf, 0xac9aff)
    static let wash = adaptive(0xece9ff, 0x342e58)
    static let action = Color(red: 0.36, green: 0.27, blue: 0.84)

    private static func adaptive(_ light: Int, _ dark: Int) -> Color {
        Color(nsColor: NSColor(name: nil) { appearance in
            let value = appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? dark : light
            return NSColor(srgbRed: CGFloat((value >> 16) & 255) / 255,
                           green: CGFloat((value >> 8) & 255) / 255,
                           blue: CGFloat(value & 255) / 255, alpha: 1)
        })
    }
}

struct ActionStyle: ButtonStyle {
    var main = false
    @Environment(\.isEnabled) private var enabled
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 13, weight: .semibold))
            .foregroundStyle(main ? Color.white : Color.ink)
            .padding(.horizontal, 15).frame(height: 36)
            .background(main ? Color.action : Color.paper, in: RoundedRectangle(cornerRadius: 10))
            .overlay(RoundedRectangle(cornerRadius: 10).stroke(main ? .clear : Color.hairline))
            .opacity(!enabled ? 0.45 : configuration.isPressed ? 0.72 : 1)
            .contentShape(Rectangle())
    }
}

struct FlowMark: View {
    var body: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .fill(LinearGradient(colors: [Color(red: 0.6, green: 0.43, blue: 1), .action],
                                     startPoint: .topLeading, endPoint: .bottomTrailing))
            HStack(spacing: 2.3) {
                ForEach(0..<5) { i in
                    Capsule().fill(.white).frame(width: 2.9, height: [7, 14, 21, 13, 7][i])
                        .offset(y: [0, -2, 0, 2, 0][i])
                }
            }
        }.frame(width: 36, height: 36).accessibilityHidden(true)
    }
}

// Decorative voice motif. The live state indicates elapsed time, not microphone levels.
struct Wave: View {
    var body: some View {
        Canvas { context, size in
            let hues = Gradient(colors: [.cyan, Color(red: 0.35, green: 0.5, blue: 0.96),
                                         Color(red: 0.52, green: 0.29, blue: 0.98),
                                         Color(red: 0.91, green: 0.46, blue: 0.79)])
            let fill = GraphicsContext.Shading.linearGradient(hues, startPoint: .zero,
                                                              endPoint: CGPoint(x: size.width, y: 0))
            for i in 0...56 {
                let x = Double(i) / 56
                func peak(_ center: Double, _ width: Double) -> Double {
                    exp(-pow((x - center) / width, 2))
                }
                let energy = 0.28 * peak(0.21, 0.065) + 0.62 * peak(0.38, 0.063)
                    + 0.96 * peak(0.52, 0.055) + 0.54 * peak(0.65, 0.04) + 0.3 * peak(0.79, 0.072)
                let h = 3 + energy * (0.73 + 0.25 * cos(x * 150)) * (size.height - 3)
                let rect = CGRect(x: x * (size.width - 3.4), y: (size.height - h) / 2, width: 3.4, height: h)
                context.opacity = min(1, 0.25 + 3.5 * min(x, 1 - x))
                context.fill(Path(roundedRect: rect, cornerRadius: 2), with: fill)
            }
        }.frame(width: 278, height: 90).accessibilityHidden(true)
    }
}

struct Intro<Actions: View>: View {
    let title: String
    let caption: String
    @ViewBuilder var actions: () -> Actions

    var body: some View {
        VStack(spacing: 0) {
            Spacer(minLength: 0)
            Wave().padding(.bottom, 19)
            Text(title).font(.system(size: 27, weight: .semibold, design: .rounded))
            Text(caption).font(.system(size: 14)).foregroundStyle(Color.muted)
                .lineSpacing(4).multilineTextAlignment(.center).frame(maxWidth: 430).padding(.top, 9)
                .fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 10, content: actions).padding(.top, 22)
            Spacer(minLength: 0)
        }.padding(.horizontal, 18).frame(maxWidth: .infinity)
    }
}
