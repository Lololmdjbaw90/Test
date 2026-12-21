import SwiftUI

struct ContentRatingPicker: View {
    @Binding var selection: Bool?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Content rating").font(.jakarta(15, .heavy))
            HStack(spacing: 10) {
                choice(false, title: "General", icon: "eye")
                choice(true, title: "NSFW", icon: "eye.slash")
            }
            Text("Mark sensitive work NSFW before posting. It will appear blurred in NSFW. Community rules still apply.")
                .font(.jakarta(12, .medium)).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private func choice(_ value: Bool, title: String, icon: String) -> some View {
        let picked = selection == value
        return Button { selection = value } label: {
            Label(title, systemImage: picked ? "checkmark.circle.fill" : icon)
                .font(.jakarta(14, .bold))
                .frame(maxWidth: .infinity, minHeight: 44)
                .background(picked ? Theme.main.opacity(0.18) : Color.secondary.opacity(0.10), in: Capsule())
                .overlay(Capsule().stroke(picked ? Theme.main : Color.clear, lineWidth: 2))
                .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier(value ? "content-rating-nsfw" : "content-rating-general")
        .accessibilityAddTraits(picked ? .isSelected : [])
    }
}

enum RatedContent: String, CaseIterable {
    case commissions = "Commission", posts = "CommunityPost", artwork = "Artwork", reels = "Reel"

    var title: String {
        switch self {
        case .commissions: return "Commissions"
        case .posts: return "Posts"
        case .artwork: return "Artwork"
        case .reels: return "Reels"
        }
    }

    var action: String {
        switch self {
        case .commissions: return "View listing"
        case .posts: return "Read post"
        case .artwork: return "View artwork"
        case .reels: return "Play reel"
        }
    }

    // Older versions only know the top-level media and caption fields.
    // Keep those safe to render while preserving IDs for reports and orders.
    private static let protectedKeys = [
        "image_url", "cover_url", "media_url", "media_urls", "samples", "music_url",
        "caption", "title", "description", "tags", "tiers", "music_title", "music_artist"
    ]

    static func forStorage(_ data: Doc) -> Doc {
        guard data.bool("nsfw") else { return data }
        var result = data
        var body: Doc = [:]
        for key in protectedKeys {
            guard let value = data[key] else { continue }
            body[key] = value
            switch key {
            case "media_urls", "samples", "tags", "tiers": result[key] = [String]()
            case "title", "caption": result[key] = "Sensitive content"
            default: result[key] = ""
            }
        }
        result["covered_content"] = body
        return result
    }

    static func forViewer(_ data: Doc) -> Doc {
        guard data.bool("nsfw"), let body = data["covered_content"] as? Doc else { return data }
        var result = data
        for key in protectedKeys where body[key] != nil { result[key] = body[key] }
        return result
    }

    // Shared links and notifications enter the same covered view as browsing.
    func route(_ doc: Doc) -> Route {
        if doc.bool("nsfw") { return .nsfw(self, doc.str("id")) }
        switch self {
        case .posts: return .post(Post(doc))
        case .artwork: return .artwork(Artwork(doc))
        case .reels: return .reel(Reel(doc))
        case .commissions: return .commissions
        }
    }
}

struct NSFWShortcut: View {
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                Label("NSFW", systemImage: "eye.slash.fill").font(.jakarta(14, .heavy))
                Text("Sensitive content").font(.jakarta(13, .medium))
                Spacer()
                Image(systemName: "chevron.right").font(.caption.bold())
            }
            .foregroundStyle(Palette.text2)
            .frame(minHeight: 44)
            .padding(.horizontal, 16)
            .background(Palette.surface2, in: Capsule())
        }
        .buttonStyle(.plain)
    }
}

struct NSFWSection: View {
    @Binding var path: [Route]
    @Environment(AppModel.self) private var model
    @State private var category: RatedContent
    @State private var target: String?
    @State private var rows: [Doc] = []
    @State private var loading = true
    @State private var failed = false
    @State private var selected: Commission?
    @State private var editing: Commission?

    init(path: Binding<[Route]>, category: RatedContent, target: String?) {
        _path = path
        _category = State(initialValue: category)
        _target = State(initialValue: target)
    }

    @State private var loadedCategory: RatedContent?

    private var visible: [Doc] {
        guard loadedCategory == category else { return [] }
        let blocked = Set((model.me?.blocked ?? []) + (model.me?.ignored ?? []))
        return rows.filter {
            let author = $0.str(category == .commissions ? "artist_email" : "user_email")
            return !blocked.contains(author.lowercased()) && !Removed.shared.ids.contains($0.str("id"))
        }
    }

    var body: some View {
        let items = visible
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 16) {
                Label("Sensitive work is blurred until you choose to view it.", systemImage: "eye.slash.fill")
                    .font(.jakarta(14, .semibold)).foregroundStyle(Palette.text2)
                if target == nil {
                    Picker("Category", selection: $category) {
                        ForEach(RatedContent.allCases, id: \.self) { kind in Text(kind.title).tag(kind) }
                    }.pickerStyle(.segmented)
                }
                if loading {
                    ProgressView().frame(maxWidth: .infinity)
                } else if failed {
                    Button("Couldn’t load. Try again") { Task { await load() } }
                } else if items.isEmpty {
                    Text(target == nil ? "Nothing here yet." : "This item is unavailable.")
                        .font(.jakarta(15, .medium)).foregroundStyle(Palette.muted)
                } else {
                    ForEach(items.indices, id: \.self) { index in
                        let doc = items[index]
                        let name = doc.str(category == .commissions ? "artist_display_name" : "user_display_name")
                        HStack {
                            Text(name.isEmpty ? "Creator" : name).font(.jakarta(14, .bold)).lineLimit(1)
                            Spacer()
                            Text(Dates.ago(doc.str("created_date"))).font(.jakarta(12, .medium))
                        }.foregroundStyle(Palette.text2)
                        Button { open(doc) } label: {
                            NSFWCover(url: preview(doc), title: category.action)
                                .frame(height: 220)
                                .clipShape(RoundedRectangle(cornerRadius: 22, style: .continuous))
                        }
                        .buttonStyle(.plain)
                        .id(doc.str("id"))
                    }
                }
            }
            .padding(16).frame(maxWidth: 640)
        }
        .sugarBackground()
        .navigationTitle("NSFW")
        .navigationBarTitleDisplayMode(.inline)
        .task(id: category) { await load() }
        .refreshable { await load() }
        .sheet(item: $selected) { item in
            CommissionDetail(commission: item, open: { route in
                selected = nil
                path.append(route)
            }, edit: { item in
                selected = nil
                Task { @MainActor in
                    try? await Task.sleep(for: .milliseconds(300))
                    editing = item
                }
            }, changed: { Task { await load() } })
        }
        .fullScreenCover(item: $editing) { item in
            NewCommissionView(existing: item) { await load() }
        }
    }

    private func preview(_ doc: Doc) -> String {
        switch category {
        case .commissions: return doc.strs("samples").first ?? ""
        case .reels:
            let reel = Reel(doc)
            return reel.coverURL.isEmpty && !reel.isVideo ? (reel.pictures.first ?? "") : reel.coverURL
        default: return doc.str("image_url")
        }
    }

    private func open(_ doc: Doc) {
        switch category {
        case .commissions: selected = Commission(doc)
        case .posts: path.append(.post(Post(doc)))
        case .artwork: path.append(.artwork(Artwork(doc)))
        case .reels: path.append(.reel(Reel(doc)))
        }
    }

    private func load() async {
        let kind = category
        loading = true
        failed = false
        do {
            let docs: [Doc]
            if let target {
                let doc = try await FS.get(kind.rawValue, target)
                docs = doc.map { [$0] } ?? []
            } else {
                docs = try await FS.query(kind.rawValue, [.equals("nsfw", true)], orderBy: "created_date", limit: 150, includeNSFW: true)
            }
            guard !Task.isCancelled, category == kind else { return }
            loadedCategory = kind
            rows = docs.filter { $0.bool("nsfw") }.map(RatedContent.forViewer)
        } catch {
            guard !Task.isCancelled, category == kind else { return }
            failed = true
        }
        loading = false
    }
}

// Never instantiate a video player or expose a caption in the covered state.
struct NSFWCover: View {
    let url: String
    let title: String

    var body: some View {
        ZStack {
            Theme.pastel
            if !url.isEmpty {
                RemoteImage(url: url).blur(radius: 28, opaque: true).allowsHitTesting(false)
            }
            Color.black.opacity(0.52)
            VStack(spacing: 8) {
                Label("NSFW", systemImage: "eye.slash.fill").font(.jakarta(17, .heavy))
                Text(title).font(.jakarta(14, .semibold))
            }.foregroundStyle(.white)
        }
        .clipped()
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("NSFW. " + title)
    }
}
