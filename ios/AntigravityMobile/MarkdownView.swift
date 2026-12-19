import SwiftUI
import UIKit

enum MDBlock: Identifiable {
    case text(id: Int, content: String)
    case heading(id: Int, level: Int, content: String)
    case code(id: Int, lang: String, code: String)
    case quote(id: Int, content: String)
    case bullet(id: Int, items: [String])
    case divider(id: Int)

    var id: Int {
        switch self {
        case .text(let id, _),
             .heading(let id, _, _),
             .code(let id, _, _),
             .quote(let id, _),
             .bullet(let id, _),
             .divider(let id):
            return id
        }
    }
}

struct MarkdownView: View {
    let source: String

    private var blocks: [MDBlock] {
        Self.parse(source)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            ForEach(blocks) { block in
                switch block {
                case .heading(_, let level, let content):
                    inlineText(content)
                        .font(headingFont(level))
                        .fontWeight(.bold)
                        .padding(.top, 4)
                case .text(_, let content):
                    inlineText(content)
                        .font(.system(size: 15))
                        .fixedSize(horizontal: false, vertical: true)
                case .code(_, let lang, let code):
                    CodeBlockView(lang: lang, code: code)
                case .quote(_, let content):
                    inlineText(content)
                        .font(.system(size: 14))
                        .foregroundColor(.secondary)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 8)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Color(.tertiarySystemBackground))
                        .cornerRadius(8)
                        .overlay(RoundedRectangle(cornerRadius: 8).stroke(Color.secondary.opacity(0.25), lineWidth: 1))
                case .bullet(_, let items):
                    VStack(alignment: .leading, spacing: 4) {
                        ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                            HStack(alignment: .top, spacing: 6) {
                                Text("•").fontWeight(.bold)
                                inlineText(item)
                                    .font(.system(size: 15))
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                        }
                    }
                case .divider:
                    Divider().padding(.vertical, 2)
                }
            }
        }
        .textSelection(.enabled)
    }

    private func headingFont(_ level: Int) -> Font {
        switch level {
        case 1: return .system(size: 19)
        case 2: return .system(size: 17)
        default: return .system(size: 15.5)
        }
    }

    private func inlineText(_ text: String) -> Text {
        // Clean raw markdown image syntax (images are shown in native gallery below)
        let cleaned = text.replacingOccurrences(
            of: #"!\[([^\]]*)\]\([^)\n]+\)"#,
            with: "[รูปภาพ]",
            options: .regularExpression
        )
        if let attr = try? AttributedString(
            markdown: cleaned,
            options: AttributedString.MarkdownParsingOptions(
                interpretedSyntax: .inlineOnlyPreservingWhitespace,
                failurePolicy: .returnPartiallyParsedIfPossible
            )
        ) {
            return Text(attr)
        }
        return Text(cleaned)
    }

    static func parse(_ raw: String) -> [MDBlock] {
        let lines = raw.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n")
        var result: [MDBlock] = []
        var i = 0
        var nextId = 0

        while i < lines.count {
            let line = lines[i]
            let trimmed = line.trimmingCharacters(in: .whitespaces)

            if trimmed.hasPrefix("```") {
                let fenceLen = trimmed.prefix(while: { $0 == "`" }).count
                let fence = String(repeating: "`", count: max(3, fenceLen))
                let lang = trimmed.dropFirst(fenceLen).trimmingCharacters(in: .whitespaces)
                i += 1
                var codeLines: [String] = []
                while i < lines.count && !lines[i].trimmingCharacters(in: .whitespaces).hasPrefix(fence) {
                    codeLines.append(lines[i])
                    i += 1
                }
                if i < lines.count { i += 1 }
                if lang.lowercased() == "carousel" {
                    let slides = codeLines.joined(separator: "\n").components(separatedBy: "<!-- slide -->")
                    for s in slides where !s.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                        result.append(contentsOf: parse(s))
                    }
                } else {
                    result.append(.code(id: nextId, lang: lang.isEmpty ? "code" : lang, code: codeLines.joined(separator: "\n")))
                    nextId += 1
                }
                continue
            }

            if trimmed.isEmpty {
                i += 1
                continue
            }

            if trimmed == "---" || trimmed == "***" || trimmed == "___" {
                result.append(.divider(id: nextId))
                nextId += 1
                i += 1
                continue
            }

            if let hMatch = trimmed.range(of: #"^#{1,4}\s+"#, options: .regularExpression) {
                let hashes = trimmed[hMatch].filter { $0 == "#" }.count
                let rest = String(trimmed[hMatch.upperBound...])
                result.append(.heading(id: nextId, level: hashes, content: rest))
                nextId += 1
                i += 1
                continue
            }

            if trimmed.hasPrefix("> ") || trimmed == ">" {
                var qLines: [String] = []
                while i < lines.count {
                    let t = lines[i].trimmingCharacters(in: .whitespaces)
                    if t.hasPrefix("> ") {
                        qLines.append(String(t.dropFirst(2)))
                    } else if t == ">" {
                        qLines.append("")
                    } else {
                        break
                    }
                    i += 1
                }
                result.append(.quote(id: nextId, content: qLines.joined(separator: "\n")))
                nextId += 1
                continue
            }

            if trimmed.hasPrefix("- ") || trimmed.hasPrefix("* ") {
                var items: [String] = []
                while i < lines.count {
                    let t = lines[i].trimmingCharacters(in: .whitespaces)
                    if t.hasPrefix("- ") || t.hasPrefix("* ") {
                        items.append(String(t.dropFirst(2)))
                        i += 1
                    } else {
                        break
                    }
                }
                result.append(.bullet(id: nextId, items: items))
                nextId += 1
                continue
            }

            var pLines: [String] = [line]
            i += 1
            while i < lines.count {
                let t = lines[i].trimmingCharacters(in: .whitespaces)
                if t.isEmpty || t.hasPrefix("```") || t.hasPrefix("> ") || t.hasPrefix("- ") || t.hasPrefix("* ")
                    || t.range(of: #"^#{1,4}\s+"#, options: .regularExpression) != nil {
                    break
                }
                pLines.append(lines[i])
                i += 1
            }
            result.append(.text(id: nextId, content: pLines.joined(separator: "\n")))
            nextId += 1
        }
        return result
    }
}

private struct CodeBlockView: View {
    let lang: String
    let code: String
    @State private var copied = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text(lang)
                    .font(.system(size: 11.5, design: .monospaced))
                    .foregroundColor(.secondary)
                Spacer()
                Button {
                    UIPasteboard.general.string = code
                    copied = true
                    DispatchQueue.main.asyncAfter(deadline: .now() + 1.4) {
                        copied = false
                    }
                } label: {
                    Text(copied ? "คัดลอกแล้ว" : "คัดลอก")
                        .font(.system(size: 11.5, weight: .semibold))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(Color(.secondarySystemBackground))
                        .cornerRadius(6)
                }
                .buttonStyle(.plain)
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
            .background(Color(.tertiarySystemBackground))

            ScrollView(.horizontal, showsIndicators: true) {
                Text(code)
                    .font(.system(size: 12.5, design: .monospaced))
                    .textSelection(.enabled)
                    .padding(10)
            }
        }
        .background(Color(.systemGroupedBackground))
        .cornerRadius(10)
        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Color.secondary.opacity(0.22), lineWidth: 1))
    }
}
