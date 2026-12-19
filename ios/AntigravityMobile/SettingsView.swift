import SwiftUI

struct SettingsView: View {
    @EnvironmentObject private var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @State private var isCheckingUpdate = false

    var body: some View {
        NavigationStack {
            Form {
                Section("การเชื่อมต่อ") {
                    LabeledContent("เซิร์ฟเวอร์", value: store.serverURL)
                    LabeledContent("เวอร์ชันเซิร์ฟเวอร์", value: store.serverVersion.isEmpty ? "-" : "Rust v\(store.serverVersion)")
                    LabeledContent("สถานะ agy CLI", value: store.agyAvailable ? "พร้อมใช้งาน" : "ไม่พบ")
                    TextField("โฟลเดอร์งาน (เช่น D:\\DEV)", text: $store.workdir)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                }

                Section("การแสดงผลและแบ่งหน้า") {
                    Picker("จำนวนข้อความต่อ 1 หน้า", selection: $store.pageSize) {
                        Text("15 ข้อความ").tag(15)
                        Text("25 ข้อความ").tag(25)
                        Text("40 ข้อความ").tag(40)
                        Text("60 ข้อความ").tag(60)
                    }
                    Toggle("แสดงกล่องความคิด (Thinking)", isOn: $store.showThinking)
                    Picker("ธีมสี", selection: $store.colorSchemePref) {
                        Text("ตามระบบ").tag("system")
                        Text("มืด (Dark)").tag("dark")
                        Text("สว่าง (Light)").tag("light")
                    }
                }

                Section("อัปเดตแพทช์ (GitHub)") {
                    LabeledContent("เวอร์ชันแอปปัจจุบัน", value: "v\(store.currentAppVersion)")
                    if let rel = store.latestRelease {
                        LabeledContent("เวอร์ชันล่าสุดบน GitHub", value: rel.tagName)
                        if store.updateAvailable, let url = URL(string: rel.htmlUrl) {
                            Link(destination: url) {
                                Label("เปิดหน้าดาวน์โหลดอัปเดต \(rel.tagName)", systemImage: "arrow.down.circle.fill")
                                    .foregroundColor(.accentColor)
                            }
                        }
                    }
                    Button {
                        Task {
                            isCheckingUpdate = true
                            await store.checkForAppUpdate()
                            isCheckingUpdate = false
                        }
                    } label: {
                        HStack {
                            Text("ตรวจเช็กอัปเดตจาก GitHub")
                            if isCheckingUpdate {
                                Spacer()
                                ProgressView()
                            }
                        }
                    }
                    Text("หากติดตั้งผ่าน SideStore / AltStore สามารถเพิ่ม altstore-source.json เพื่ออัปเดตแพทช์ในแอปได้ทันที")
                        .font(.caption2)
                        .foregroundColor(.secondary)
                }

                Section {
                    Button(role: .destructive) {
                        Task {
                            await store.logout()
                            dismiss()
                        }
                    } label: {
                        Text("ออกจากระบบ (เปลี่ยนเซิร์ฟเวอร์ / ล็อก PIN)")
                    }
                }
            }
            .navigationTitle("ตั้งค่า")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .navigationBarTrailing) {
                    Button("เสร็จสิ้น") { dismiss() }
                }
            }
        }
    }
}
