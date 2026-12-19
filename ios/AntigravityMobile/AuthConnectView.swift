import SwiftUI

struct AuthConnectView: View {
    @EnvironmentObject private var store: AppStore
    @State private var urlText = ""
    @State private var pinText = ""
    @State private var isLoading = false
    @State private var errorMsg = ""

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 22) {
                    Image(systemName: "arrow.up.circle.fill")
                        .font(.system(size: 56))
                        .foregroundColor(.accentColor)
                        .padding(.top, 26)

                    VStack(spacing: 6) {
                        Text("Antigravity Mobile")
                            .font(.title2.bold())
                        Text("เชื่อมต่อกับเซิร์ฟเวอร์ Rust บน PC ผ่าน Wi-Fi, Tailscale หรือ Cloudflare Tunnel")
                            .font(.subheadline)
                            .foregroundColor(.secondary)
                            .multilineTextAlignment(.center)
                    }

                    VStack(alignment: .leading, spacing: 14) {
                        VStack(alignment: .leading, spacing: 6) {
                            Text("URL เซิร์ฟเวอร์")
                                .font(.caption.weight(.semibold))
                                .foregroundColor(.secondary)
                            TextField("http://192.168.1.100:8787", text: $urlText)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                                .keyboardType(.URL)
                                .padding(12)
                                .background(Color(.secondarySystemBackground))
                                .cornerRadius(12)
                        }

                        VStack(alignment: .leading, spacing: 6) {
                            Text("รหัส PIN จากหน้าต่างเซิร์ฟเวอร์")
                                .font(.caption.weight(.semibold))
                                .foregroundColor(.secondary)
                            SecureField("รหัส PIN 6+ หลัก", text: $pinText)
                                .keyboardType(.numberPad)
                                .padding(12)
                                .background(Color(.secondarySystemBackground))
                                .cornerRadius(12)
                        }

                        if !errorMsg.isEmpty {
                            Text(errorMsg)
                                .font(.footnote)
                                .foregroundColor(.red)
                                .fixedSize(horizontal: false, vertical: true)
                        }

                        Button {
                            Task { await connect() }
                        } label: {
                            HStack {
                                if isLoading { ProgressView().tint(.white) }
                                Text(isLoading ? "กำลังเชื่อมต่อ..." : "เข้าสู่ระบบ")
                                    .fontWeight(.semibold)
                            }
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 13)
                        }
                        .buttonStyle(.borderedProminent)
                        .disabled(isLoading || urlText.trimmingCharacters(in: .whitespaces).isEmpty || pinText.trimmingCharacters(in: .whitespaces).isEmpty)
                    }
                    .padding(18)
                    .background(Color(.secondarySystemGroupedBackground))
                    .cornerRadius(18)

                    VStack(alignment: .leading, spacing: 6) {
                        Text("ตัวอย่าง URL")
                            .font(.caption.bold())
                            .foregroundColor(.secondary)
                        Text("• Wi-Fi ในบ้าน: http://192.168.1.100:8787")
                        Text("• Tailscale (4G/5G): https://ชื่อเครื่อง.ts.net")
                        Text("• Cloudflare Tunnel: https://xxx.trycloudflare.com")
                    }
                    .font(.caption)
                    .foregroundColor(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 6)
                }
                .padding(.horizontal, 20)
                .padding(.bottom, 32)
            }
            .background(Color(.systemGroupedBackground))
            .navigationBarHidden(true)
            .onAppear {
                if urlText.isEmpty {
                    urlText = store.serverURL
                }
            }
        }
    }

    private func connect() async {
        errorMsg = ""
        isLoading = true
        defer { isLoading = false }
        do {
            try await store.login(url: urlText, pin: pinText)
            pinText = ""
        } catch {
            errorMsg = error.localizedDescription
        }
    }
}
