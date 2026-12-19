import SwiftUI

struct ArtifactsSheet: View {
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss

    let conversationId: String
    @State private var artifacts: [ArtifactEntry] = []
    @State private var selectedTab = 0
    @State private var isLoading = true
    @State private var errorMsg = ""
    @State private var lightbox: LightboxSelection?
    @State private var openDoc: ArtifactEntry?

    private var imageItems: [ArtifactEntry] {
        artifacts.filter { $0.isImage }
    }

    private var docItems: [ArtifactEntry] {
        artifacts.filter { !$0.isImage }
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                Picker("ประเภทไฟล์", selection: $selectedTab) {
                    Text("รูปภาพ (\(imageItems.count))").tag(0)
                    Text("เอกสาร/ไฟล์ (\(docItems.count))").tag(1)
                }
                .pickerStyle(.segmented)
                .padding()

                if isLoading {
                    Spacer()
                    ProgressView("กำลังโหลดไฟล์...")
                    Spacer()
                } else if !errorMsg.isEmpty {
                    Spacer()
                    Text(errorMsg).foregroundColor(.red).padding()
                    Spacer()
                } else if selectedTab == 0 {
                    if imageItems.isEmpty {
                        Spacer()
                        Text("ไม่มีรูปภาพในโฟลเดอร์แชทนี้").foregroundColor(.secondary)
                        Spacer()
                    } else {
                        ScrollView {
                            LazyVGrid(columns: [GridItem(.adaptive(minimum: 108), spacing: 8)], spacing: 8) {
                                ForEach(Array(imageItems.enumerated()), id: \.element.id) { idx, entry in
                                    Button {
                                        let metas = imageItems.map { a in
                                            ImageMeta(
                                                ref: a.relPath,
                                                name: a.name,
                                                alt: a.relPath,
                                                mime: "image/jpeg",
                                                exists: true,
                                                origBytes: a.sizeBytes,
                                                width: nil,
                                                height: nil,
                                                thumbUrl: a.thumbUrl ?? a.viewUrl,
                                                viewUrl: a.viewUrl,
                                                origUrl: a.origUrl ?? a.viewUrl
                                            )
                                        }
                                        lightbox = LightboxSelection(images: metas, startIndex: idx)
                                    } label: {
                                        VStack(spacing: 0) {
                                            AuthThumbnailImage(path: entry.thumbUrl ?? entry.viewUrl)
                                                .frame(height: 110)
                                                .frame(maxWidth: .infinity)
                                                .clipped()
                                            Text(entry.name)
                                                .font(.caption2)
                                                .lineLimit(1)
                                                .padding(5)
                                                .frame(maxWidth: .infinity, alignment: .leading)
                                                .background(Color(.secondarySystemBackground))
                                        }
                                        .cornerRadius(10)
                                        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Color.secondary.opacity(0.2), lineWidth: 1))
                                    }
                                    .buttonStyle(.plain)
                                }
                            }
                            .padding(.horizontal)
                            .padding(.bottom, 24)
                        }
                    }
                } else {
                    if docItems.isEmpty {
                        Spacer()
                        Text("ไม่มีเอกสารหรือไฟล์อื่น").foregroundColor(.secondary)
                        Spacer()
                    } else {
                        List(docItems) { entry in
                            Button {
                                openDoc = entry
                            } label: {
                                HStack {
                                    Text(entry.relPath)
                                        .font(.subheadline)
                                        .lineLimit(1)
                                    Spacer()
                                    Text(Formatters.bytes(entry.sizeBytes))
                                        .font(.caption)
                                        .foregroundColor(.secondary)
                                }
                            }
                            .foregroundColor(.primary)
                        }
                        .listStyle(.plain)
                    }
                }
            }
            .navigationTitle("ไฟล์และรูปในแชท")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .navigationBarTrailing) {
                    Button("ปิด") { dismiss() }
                }
            }
            .fullScreenCover(item: $lightbox) { sel in
                ImageLightboxView(selection: sel)
            }
            .sheet(item: $openDoc) { doc in
                DocReaderSheet(entry: doc)
            }
            .task {
                await load()
            }
        }
    }

    private func load() async {
        isLoading = true
        defer { isLoading = false }
        do {
            let res: ArtifactsResponse = try await store.getJSON("/api/conversations/\(conversationId)/artifacts")
            artifacts = res.artifacts
        } catch {
            errorMsg = error.localizedDescription
        }
    }
}

private struct DocReaderSheet: View {
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    let entry: ArtifactEntry
    @State private var content = ""
    @State private var isLoading = true
    @State private var errorMsg = ""

    var body: some View {
        NavigationStack {
            ScrollView {
                if isLoading {
                    ProgressView("กำลังอ่านไฟล์...").padding(40)
                } else if !errorMsg.isEmpty {
                    Text(errorMsg).foregroundColor(.red).padding()
                } else if entry.isMarkdown {
                    MarkdownView(source: content)
                        .padding()
                } else {
                    Text(content)
                        .font(.system(size: 12.5, design: .monospaced))
                        .textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding()
                }
            }
            .navigationTitle(entry.name)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .navigationBarTrailing) {
                    Button("ปิด") { dismiss() }
                }
            }
            .task {
                do {
                    content = try await store.getText(entry.viewUrl)
                } catch {
                    errorMsg = error.localizedDescription
                }
                isLoading = false
            }
        }
    }
}
