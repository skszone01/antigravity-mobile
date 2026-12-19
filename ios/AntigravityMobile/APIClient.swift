import Foundation
import Security
import UIKit

enum KeychainStore {
    private static let service = "com.skszone01.antigravitymobile"
    private static let tokenAccount = "session_token"

    static func saveToken(_ token: String) {
        let data = Data(token.utf8)
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: tokenAccount,
        ]
        SecItemDelete(query as CFDictionary)
        var attrs = query
        attrs[kSecValueData as String] = data
        attrs[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlock
        SecItemAdd(attrs as CFDictionary, nil)
    }

    static func loadToken() -> String? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: tokenAccount,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        guard status == errSecSuccess, let data = item as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }

    static func deleteToken() {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: tokenAccount,
        ]
        SecItemDelete(query as CFDictionary)
    }
}

enum APIError: LocalizedError {
    case invalidURL
    case unauthorized
    case server(String)
    case network(Error)

    var errorDescription: String? {
        switch self {
        case .invalidURL: return "URL เซิร์ฟเวอร์ไม่ถูกต้อง"
        case .unauthorized: return "เซสชันหมดอายุ กรุณาใส่รหัส PIN ใหม่"
        case .server(let msg): return msg
        case .network(let err): return err.localizedDescription
        }
    }
}

final class ImageMemoryCache {
    static let shared = ImageMemoryCache()
    private let cache = NSCache<NSString, UIImage>()

    private init() {
        cache.totalCostLimit = 80 * 1024 * 1024 // 80 MB safe ceiling on iOS
        cache.countLimit = 180
    }

    func image(for key: String) -> UIImage? {
        cache.object(forKey: key as NSString)
    }

    func set(_ image: UIImage, for key: String) {
        let cost = Int(image.size.width * image.size.height * image.scale * image.scale * 4)
        cache.setObject(image, forKey: key as NSString, cost: max(1, cost))
    }

    func clear() {
        cache.removeAllObjects()
    }
}

@MainActor
final class AppStore: ObservableObject {
    static let repoSlug = "skszone01/antigravity-mobile"

    @Published var serverURL: String {
        didSet { UserDefaults.standard.set(serverURL, forKey: "ag_server_url") }
    }
    @Published var pageSize: Int {
        didSet { UserDefaults.standard.set(pageSize, forKey: "ag_page_size") }
    }
    @Published var showThinking: Bool {
        didSet { UserDefaults.standard.set(showThinking, forKey: "ag_show_thinking") }
    }
    @Published var colorSchemePref: String {
        didSet { UserDefaults.standard.set(colorSchemePref, forKey: "ag_theme") }
    }
    @Published var selectedModelId: String {
        didSet { UserDefaults.standard.set(selectedModelId, forKey: "ag_model_id") }
    }
    @Published var selectedModelLabel: String {
        didSet { UserDefaults.standard.set(selectedModelLabel, forKey: "ag_model_label") }
    }
    @Published var selectedMode: String {
        didSet { UserDefaults.standard.set(selectedMode, forKey: "ag_mode") }
    }
    @Published var workdir: String {
        didSet { UserDefaults.standard.set(workdir, forKey: "ag_workdir") }
    }

    @Published var isAuthenticated = false
    @Published var isCheckingAuth = true
    @Published var agyAvailable = false
    @Published var serverVersion = ""
    @Published var defaultWorkdir = ""
    @Published var models: [ModelInfo] = []
    @Published var latestRelease: GitHubRelease?
    @Published var updateAvailable = false

    private(set) var sessionToken: String?
    private let session: URLSession

    init() {
        self.serverURL = UserDefaults.standard.string(forKey: "ag_server_url") ?? ""
        let ps = UserDefaults.standard.integer(forKey: "ag_page_size")
        self.pageSize = ps > 0 ? ps : 25
        if UserDefaults.standard.object(forKey: "ag_show_thinking") == nil {
            self.showThinking = true
        } else {
            self.showThinking = UserDefaults.standard.bool(forKey: "ag_show_thinking")
        }
        self.colorSchemePref = UserDefaults.standard.string(forKey: "ag_theme") ?? "system"
        self.selectedModelId = UserDefaults.standard.string(forKey: "ag_model_id") ?? ""
        self.selectedModelLabel = UserDefaults.standard.string(forKey: "ag_model_label") ?? "ค่าเริ่มต้น"
        self.selectedMode = UserDefaults.standard.string(forKey: "ag_mode") ?? ""
        self.workdir = UserDefaults.standard.string(forKey: "ag_workdir") ?? ""
        self.sessionToken = KeychainStore.loadToken()

        let cfg = URLSessionConfiguration.default
        cfg.timeoutIntervalForRequest = 25
        cfg.timeoutIntervalForResource = 300
        cfg.urlCache = URLCache(memoryCapacity: 32 * 1024 * 1024, diskCapacity: 120 * 1024 * 1024)
        self.session = URLSession(configuration: cfg)
    }

    var currentAppVersion: String {
        Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "0.1.0"
    }

    func normalizedBaseURL(_ raw: String? = nil) -> String {
        var s = (raw ?? serverURL).trimmingCharacters(in: .whitespacesAndNewlines)
        while s.hasSuffix("/") { s.removeLast() }
        if !s.isEmpty && !s.hasPrefix("http://") && !s.hasPrefix("https://") {
            s = "http://" + s
        }
        return s
    }

    func makeRequest(path: String, method: String = "GET", body: Data? = nil, baseOverride: String? = nil) throws -> URLRequest {
        let base = normalizedBaseURL(baseOverride)
        guard let url = URL(string: base + path) else { throw APIError.invalidURL }
        var req = URLRequest(url: url)
        req.httpMethod = method
        if let token = sessionToken, !token.isEmpty {
            req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        }
        if let body {
            req.httpBody = body
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        return req
    }

    func checkSession() async {
        isCheckingAuth = true
        defer { isCheckingAuth = false }
        guard !normalizedBaseURL().isEmpty else {
            isAuthenticated = false
            return
        }
        do {
            let health: HealthResponse = try await getJSON("/api/health", allowUnauthorized: true)
            agyAvailable = health.agyAvailable
            serverVersion = health.version
            defaultWorkdir = health.defaultWorkdir ?? ""
            if workdir.isEmpty, let wd = health.defaultWorkdir, !wd.isEmpty {
                workdir = wd
            }
            isAuthenticated = health.authenticated
            if isAuthenticated {
                await fetchModels()
            }
        } catch {
            isAuthenticated = false
        }
    }

    func login(url: String, pin: String) async throws {
        let cleanURL = normalizedBaseURL(url)
        let payload = try JSONEncoder().encode(["pin": pin])
        let req = try makeRequest(path: "/api/auth/login", method: "POST", body: payload, baseOverride: cleanURL)
        let (data, resp) = try await perform(req)
        guard let http = resp as? HTTPURLResponse else { throw APIError.server("ไม่สามารถอ่านคำตอบจากเซิร์ฟเวอร์") }
        if http.statusCode != 200 {
            let errMsg = (try? JSONDecoder().decode(ErrorResponse.self, from: data))?.error ?? "รหัส PIN ไม่ถูกต้อง (HTTP \(http.statusCode))"
            throw APIError.server(errMsg)
        }
        let parsed = try JSONDecoder().decode(LoginResponse.self, from: data)
        if let tok = parsed.token, !tok.isEmpty {
            self.sessionToken = tok
            KeychainStore.saveToken(tok)
        }
        self.serverURL = cleanURL
        await checkSession()
        if !isAuthenticated {
            throw APIError.server("เชื่อมต่อสำเร็จแต่ตรวจสอบสิทธิ์ไม่ผ่าน")
        }
    }

    func logout() async {
        if let req = try? makeRequest(path: "/api/auth/logout", method: "POST") {
            _ = try? await session.data(for: req)
        }
        sessionToken = nil
        KeychainStore.deleteToken()
        ImageMemoryCache.shared.clear()
        isAuthenticated = false
    }

    func getJSON<T: Decodable>(_ path: String, allowUnauthorized: Bool = false) async throws -> T {
        let req = try makeRequest(path: path)
        let (data, resp) = try await perform(req)
        guard let http = resp as? HTTPURLResponse else { throw APIError.server("คำตอบไม่ถูกต้อง") }
        if http.statusCode == 401 {
            if !allowUnauthorized {
                isAuthenticated = false
                throw APIError.unauthorized
            }
        }
        if !(200..<300).contains(http.statusCode) {
            let msg = (try? JSONDecoder().decode(ErrorResponse.self, from: data))?.error ?? "HTTP \(http.statusCode)"
            throw APIError.server(msg)
        }
        return try JSONDecoder().decode(T.self, from: data)
    }

    func getText(_ path: String) async throws -> String {
        let req = try makeRequest(path: path)
        let (data, resp) = try await perform(req)
        guard let http = resp as? HTTPURLResponse else { throw APIError.server("คำตอบไม่ถูกต้อง") }
        if http.statusCode == 401 {
            isAuthenticated = false
            throw APIError.unauthorized
        }
        guard (200..<300).contains(http.statusCode) else {
            throw APIError.server("HTTP \(http.statusCode)")
        }
        return String(decoding: data, as: UTF8.self)
    }

    func fetchModels() async {
        if let res: ModelsResponse = try? await getJSON("/api/models") {
            models = res.models
            agyAvailable = res.agyAvailable
        }
    }

    func fetchImageData(relativePath: String) async throws -> Data {
        let req = try makeRequest(path: relativePath)
        let (data, resp) = try await perform(req)
        guard let http = resp as? HTTPURLResponse else { throw APIError.server("โหลดรูปไม่สำเร็จ") }
        if http.statusCode == 401 {
            isAuthenticated = false
            throw APIError.unauthorized
        }
        guard (200..<300).contains(http.statusCode) else {
            throw APIError.server("HTTP \(http.statusCode)")
        }
        return data
    }

    func loadUIImage(relativePath: String) async throws -> UIImage {
        let key = normalizedBaseURL() + relativePath
        if let cached = ImageMemoryCache.shared.image(for: key) {
            return cached
        }
        let data = try await fetchImageData(relativePath: relativePath)
        guard let image = UIImage(data: data) else {
            throw APIError.server("ถอดรหัสรูปภาพไม่สำเร็จ")
        }
        ImageMemoryCache.shared.set(image, for: key)
        return image
    }

    func startPrompt(conversationId: String?, prompt: String) async throws -> String {
        let body = SendPromptBody(
            conversationId: conversationId,
            prompt: prompt,
            model: selectedModelId.isEmpty ? nil : selectedModelId,
            mode: selectedMode.isEmpty ? nil : selectedMode,
            workdir: workdir.isEmpty ? nil : workdir
        )
        let encoded = try JSONEncoder().encode(body)
        let req = try makeRequest(path: "/api/prompt", method: "POST", body: encoded)
        let (data, resp) = try await perform(req)
        guard let http = resp as? HTTPURLResponse else { throw APIError.server("คำตอบไม่ถูกต้อง") }
        if http.statusCode == 401 {
            isAuthenticated = false
            throw APIError.unauthorized
        }
        guard (200..<300).contains(http.statusCode) else {
            let msg = (try? JSONDecoder().decode(ErrorResponse.self, from: data))?.error ?? "HTTP \(http.statusCode)"
            throw APIError.server(msg)
        }
        return try JSONDecoder().decode(StartRunResponse.self, from: data).runId
    }

    func stopRun(runId: String) async {
        if let req = try? makeRequest(path: "/api/runs/\(runId)/stop", method: "POST") {
            _ = try? await session.data(for: req)
        }
    }

    func streamBytes(path: String) async throws -> URLSession.AsyncBytes {
        var req = try makeRequest(path: path)
        req.timeoutInterval = 3600
        req.setValue("text/event-stream", forHTTPHeaderField: "Accept")
        let (bytes, resp) = try await session.bytes(for: req)
        if let http = resp as? HTTPURLResponse, http.statusCode == 401 {
            isAuthenticated = false
            throw APIError.unauthorized
        }
        return bytes
    }

    func checkForAppUpdate() async {
        guard let url = URL(string: "https://api.github.com/repos/\(Self.repoSlug)/releases/latest") else { return }
        var req = URLRequest(url: url)
        req.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        do {
            let (data, resp) = try await URLSession.shared.data(for: req)
            guard let http = resp as? HTTPURLResponse, http.statusCode == 200 else { return }
            let rel = try JSONDecoder().decode(GitHubRelease.self, from: data)
            latestRelease = rel
            let remoteVer = rel.tagName.trimmingCharacters(in: CharacterSet(charactersIn: "vV"))
            updateAvailable = isNewerVersion(remote: remoteVer, current: currentAppVersion)
        } catch {
            // Silently ignore offline/private repo update checks
        }
    }

    private func isNewerVersion(remote: String, current: String) -> Bool {
        let r = remote.split(separator: ".").compactMap { Int($0) }
        let c = current.split(separator: ".").compactMap { Int($0) }
        for i in 0..<max(r.count, c.count) {
            let rv = i < r.count ? r[i] : 0
            let cv = i < c.count ? c[i] : 0
            if rv != cv { return rv > cv }
        }
        return false
    }

    private func perform(_ req: URLRequest) async throws -> (Data, URLResponse) {
        do {
            return try await session.data(for: req)
        } catch {
            throw APIError.network(error)
        }
    }
}
