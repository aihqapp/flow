import SwiftUI

struct PlanReviewView: View {
    @ObservedObject var task: FlowTask
    let review: TaskReview
    var conversation = false
    @StateObject private var outline = ControlBadges()

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let previous = task.plan?.previousScope {
                Label { Text(verbatim: "Target changed from " + previous) } icon: {
                    Image(systemName: "arrow.triangle.swap")
                }.foregroundStyle(.orange)
            }
            Label { Text(verbatim: review.scope) } icon: {
                Image(systemName: task.options.browser ? "globe" : "macwindow")
            }.fontWeight(.semibold)
            if review.kind == .share {
                Label { Text(verbatim: task.options.reviewLabel) } icon: { Image(systemName: "network") }
            }
            if !review.reason.isEmpty && review.reason != task.status {
                Text(verbatim: review.reason)
            }
            if review.kind == .share {
                if review.plannerImage {
                    Label("The diagram contains only shared control positions. App pixels and local vision captures stay on this Mac.", systemImage: "rectangle.dashed")
                }
                if task.options.planner == .local {
                    Text("A local server can forward this data.").foregroundStyle(Color.muted)
                }
                Text(conversation ? "Only share this context if you trust the provider. Routine actions may run automatically."
                     : "Click Share for planning to request a proposal. You’ll review actions separately.")
            } else if review.kind == .plan {
                Text("Click Approve plan to run the routine steps below. Flow asks again for sensitive actions or a changed plan.")
            } else if review.kind == .action {
                Text(conversation ? "Confirm this action before Flow continues." : "Only the highlighted action can run with this approval.")
            } else if review.kind == .sensitive {
                Label("Check the exact action, destination and values before confirming.", systemImage: "exclamationmark.shield")
                    .foregroundStyle(.orange)
            }
            if !review.rows.isEmpty {
                if !conversation { Text("What Flow will verify").font(.headline) }
                ForEach(review.rows, id: \.ordinal) { row in
                    step(row)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .onAppear {
            guard !conversation, !task.options.browser, let row = review.rows.first(where: { $0.ordinal == review.current }),
                  let box = row.bounds, abs(box.x) < 100_000, abs(box.y) < 100_000,
                  (0.0...100_000).contains(box.width), (0.0...100_000).contains(box.height) else { return }
            outline.show([WindowControl(bounds: box, ref: "", name: "", role: "")], outline: true)
        }
        .onDisappear { outline.hide() }
        .onReceive(task.$plan) { if $0?.review?.id != review.id { outline.hide() } }
    }

    private func step(_ row: ReviewRow) -> some View {
        let active = review.current == row.ordinal
        let sensitive = row.classification == .sensitive
        return VStack(alignment: .leading, spacing: 5) {
            let action = row.operation == "open_app"
                ? "Open " + row.target
                : row.operation.replacingOccurrences(of: "_", with: " ") + " · " + row.target
            Text(verbatim: "\(row.ordinal). " + action)
                .fontWeight(.semibold)
            if sensitive {
                Label(active && review.kind == .sensitive ? "Confirm now" : "Separate confirmation",
                      systemImage: "lock.shield").font(.callout.bold()).foregroundStyle(.orange)
            }
            Text(verbatim: row.effect)
            if row.operation == "switch_app" {
                Text("After switching, Flow will ask you to review actions in the new window.").foregroundStyle(Color.muted)
            } else if task.options.browser && row.operation == "set_text" {
                if sensitive && row.proof == "confirmation" {
                    Label("Check the destination and value. A submission can persist after this browser closes.", systemImage: "exclamationmark.triangle")
                        .foregroundStyle(.orange)
                } else if !sensitive {
                    Label("Local draft only", systemImage: "square.and.pencil")
                }
            }
            if !row.values.isEmpty {
                Text(verbatim: row.values).font(.system(size: 13, design: .monospaced))
            }
            Label { Text(verbatim: row.proof) } icon: {
                Image(systemName: "checkmark.magnifyingglass")
            }.foregroundStyle(Color.muted)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(12)
        .background(active ? Color.wash : Color.rail, in: RoundedRectangle(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(active ? Color.violet : .clear))
    }
}
