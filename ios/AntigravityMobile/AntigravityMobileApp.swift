import SwiftUI

@main
struct AntigravityMobileApp: App {
    @StateObject private var store = AppStore()

    var preferredScheme: ColorScheme? {
        switch store.colorSchemePref {
        case "light": return .light
        case "dark": return .dark
        default: return nil
        }
    }

    var body: some Scene {
        WindowGroup {
            RootView()
                .environmentObject(store)
                .preferredColorScheme(preferredScheme)
                .task {
                    await store.checkSession()
                    await store.checkForAppUpdate()
                }
        }
    }
}

private struct RootView: View {
    @EnvironmentObject private var store: AppStore

    var body: some View {
        Group {
            if store.isCheckingAuth {
                VStack(spacing: 14) {
                    ProgressView()
                    Text("กำลังเชื่อมต่อ...")
                        .font(.subheadline)
                        .foregroundColor(.secondary)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(Color(.systemBackground))
            } else if store.isAuthenticated {
                ConversationListView()
            } else {
                AuthConnectView()
            }
        }
    }
}
