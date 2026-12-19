import SwiftUI

struct ChatView: View {
    @EnvironmentObject private var store: AppStore
    let initialConvId: String?

    @State private var convId: String?
    @State private var title = "แชทใหม่"
    @State private var messages: [ChatMessage] = []
    @State private var seenSeqs: Set<Int64> = []
    @State private var oldestCursor: Int64?
    @State private var latestCursor: Int64?
    @State private var totalCount = 0
    @State private var remainingCount = 0
    @State private var hasMoreOlder = false
    @State private var artifactCount = 0

    @State private var isInitialLoading = false
    @State private var isLoadingOlder = false
    @State private var hasUnreadBelow = false
    @State private var errorMsg = ""

    @State private var promptText = ""
    @State private var activeRunId: String?
    @State private var liveStreamText = ""
    @State private var liveStreamStatus = ""
    @State private var convStreamTask: Task<Void, Never>?
    @State private var runStreamTask: Task<Void, Never>?

    @State private var showArtifacts = false
    @State private var showModelPicker = false
    @State private var lightbox: LightboxSelection?
    @State private var pendingAnchorSeq: Int64?

    private var allConversationImages: [ImageMeta] {
        messages.flatMap { $0.images }
    }

    var body: some View {
        VStack(spacing: 0) {
            ZStack(alignment: .bottomTrailing) {
                ScrollViewReader { proxy in
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 12) {
                            // STRICT MANUAL STEP-BY-STEP PAGINATION (ZERO auto-scroll infinite reload!)
                            if hasMoreOlder, oldestCursor != nil {
                                HStack {
                                    Spacer()
                                    Button {
                                        Task { await loadOlder(proxy: proxy) }
                                    } label: {
                                        HStack(spacing: 6) {
                                            if isLoadingOlder { ProgressView() }
                                            Text(olderButtonTitle)
                                                .font(.footnote.weight(.semibold))
                                        }
                                        .padding(.horizontal, 16)
                                        .padding(.vertical, 9)
                                        .background(Color(.secondarySystemBackground))
                                        .cornerRadius(999)
                                    }
                                    .buttonStyle(.plain)
                                    .disabled(isLoadingOlder)
                                    Spacer()
                                }
                                .padding(.top, 8)
                            }

                            if isInitialLoading {
                                ProgressView("กำลังโหลดข้อความ...")
                                    .frame(maxWidth: .infinity)
                                    .padding(.vertical, 40)
                            } else if !errorMsg.isEmpty && messages.isEmpty {
                                Text(errorMsg)
                                    .font(.footnote)
                                    .foregroundColor(.red)
                                    .padding()
                            } else if messages.isEmpty && activeRunId == nil {
                                Text(convId == nil ? "เริ่มแชทใหม่ผ่าน agy CLI ได้ทันที" : "ยังไม่มีข้อความในบทสนทนานี้")
                                    .font(.subheadline)
                                    .foregroundColor(.secondary)
                                    .frame(maxWidth: .infinity)
                                    .padding(.vertical, 40)
                            }

                            ForEach(messages) { msg in
                                MessageBubbleView(
                                    msg: msg,
                                    showThinking: store.showThinking,
                                    onTapImage: { imgMeta in
                                        let gallery = allConversationImages
                                        let idx = gallery.firstIndex(where: { $0.ref == imgMeta.ref }) ?? 0
                                        lightbox = LightboxSelection(images: gallery, startIndex: idx)
                                    }
                                )
                                .id(msg.seq)
                            }

                            if activeRunId != nil || !liveStreamText.isEmpty {
                                VStack(alignment: .leading, spacing: 6) {
                                    HStack(spacing: 6) {
                                        if activeRunId != nil { ProgressView().scaleEffect(0.8) }
                                        Text(liveStreamStatus.isEmpty ? "AI กำลังทำงาน..." : liveStreamStatus)
                                            .font(.caption.weight(.semibold))
                                            .foregroundColor(.accentColor)
                                    }
                                    if !liveStreamText.isEmpty {
                                        MarkdownView(source: liveStreamText)
                                    }
                                }
                                .padding(12)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .background(Color(.secondarySystemGroupedBackground))
                                .cornerRadius(14)
                                .overlay(RoundedRectangle(cornerRadius: 14).stroke(Color.accentColor, lineWidth: 1))
                                .id("live_panel")
                            }

                            Color.clear.frame(height: 8).id("bottom_anchor")
                        }
                        .padding(.horizontal, 12)
                        .padding(.bottom, 12)
                    }
                    .onChange(of: messages.count) { _ in
                        if let anchor = pendingAnchorSeq {
                            pendingAnchorSeq = nil
                            DispatchQueue.main.async {
                                proxy.scrollTo(anchor, anchor: .top)
                            }
                        }
                    }
                    .overlay(alignment: .bottomTrailing) {
                        if hasUnreadBelow || !messages.isEmpty {
                            Button {
                                hasUnreadBelow = false
                                withAnimation(.easeOut(duration: 0.2)) {
                                    proxy.scrollTo("bottom_anchor", anchor: .bottom)
                                }
                            } label: {
                                Text(hasUnreadBelow ? "↓ ข้อความใหม่" : "↓ ล่างสุด")
                                    .font(.caption.weight(.semibold))
                                    .padding(.horizontal, 12)
                                    .padding(.vertical, 7)
                                    .background(hasUnreadBelow ? Color.accentColor : Color(.secondarySystemBackground))
                                    .foregroundColor(hasUnreadBelow ? .white : .primary)
                                    .cornerRadius(999)
                                    .shadow(radius: 4)
                            }
                            .padding(.trailing, 12)
                            .padding(.bottom, 10)
                            .opacity(hasUnreadBelow ? 1 : 0.72)
                        }
                    }
                    .task {
                        convId = initialConvId
                        if let cid = initialConvId {
                            await loadInitial(cid: cid, proxy: proxy)
                        }
                    }
                }
            }

            Divider()

            // Composer
            VStack(spacing: 7) {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        Button {
                            showModelPicker = true
                        } label: {
                            Text("โมเดล: \(store.selectedModelLabel)")
                                .font(.caption.weight(.semibold))
                                .padding(.horizontal, 10)
                                .padding(.vertical, 5)
                                .background(Color(.secondarySystemBackground))
                                .cornerRadius(999)
                        }
                        .buttonStyle(.plain)

                        Picker("โหมด", selection: $store.selectedMode) {
                            Text("ปกติ").tag("")
                            Text("Plan").tag("plan")
                            Text("Accept Edits").tag("accept-edits")
                        }
                        .pickerStyle(.menu)
                        .font(.caption.weight(.semibold))
                    }
                }

                HStack(alignment: .bottom, spacing: 8) {
                    TextField("พิมพ์คำสั่งส่งต่อให้ agy CLI...", text: $promptText, axis: .vertical)
                        .lineLimit(1...5)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 9)
                        .background(Color(.secondarySystemBackground))
                        .cornerRadius(14)

                    if activeRunId != nil {
                        Button {
                            if let rid = activeRunId {
                                Task { await store.stopRun(runId: rid) }
                            }
                        } label: {
                            Text("หยุด")
                                .font(.subheadline.weight(.bold))
                                .foregroundColor(.red)
                                .padding(.horizontal, 12)
                                .padding(.vertical, 9)
                                .background(Color.red.opacity(0.14))
                                .cornerRadius(12)
                        }
                    } else {
                        Button {
                            Task { await sendPrompt() }
                        } label: {
                            Image(systemName: "paperplane.fill")
                                .font(.system(size: 16, weight: .semibold))
                                .foregroundColor(.white)
                                .frame(width: 40, height: 40)
                                .background(store.agyAvailable ? Color.accentColor : Color.gray)
                                .cornerRadius(12)
                        }
                        .disabled(!store.agyAvailable || promptText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    }
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(Color(.systemBackground))
        }
        .background(Color(.systemGroupedBackground))
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .navigationBarTrailing) {
                if convId != nil {
                    Button {
                        showArtifacts = true
                    } label: {
                        HStack(spacing: 4) {
                            Image(systemName: "folder")
                            if artifactCount > 0 {
                                Text("\(artifactCount)").font(.caption.bold())
                            }
                        }
                    }
                }
            }
        }
        .sheet(isPresented: $showArtifacts) {
            if let cid = convId {
                ArtifactsSheet(conversationId: cid)
            }
        }
        .sheet(isPresented: $showModelPicker) {
            ModelPickerSheet()
        }
        .fullScreenCover(item: $lightbox) { sel in
            ImageLightboxView(selection: sel)
        }
        .onDisappear {
            convStreamTask?.cancel()
            runStreamTask?.cancel()
        }
    }

    private var olderButtonTitle: String {
        if isLoadingOlder { return "กำลังโหลดข้อความเก่า..." }
        let batch = min(store.pageSize, max(remainingCount, 1))
        return "โหลดข้อความเก่าเพิ่ม (\(batch) จากเหลือ \(remainingCount))"
    }

    private func loadInitial(cid: String, proxy: ScrollViewProxy) async {
        isInitialLoading = true
        defer { isInitialLoading = false }
        errorMsg = ""
        do {
            let page: MessagesPage = try await store.getJSON("/api/conversations/\(cid)/messages?limit=\(store.pageSize)")
            title = page.title
            messages = page.messages
            seenSeqs = Set(page.messages.map { $0.seq })
            oldestCursor = page.oldestStepIndex
            latestCursor = page.latestStepIndex
            totalCount = page.totalCount
            remainingCount = page.remainingCount
            hasMoreOlder = page.hasMore
            artifactCount = page.artifactCount
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.08) {
                proxy.scrollTo("bottom_anchor", anchor: .bottom)
            }
            startConvStream(cid: cid)
        } catch {
            errorMsg = error.localizedDescription
        }
    }

    private func loadOlder(proxy: ScrollViewProxy) async {
        guard let cid = convId, let cursor = oldestCursor, hasMoreOlder, !isLoadingOlder else { return }
        isLoadingOlder = true
        defer { isLoadingOlder = false }

        do {
            let page: MessagesPage = try await store.getJSON(
                "/api/conversations/\(cid)/messages?before=\(cursor)&limit=\(store.pageSize)"
            )
            let fresh = page.messages.filter { !seenSeqs.contains($0.seq) }
            guard !fresh.isEmpty else {
                hasMoreOlder = page.hasMore && page.oldestStepIndex != cursor
                remainingCount = page.remainingCount
                return
            }
            // Pin exact first visible message so view never jumps or loops!
            let anchor = messages.first?.seq
            pendingAnchorSeq = anchor
            for m in fresh { seenSeqs.insert(m.seq) }
            messages.insert(contentsOf: fresh, at: 0)
            oldestCursor = page.oldestStepIndex
            hasMoreOlder = page.hasMore
            remainingCount = page.remainingCount
            if let anchor {
                DispatchQueue.main.async {
                    proxy.scrollTo(anchor, anchor: .top)
                }
            }
        } catch {
            errorMsg = error.localizedDescription
        }
    }

    private func startConvStream(cid: String) {
        convStreamTask?.cancel()
        convStreamTask = Task {
            while !Task.isCancelled {
                do {
                    let bytes = try await store.streamBytes(path: "/api/conversations/\(cid)/stream")
                    var curEvent = ""
                    for try await line in bytes.lines {
                        if Task.isCancelled { return }
                        if line.hasPrefix("event:") {
                            curEvent = line.dropFirst(6).trimmingCharacters(in: .whitespaces)
                        } else if line.hasPrefix("data:") && curEvent == "updated" {
                            await fetchNewTail(cid: cid)
                            curEvent = ""
                        }
                    }
                } catch {
                    if Task.isCancelled { return }
                    try? await Task.sleep(nanoseconds: 3_000_000_000)
                }
            }
        }
    }

    private func fetchNewTail(cid: String) async {
        guard let after = latestCursor else { return }
        do {
            let page: MessagesPage = try await store.getJSON(
                "/api/conversations/\(cid)/messages?after=\(after)&limit=50"
            )
            let fresh = page.messages.filter { !seenSeqs.contains($0.seq) }
            guard !fresh.isEmpty else { return }
            for m in fresh { seenSeqs.insert(m.seq) }
            messages.append(contentsOf: fresh)
            latestCursor = page.latestStepIndex
            totalCount = page.totalCount
            artifactCount = page.artifactCount
            hasUnreadBelow = true
        } catch {}
    }

    private func sendPrompt() async {
        let prompt = promptText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !prompt.isEmpty, activeRunId == nil else { return }
        promptText = ""
        liveStreamText = ""
        liveStreamStatus = "กำลังส่งคำสั่งผ่าน agy CLI..."

        do {
            let runId = try await store.startPrompt(conversationId: convId, prompt: prompt)
            activeRunId = runId
            startRunStream(runId: runId)
        } catch {
            liveStreamStatus = "ผิดพลาด"
            liveStreamText = error.localizedDescription
        }
    }

    private func startRunStream(runId: String) {
        runStreamTask?.cancel()
        runStreamTask = Task {
            var targetConv = convId
            do {
                let bytes = try await store.streamBytes(path: "/api/runs/\(runId)/stream")
                var evName = ""
                for try await line in bytes.lines {
                    if Task.isCancelled { return }
                    if line.hasPrefix("event:") {
                        evName = line.dropFirst(6).trimmingCharacters(in: .whitespaces)
                    } else if line.hasPrefix("data:") {
                        let jsonStr = line.dropFirst(5).trimmingCharacters(in: .whitespaces)
                        if let data = jsonStr.data(using: .utf8),
                           let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] {
                            if let cid = obj["conversation_id"] as? String, !cid.isEmpty {
                                targetConv = cid
                                if convId == nil { convId = cid }
                            }
                            let inner = obj["data"] as? [String: Any]
                            if evName == "init" {
                                liveStreamStatus = "AI กำลังทำงาน..."
                            } else if evName == "step_update",
                                      let su = inner?["step_update"] as? [String: Any] {
                                if let delta = su["text_delta"] as? String {
                                    liveStreamText += delta
                                    liveStreamStatus = "AI กำลังตอบ..."
                                } else if let st = su["step_type"] as? String {
                                    liveStreamStatus = st
                                }
                            } else if evName == "result",
                                      let res = inner?["result"] as? [String: Any],
                                      let resp = res["response"] as? String,
                                      liveStreamText.isEmpty {
                                liveStreamText = resp
                            } else if evName == "error" {
                                liveStreamStatus = "ผิดพลาด"
                                if let msg = inner?["message"] as? String {
                                    liveStreamText = msg
                                }
                            } else if evName == "stopped" {
                                liveStreamStatus = "หยุดการทำงานแล้ว"
                            } else if evName == "done" {
                                liveStreamStatus = "เสร็จสิ้น"
                            }
                        }
                    }
                }
            } catch {
                liveStreamStatus = "การเชื่อมต่อสตรีมขาด"
            }
            activeRunId = nil
            if let cid = targetConv {
                convId = cid
                if let page: MessagesPage = try? await store.getJSON("/api/conversations/\(cid)/messages?limit=\(store.pageSize)") {
                    title = page.title
                    messages = page.messages
                    seenSeqs = Set(page.messages.map { $0.seq })
                    oldestCursor = page.oldestStepIndex
                    latestCursor = page.latestStepIndex
                    hasMoreOlder = page.hasMore
                    remainingCount = page.remainingCount
                    artifactCount = page.artifactCount
                    liveStreamText = ""
                    liveStreamStatus = ""
                    startConvStream(cid: cid)
                }
            }
        }
    }
}

private struct MessageBubbleView: View {
    let msg: ChatMessage
    let showThinking: Bool
    let onTapImage: (ImageMeta) -> Void

    var body: some View {
        VStack(alignment: msg.role == "user" ? .trailing : .leading, spacing: 4) {
            HStack(spacing: 6) {
                Text(roleLabel)
                    .font(.caption2.weight(.semibold))
                    .foregroundColor(.secondary)
                Text(Formatters.clock(iso: msg.createdAt))
                    .font(.caption2)
                    .foregroundColor(.secondary)
            }
            .padding(.horizontal, 4)

            VStack(alignment: .leading, spacing: 8) {
                if showThinking, let thinking = msg.thinking, !thinking.isEmpty {
                    DisclosureGroup("ความคิด (\(thinking.count) ตัวอักษร)") {
                        Text(thinking)
                            .font(.caption)
                            .foregroundColor(.secondary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.top, 4)
                    }
                    .font(.caption.weight(.semibold))
                }

                if !msg.toolCalls.isEmpty {
                    DisclosureGroup("เรียกใช้เครื่องมือ \(msg.toolCalls.count) รายการ") {
                        VStack(alignment: .leading, spacing: 4) {
                            ForEach(Array(msg.toolCalls.enumerated()), id: \.offset) { _, tc in
                                HStack(alignment: .top, spacing: 6) {
                                    Text(tc.name)
                                        .font(.system(size: 11.5, design: .monospaced))
                                        .foregroundColor(.accentColor)
                                    Text(tc.summary)
                                        .font(.caption2)
                                        .foregroundColor(.secondary)
                                        .lineLimit(2)
                                }
                            }
                        }
                        .padding(.top, 4)
                    }
                    .font(.caption.weight(.semibold))
                }

                if !msg.text.isEmpty {
                    MarkdownView(source: msg.text)
                }

                if !msg.images.isEmpty {
                    let cols = msg.images.count == 1
                        ? [GridItem(.flexible())]
                        : [GridItem(.adaptive(minimum: 120), spacing: 8)]
                    LazyVGrid(columns: cols, spacing: 8) {
                        ForEach(msg.images) { im in
                            Button {
                                onTapImage(im)
                            } label: {
                                VStack(spacing: 0) {
                                    AuthThumbnailImage(path: im.thumbUrl)
                                        .frame(maxHeight: msg.images.count == 1 ? 260 : 140)
                                        .frame(maxWidth: .infinity)
                                        .clipped()
                                    HStack {
                                        Text(im.name)
                                            .lineLimit(1)
                                        Spacer()
                                        Text(Formatters.bytes(im.origBytes))
                                    }
                                    .font(.caption2)
                                    .foregroundColor(.secondary)
                                    .padding(.horizontal, 8)
                                    .padding(.vertical, 5)
                                    .background(Color(.tertiarySystemBackground))
                                }
                                .cornerRadius(12)
                                .overlay(RoundedRectangle(cornerRadius: 12).stroke(Color.secondary.opacity(0.24), lineWidth: 1))
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }

                ForEach(msg.missingImages, id: \.self) { mp in
                    let name = mp.split(whereSeparator: { $0 == "/" || $0 == "\\" }).last.map(String.init) ?? mp
                    Text("ไม่พบไฟล์รูปบนเครื่อง: \(name)")
                        .font(.caption2)
                        .foregroundColor(.secondary)
                        .padding(6)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Color(.tertiarySystemBackground))
                        .cornerRadius(8)
                }
            }
            .padding(12)
            .background(bubbleColor)
            .cornerRadius(16)
            .overlay(RoundedRectangle(cornerRadius: 16).stroke(Color.secondary.opacity(0.18), lineWidth: 1))
            .frame(maxWidth: msg.role == "user" ? 320 : .infinity, alignment: msg.role == "user" ? .trailing : .leading)
        }
        .frame(maxWidth: .infinity, alignment: msg.role == "user" ? .trailing : .leading)
    }

    private var roleLabel: String {
        switch msg.role {
        case "user": return "คุณ"
        case "assistant": return msg.model.map { "AI · \($0)" } ?? "AI"
        case "tool_media": return "รูปจากเครื่องมือ"
        default: return "ระบบ"
        }
    }

    private var bubbleColor: Color {
        switch msg.role {
        case "user": return Color.accentColor.opacity(0.16)
        case "assistant": return Color(.secondarySystemGroupedBackground)
        default: return Color(.tertiarySystemBackground)
        }
    }
}

struct AuthThumbnailImage: View {
    @EnvironmentObject private var store: AppStore
    let path: String
    @State private var image: UIImage?
    @State private var failed = false

    var body: some View {
        ZStack {
            Color(.tertiarySystemBackground)
            if let img = image {
                Image(uiImage: img)
                    .resizable()
                    .scaledToFit()
            } else if failed {
                VStack(spacing: 4) {
                    Image(systemName: "photo.badge.exclamationmark")
                        .foregroundColor(.secondary)
                    Text("โหลดรูปไม่ได้")
                        .font(.caption2)
                        .foregroundColor(.secondary)
                }
                .padding(8)
            } else {
                ProgressView()
            }
        }
        .task(id: path) {
            do {
                image = try await store.loadUIImage(relativePath: path)
            } catch {
                failed = true
            }
        }
    }
}

private struct ModelPickerSheet: View {
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                Button {
                    store.selectedModelId = ""
                    store.selectedModelLabel = "ค่าเริ่มต้น"
                    dismiss()
                } label: {
                    HStack {
                        Text("ค่าเริ่มต้นของ agy CLI")
                        Spacer()
                        if store.selectedModelId.isEmpty {
                            Image(systemName: "checkmark").foregroundColor(.accentColor)
                        }
                    }
                }
                .foregroundColor(.primary)

                ForEach(store.models) { m in
                    Button {
                        store.selectedModelId = m.id
                        store.selectedModelLabel = m.label
                        dismiss()
                    } label: {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(m.label).font(.subheadline)
                                Text(m.id).font(.caption2).foregroundColor(.secondary)
                            }
                            Spacer()
                            if store.selectedModelId == m.id {
                                Image(systemName: "checkmark").foregroundColor(.accentColor)
                            }
                        }
                    }
                    .foregroundColor(.primary)
                }
            }
            .navigationTitle("เลือกโมเดล")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .navigationBarTrailing) {
                    Button("ปิด") { dismiss() }
                }
            }
        }
    }
}
