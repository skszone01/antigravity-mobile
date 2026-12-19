import Foundation

struct HealthResponse: Codable {
    let ok: Bool
    let authenticated: Bool
    let agyAvailable: Bool
    let defaultWorkdir: String?
    let defaultPageSize: Int
    let version: String

    enum CodingKeys: String, CodingKey {
        case ok, authenticated, version
        case agyAvailable = "agy_available"
        case defaultWorkdir = "default_workdir"
        case defaultPageSize = "default_page_size"
    }
}

struct LoginResponse: Codable {
    let ok: Bool
    let token: String?
    let error: String?
}

struct ErrorResponse: Codable {
    let error: String
}

struct ConversationSummary: Codable, Identifiable, Hashable {
    let id: String
    let title: String
    let preview: String
    let updatedMs: UInt64
    let updatedIso: String
    let transcriptSize: UInt64
    let imageCount: Int
    let artifactCount: Int
    let hasTranscript: Bool

    enum CodingKeys: String, CodingKey {
        case id, title, preview
        case updatedMs = "updated_ms"
        case updatedIso = "updated_iso"
        case transcriptSize = "transcript_size"
        case imageCount = "image_count"
        case artifactCount = "artifact_count"
        case hasTranscript = "has_transcript"
    }
}

struct ConversationListResponse: Codable {
    let conversations: [ConversationSummary]
    let total: Int
    let offset: Int
    let limit: Int
    let hasMore: Bool

    enum CodingKeys: String, CodingKey {
        case conversations, total, offset, limit
        case hasMore = "has_more"
    }
}

struct ToolCallSummary: Codable, Hashable {
    let name: String
    let summary: String
}

struct ImageMeta: Codable, Identifiable, Hashable {
    let ref: String
    let name: String
    let alt: String
    let mime: String
    let exists: Bool
    let origBytes: UInt64
    let width: Int?
    let height: Int?
    let thumbUrl: String
    let viewUrl: String
    let origUrl: String

    var id: String { ref }

    enum CodingKeys: String, CodingKey {
        case ref, name, alt, mime, exists, width, height
        case origBytes = "orig_bytes"
        case thumbUrl = "thumb_url"
        case viewUrl = "view_url"
        case origUrl = "orig_url"
    }
}

struct ChatMessage: Codable, Identifiable, Hashable {
    let seq: Int64
    let stepIndex: Int64
    let role: String
    let createdAt: String
    let model: String?
    let status: String?
    let text: String
    let thinking: String?
    let toolCalls: [ToolCallSummary]
    let images: [ImageMeta]
    let missingImages: [String]

    var id: Int64 { seq }

    enum CodingKeys: String, CodingKey {
        case seq, role, model, status, text, thinking, images
        case stepIndex = "step_index"
        case createdAt = "created_at"
        case toolCalls = "tool_calls"
        case missingImages = "missing_images"
    }
}

struct MessagesPage: Codable {
    let conversationId: String
    let title: String
    let messages: [ChatMessage]
    let totalCount: Int
    let remainingCount: Int
    let oldestStepIndex: Int64?
    let latestStepIndex: Int64?
    let hasMore: Bool
    let version: String
    let artifactCount: Int

    enum CodingKeys: String, CodingKey {
        case title, messages, version
        case conversationId = "conversation_id"
        case totalCount = "total_count"
        case remainingCount = "remaining_count"
        case oldestStepIndex = "oldest_step_index"
        case latestStepIndex = "latest_step_index"
        case hasMore = "has_more"
        case artifactCount = "artifact_count"
    }
}

struct ArtifactEntry: Codable, Identifiable, Hashable {
    let relPath: String
    let name: String
    let sizeBytes: UInt64
    let modifiedMs: UInt64
    let isImage: Bool
    let isMarkdown: Bool
    let viewUrl: String
    let thumbUrl: String?
    let origUrl: String?

    var id: String { relPath }

    enum CodingKeys: String, CodingKey {
        case name
        case relPath = "rel_path"
        case sizeBytes = "size_bytes"
        case modifiedMs = "modified_ms"
        case isImage = "is_image"
        case isMarkdown = "is_markdown"
        case viewUrl = "view_url"
        case thumbUrl = "thumb_url"
        case origUrl = "orig_url"
    }
}

struct ArtifactsResponse: Codable {
    let artifacts: [ArtifactEntry]
}

struct ModelInfo: Codable, Identifiable, Hashable {
    let id: String
    let label: String
}

struct ModelsResponse: Codable {
    let models: [ModelInfo]
    let agyAvailable: Bool

    enum CodingKeys: String, CodingKey {
        case models
        case agyAvailable = "agy_available"
    }
}

struct SendPromptBody: Codable {
    let conversationId: String?
    let prompt: String
    let model: String?
    let mode: String?
    let workdir: String?

    enum CodingKeys: String, CodingKey {
        case prompt, model, mode, workdir
        case conversationId = "conversation_id"
    }
}

struct StartRunResponse: Codable {
    let runId: String

    enum CodingKeys: String, CodingKey {
        case runId = "run_id"
    }
}

struct GitHubRelease: Codable {
    let tagName: String
    let name: String?
    let htmlUrl: String
    let body: String?

    enum CodingKeys: String, CodingKey {
        case name, body
        case tagName = "tag_name"
        case htmlUrl = "html_url"
    }
}

enum Formatters {
    static func bytes(_ count: UInt64) -> String {
        if count == 0 { return "" }
        let d = Double(count)
        if d < 1024 { return "\(count) B" }
        if d < 1024 * 1024 { return String(format: "%.0f KB", d / 1024.0) }
        return String(format: "%.2f MB", d / (1024.0 * 1024.0))
    }

    static func relativeTime(ms: UInt64) -> String {
        if ms == 0 { return "" }
        let nowMs = Date().timeIntervalSince1970 * 1000.0
        let diffSec = max(0, (nowMs - Double(ms)) / 1000.0)
        if diffSec < 60 { return "เมื่อกี้" }
        if diffSec < 3600 { return "\(Int(diffSec / 60)) นาทีที่แล้ว" }
        if diffSec < 86400 { return "\(Int(diffSec / 3600)) ชม.ที่แล้ว" }
        if diffSec < 7 * 86400 { return "\(Int(diffSec / 86400)) วันที่แล้ว" }
        let d = Date(timeIntervalSince1970: Double(ms) / 1000.0)
        let cal = Calendar.current
        return "\(cal.component(.day, from: d))/\(cal.component(.month, from: d))"
    }

    static func clock(iso: String) -> String {
        guard !iso.isEmpty else { return "" }
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        var date = f.date(from: iso)
        if date == nil {
            f.formatOptions = [.withInternetDateTime]
            date = f.date(from: iso)
        }
        guard let d = date else { return "" }
        let out = DateFormatter()
        out.dateFormat = "HH:mm"
        return out.string(from: d)
    }
}
