import SwiftUI
import UIKit

struct LightboxSelection: Identifiable {
    let id = UUID()
    let images: [ImageMeta]
    let startIndex: Int
}

struct ImageLightboxView: View {
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss

    let selection: LightboxSelection
    @State private var currentIndex: Int
    @State private var useHD = false
    @State private var loadedImage: UIImage?
    @State private var isLoading = false
    @State private var errorMsg = ""
    @State private var zoomScale: CGFloat = 1.0
    @State private var resetTrigger = 0
    @State private var toastMsg = ""
    @State private var shareURL: URL?

    init(selection: LightboxSelection) {
        self.selection = selection
        _currentIndex = State(initialValue: max(0, min(selection.startIndex, selection.images.count - 1)))
    }

    private var currentItem: ImageMeta? {
        guard currentIndex >= 0 && currentIndex < selection.images.count else { return nil }
        return selection.images[currentIndex]
    }

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()

            if let image = loadedImage {
                NativeZoomScrollView(
                    image: image,
                    zoomScale: $zoomScale,
                    resetTrigger: resetTrigger,
                    onSwipeLeft: { step(1) },
                    onSwipeRight: { step(-1) },
                    onSwipeDownDismiss: { dismiss() }
                )
                .ignoresSafeArea()
            }

            if isLoading {
                VStack(spacing: 10) {
                    ProgressView().tint(.white)
                    Text(useHD ? "กำลังโหลดต้นฉบับ HD..." : "กำลังโหลดรูป...")
                        .font(.caption)
                        .foregroundColor(.white.opacity(0.85))
                }
                .padding(16)
                .background(Color.black.opacity(0.72))
                .cornerRadius(14)
            } else if !errorMsg.isEmpty {
                VStack(spacing: 10) {
                    Text(errorMsg)
                        .font(.subheadline)
                        .foregroundColor(.white)
                        .multilineTextAlignment(.center)
                    Button("ลองใหม่") {
                        Task { await loadCurrent() }
                    }
                    .buttonStyle(.borderedProminent)
                }
                .padding(18)
                .background(Color.black.opacity(0.8))
                .cornerRadius(14)
                .padding(.horizontal, 24)
            }

            // Top & Bottom Chrome
            VStack {
                HStack(spacing: 12) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(currentItem?.name ?? "รูปภาพ")
                            .font(.subheadline.weight(.semibold))
                            .foregroundColor(.white)
                            .lineLimit(1)
                        Text(metaLine)
                            .font(.caption2)
                            .foregroundColor(.white.opacity(0.78))
                    }
                    Spacer()
                    Button {
                        dismiss()
                    } label: {
                        Image(systemName: "xmark")
                            .font(.system(size: 16, weight: .bold))
                            .foregroundColor(.white)
                            .frame(width: 38, height: 38)
                            .background(Color.white.opacity(0.15))
                            .clipShape(Circle())
                    }
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
                .background(Color.black.opacity(0.55))

                Spacer()

                if !toastMsg.isEmpty {
                    Text(toastMsg)
                        .font(.footnote.weight(.semibold))
                        .foregroundColor(.white)
                        .padding(.horizontal, 14)
                        .padding(.vertical, 8)
                        .background(Color.black.opacity(0.82))
                        .cornerRadius(999)
                        .padding(.bottom, 8)
                }

                HStack(spacing: 10) {
                    if selection.images.count > 1 {
                        Button { step(-1) } label: {
                            Image(systemName: "chevron.left")
                                .frame(width: 38, height: 36)
                        }
                        .disabled(currentIndex == 0)
                        Button { step(1) } label: {
                            Image(systemName: "chevron.right")
                                .frame(width: 38, height: 36)
                        }
                        .disabled(currentIndex >= selection.images.count - 1)
                    }

                    Button {
                        resetTrigger += 1
                    } label: {
                        Text(zoomScale <= 1.03 ? "1×" : String(format: "%.1f×", zoomScale))
                            .font(.caption.bold())
                            .monospacedDigit()
                            .frame(minWidth: 44, minHeight: 36)
                    }

                    Spacer()

                    Button {
                        useHD.toggle()
                        Task { await loadCurrent() }
                    } label: {
                        Text(hdLabel)
                            .font(.caption.bold())
                            .padding(.horizontal, 11)
                            .frame(height: 36)
                    }
                    .background(useHD ? Color.accentColor.opacity(0.35) : Color.white.opacity(0.14))
                    .cornerRadius(10)

                    Button {
                        Task { await saveToPhotos() }
                    } label: {
                        Image(systemName: "square.and.arrow.down")
                            .frame(width: 38, height: 36)
                    }
                    .background(Color.white.opacity(0.14))
                    .cornerRadius(10)

                    Button {
                        Task { await prepareShare() }
                    } label: {
                        Image(systemName: "square.and.arrow.up")
                            .frame(width: 38, height: 36)
                    }
                    .background(Color.white.opacity(0.14))
                    .cornerRadius(10)
                }
                .foregroundColor(.white)
                .padding(.horizontal, 12)
                .padding(.vertical, 10)
                .background(Color.black.opacity(0.55))
            }
        }
        .task(id: currentIndex) {
            await loadCurrent()
        }
        .sheet(isPresented: Binding(get: { shareURL != nil }, set: { if !$0 { shareURL = nil } })) {
            if let url = shareURL {
                ShareSheet(items: [url])
            }
        }
    }

    private var metaLine: String {
        guard let item = currentItem else { return "" }
        var parts: [String] = []
        if selection.images.count > 1 { parts.append("\(currentIndex + 1)/\(selection.images.count)") }
        if let w = item.width, let h = item.height { parts.append("\(w)×\(h)") }
        if item.origBytes > 0 { parts.append(Formatters.bytes(item.origBytes)) }
        parts.append(useHD ? "ต้นฉบับ HD" : "ปรับแต่ง iOS")
        return parts.joined(separator: " · ")
    }

    private var hdLabel: String {
        if useHD { return "HD ✓" }
        if let b = currentItem?.origBytes, b > 0 { return "HD (\(Formatters.bytes(b)))" }
        return "โหลด HD"
    }

    private func step(_ delta: Int) {
        let next = max(0, min(selection.images.count - 1, currentIndex + delta))
        guard next != currentIndex else { return }
        useHD = false
        currentIndex = next
    }

    private func loadCurrent() async {
        guard let item = currentItem else { return }
        isLoading = true
        errorMsg = ""
        loadedImage = nil
        resetTrigger += 1
        defer { isLoading = false }
        let path = useHD ? item.origUrl : item.viewUrl
        do {
            loadedImage = try await store.loadUIImage(relativePath: path)
        } catch {
            errorMsg = useHD ? "โหลดต้นฉบับ HD ไม่สำเร็จ (ไฟล์อาจใหญ่เกินหน่วยความจำ)" : error.localizedDescription
        }
    }

    private func showToast(_ msg: String) {
        toastMsg = msg
        DispatchQueue.main.asyncAfter(deadline: .now() + 2.0) {
            if toastMsg == msg { toastMsg = "" }
        }
    }

    private func saveToPhotos() async {
        guard let item = currentItem else { return }
        do {
            let data = try await store.fetchImageData(relativePath: item.origUrl)
            guard let img = UIImage(data: data) else {
                showToast("ถอดรหัสรูปไม่สำเร็จ")
                return
            }
            UIImageWriteToSavedPhotosAlbum(img, nil, nil, nil)
            showToast("บันทึกรูปลงคลังภาพแล้ว")
        } catch {
            showToast("บันทึกไม่สำเร็จ")
        }
    }

    private func prepareShare() async {
        guard let item = currentItem else { return }
        do {
            let data = try await store.fetchImageData(relativePath: item.origUrl)
            let tmp = FileManager.default.temporaryDirectory.appendingPathComponent(item.name)
            try data.write(to: tmp)
            shareURL = tmp
        } catch {
            showToast("แชร์รูปไม่สำเร็จ")
        }
    }
}

/// True native UIKit UIScrollView pinch/pan/double-tap zoom — immune to Safari reload/OOM bugs!
private struct NativeZoomScrollView: UIViewRepresentable {
    let image: UIImage
    @Binding var zoomScale: CGFloat
    let resetTrigger: Int
    let onSwipeLeft: () -> Void
    let onSwipeRight: () -> Void
    let onSwipeDownDismiss: () -> Void

    func makeCoordinator() -> Coordinator {
        Coordinator(self)
    }

    func makeUIView(context: Context) -> CenteredZoomScrollView {
        let sv = CenteredZoomScrollView()
        sv.delegate = context.coordinator
        sv.minimumZoomScale = 1.0
        sv.maximumZoomScale = 8.0
        sv.bouncesZoom = true
        sv.showsVerticalScrollIndicator = false
        sv.showsHorizontalScrollIndicator = false
        sv.backgroundColor = .black
        sv.contentInsetAdjustmentBehavior = .never

        let iv = UIImageView(image: image)
        iv.contentMode = .scaleAspectFit
        iv.isUserInteractionEnabled = true
        sv.addSubview(iv)
        sv.imageView = iv
        context.coordinator.scrollView = sv

        let doubleTap = UITapGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.handleDoubleTap(_:)))
        doubleTap.numberOfTapsRequired = 2
        sv.addGestureRecognizer(doubleTap)

        for (dir, sel) in [
            (UISwipeGestureRecognizer.Direction.left, #selector(Coordinator.handleSwipeLeft)),
            (UISwipeGestureRecognizer.Direction.right, #selector(Coordinator.handleSwipeRight)),
            (UISwipeGestureRecognizer.Direction.down, #selector(Coordinator.handleSwipeDown)),
        ] {
            let g = UISwipeGestureRecognizer(target: context.coordinator, action: sel)
            g.direction = dir
            g.delegate = context.coordinator
            sv.addGestureRecognizer(g)
        }
        return sv
    }

    func updateUIView(_ uiView: CenteredZoomScrollView, context: Context) {
        context.coordinator.parent = self
        if uiView.imageView?.image !== image {
            uiView.imageView?.image = image
            uiView.setZoomScale(1.0, animated: false)
            uiView.resetLayout()
        } else if context.coordinator.lastReset != resetTrigger {
            context.coordinator.lastReset = resetTrigger
            uiView.setZoomScale(1.0, animated: true)
            DispatchQueue.main.async {
                self.zoomScale = 1.0
            }
        }
    }

    final class Coordinator: NSObject, UIScrollViewDelegate, UIGestureRecognizerDelegate {
        var parent: NativeZoomScrollView
        weak var scrollView: CenteredZoomScrollView?
        var lastReset = 0

        init(_ parent: NativeZoomScrollView) {
            self.parent = parent
        }

        func viewForZooming(in scrollView: UIScrollView) -> UIView? {
            (scrollView as? CenteredZoomScrollView)?.imageView
        }

        func scrollViewDidZoom(_ scrollView: UIScrollView) {
            (scrollView as? CenteredZoomScrollView)?.centerContent()
            DispatchQueue.main.async {
                self.parent.zoomScale = scrollView.zoomScale
            }
        }

        @objc func handleDoubleTap(_ gesture: UITapGestureRecognizer) {
            guard let sv = scrollView, let iv = sv.imageView else { return }
            if sv.zoomScale > 1.1 {
                sv.setZoomScale(1.0, animated: true)
            } else {
                let point = gesture.location(in: iv)
                let targetScale: CGFloat = 2.5
                let w = sv.bounds.width / targetScale
                let h = sv.bounds.height / targetScale
                let rect = CGRect(x: point.x - w / 2, y: point.y - h / 2, width: w, height: h)
                sv.zoom(to: rect, animated: true)
            }
        }

        func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
            guard let sv = scrollView else { return false }
            return sv.zoomScale <= 1.05
        }

        @objc func handleSwipeLeft() {
            parent.onSwipeLeft()
        }

        @objc func handleSwipeRight() {
            parent.onSwipeRight()
        }

        @objc func handleSwipeDown() {
            parent.onSwipeDownDismiss()
        }
    }
}

final class CenteredZoomScrollView: UIScrollView {
    var imageView: UIImageView?
    private var lastBounds: CGSize = .zero

    override func layoutSubviews() {
        super.layoutSubviews()
        if bounds.size != lastBounds {
            lastBounds = bounds.size
            resetLayout()
        } else {
            centerContent()
        }
    }

    func resetLayout() {
        guard let iv = imageView, let img = iv.image, bounds.width > 0, bounds.height > 0 else { return }
        let ratio = min(bounds.width / img.size.width, bounds.height / img.size.height)
        let fittedW = img.size.width * ratio
        let fittedH = img.size.height * ratio
        iv.frame = CGRect(x: 0, y: 0, width: fittedW, height: fittedH)
        contentSize = CGSize(width: fittedW, height: fittedH)
        centerContent()
    }

    func centerContent() {
        guard let iv = imageView else { return }
        let offsetX = max((bounds.width - contentSize.width) * 0.5, 0)
        let offsetY = max((bounds.height - contentSize.height) * 0.5, 0)
        iv.center = CGPoint(x: contentSize.width * 0.5 + offsetX, y: contentSize.height * 0.5 + offsetY)
    }
}

private struct ShareSheet: UIViewControllerRepresentable {
    let items: [Any]
    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: items, applicationActivities: nil)
    }
    func updateUIViewController(_ uiViewController: UIActivityViewController, context: Context) {}
}
