import SwiftUI

struct ConversationListView: View {
    @EnvironmentObject private var store: AppStore
    @State private var conversations: [ConversationSummary] = []
    @State private var total = 0
    @State private var hasMore = false
    @State private var searchText = ""
    @State private var isLoading = false
    @State private var errorMsg = ""
    @State private var showSettings = false
    @State private var openNewChat = false
    @State private var searchTask: Task<Void, Never>?

    var body: some View {
        NavigationStack {
            List {
                if !errorMsg.isEmpty {
                    Section {
                        Text(errorMsg)
                            .font(.footnote)
                            .foregroundColor(.red)
                    }
                }

                Section {
                    ForEach(conversations) { item in
                        NavigationLink(value: item.id) {
                            ConversationRow(item: item)
                        }
                    }
                } header: {
                    if total > 0 {
                        Text("พบ \(total) บทสนทนา (แสดง \(conversations.count))")
                    }
                }

                if hasMore {
                    Section {
                        Button {
                            Task { await load(reset: false) }
                        } label: {
                            HStack {
                                Spacer()
                                if isLoading {
                                    ProgressView()
                                } else {
                                    Text("โหลดรายการเก่าเพิ่ม")
                                        .fontWeight(.semibold)
                                }
                                Spacer()
                            }
                        }
                        .disabled(isLoading)
                    }
                }

                if conversations.isEmpty && !isLoading && errorMsg.isEmpty {
                    Section {
                        Text("ไม่พบบทสนทนา")
                            .foregroundColor(.secondary)
                            .frame(maxWidth: .infinity, alignment: .center)
                            .padding(.vertical, 20)
                    }
                }
            }
            .listStyle(.insetGrouped)
            .navigationTitle("Antigravity")
            .searchable(text: $searchText, prompt: "ค้นหาชื่อแชท หรือ ID...")
            .refreshable {
                await load(reset: true)
            }
            .toolbar {
                ToolbarItem(placement: .navigationBarLeading) {
                    Button {
                        showSettings = true
                    } label: {
                        Image(systemName: store.updateAvailable ? "gearshape.fill" : "gearshape")
                            .overlay(alignment: .topTrailing) {
                                if store.updateAvailable {
                                    Circle()
                                        .fill(Color.orange)
                                        .frame(width: 8, height: 8)
                                        .offset(x: 3, y: -2)
                                }
                            }
                    }
                }
                ToolbarItem(placement: .navigationBarTrailing) {
                    Button {
                        openNewChat = true
                    } label: {
                        Label("แชทใหม่", systemImage: "square.and.pencil")
                    }
                }
            }
            .navigationDestination(for: String.self) { convId in
                ChatView(initialConvId: convId)
            }
            .navigationDestination(isPresented: $openNewChat) {
                ChatView(initialConvId: nil)
            }
            .sheet(isPresented: $showSettings) {
                SettingsView()
            }
            .onChange(of: searchText) { newValue in
                searchTask?.cancel()
                searchTask = Task {
                    try? await Task.sleep(nanoseconds: 260_000_000)
                    if !Task.isCancelled {
                        await load(reset: true, query: newValue)
                    }
                }
            }
            .task {
                if conversations.isEmpty {
                    await load(reset: true)
                }
            }
        }
    }

    private func load(reset: Bool, query: String? = nil) async {
        if isLoading { return }
        isLoading = true
        defer { isLoading = false }
        errorMsg = ""

        let q = (query ?? searchText).trimmingCharacters(in: .whitespacesAndNewlines)
        let offset = reset ? 0 : conversations.count
        var comps = URLComponents()
        comps.path = "/api/conversations"
        var items = [
            URLQueryItem(name: "offset", value: String(offset)),
            URLQueryItem(name: "limit", value: "30"),
        ]
        if !q.isEmpty {
            items.append(URLQueryItem(name: "q", value: q))
        }
        comps.queryItems = items

        do {
            let res: ConversationListResponse = try await store.getJSON(comps.string ?? "/api/conversations?limit=30")
            total = res.total
            hasMore = res.hasMore
            if reset {
                conversations = res.conversations
            } else {
                conversations.append(contentsOf: res.conversations)
            }
        } catch {
            errorMsg = error.localizedDescription
        }
    }
}

private struct ConversationRow: View {
    let item: ConversationSummary

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(alignment: .firstTextBaseline) {
                Text(item.title)
                    .font(.subheadline.weight(.semibold))
                    .lineLimit(1)
                Spacer(minLength: 8)
                Text(Formatters.relativeTime(ms: item.updatedMs))
                    .font(.caption2)
                    .foregroundColor(.secondary)
            }
            if !item.preview.isEmpty {
                Text(item.preview)
                    .font(.caption)
                    .foregroundColor(.secondary)
                    .lineLimit(2)
            }
            if item.imageCount > 0 || item.artifactCount > 0 {
                HStack(spacing: 8) {
                    if item.imageCount > 0 {
                        Label("\(item.imageCount)", systemImage: "photo")
                    }
                    if item.artifactCount > 0 {
                        Label("\(item.artifactCount)", systemImage: "doc")
                    }
                }
                .font(.caption2)
                .foregroundColor(.accentColor)
            }
        }
        .padding(.vertical, 3)
    }
}
