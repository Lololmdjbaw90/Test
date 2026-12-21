import SwiftUI
import UIKit
import PhotosUI

private enum ArtworkEvents {
    static let changed = Notification.Name("sugerly.artwork.changed")
    static func publish(_ artwork: Artwork) {
        NotificationCenter.default.post(name: changed, object: artwork)
    }
}

struct GalleryView: View {
    enum Sort: String, CaseIterable { case newest = "Newest", liked = "Most loved", featured = "Featured", saved = "Saved" }

    @Binding var path: [Route]
    var isRoot = false
    @Environment(AppModel.self) private var model
    @Environment(\.horizontalSizeClass) private var sizeClass
    @State private var artworks: [Artwork] = []
    @State private var sort: Sort = .newest
    @State private var medium = "all"
    @State private var query = ""
    @State private var loading = true
    @State private var hasMore = true
    @State private var loadingMore = false
    @State private var adding = false
    @State private var appeared = false
    @State private var pendingLikes = Set<String>()
    @State private var loadError: String?
    @State private var featuredIndex = 0

    init(path: Binding<[Route]>, isRoot: Bool = false, initialArtworks: [Artwork] = []) {
        _path = path
        self.isRoot = isRoot
        _artworks = State(initialValue: initialArtworks)
        _loading = State(initialValue: initialArtworks.isEmpty)
        _hasMore = State(initialValue: initialArtworks.isEmpty)
    }

    private var mediums: [String] {
        let found = Set(artworks.map { $0.medium.lowercased() }.filter { !$0.isEmpty })
        return ["all"] + found.sorted()
    }

    private var shown: [Artwork] {
        let blocked = Set(model.me?.blocked ?? [])
        var list = artworks.filter { !blocked.contains($0.authorEmail) }
        if medium != "all" { list = list.filter { $0.medium.lowercased() == medium } }
        if !query.isEmpty {
            list = list.filter { $0.title.localizedCaseInsensitiveContains(query) || $0.authorName.localizedCaseInsensitiveContains(query) }
        }
        switch sort {
        case .newest: return list
        case .liked: return list.sorted { $0.likeTotal > $1.likeTotal }
        case .featured: return list.filter(\.featured)
        case .saved:
            let saved = Set(model.me?.savedArtworks ?? [])
            return list.filter { saved.contains($0.id) }
        }
    }

    var body: some View {
        let content = ScrollView {
            LazyVStack(alignment: .leading, spacing: 18) {
                PageTitle(title: "Fan Art", subtitle: "Drawings from the community", icon: "paintpalette.fill", candy: .grape,
                          search: $query, prompt: "Search fan art or artists")
                if query.isEmpty && medium == "all" && sort == .newest && !featuredList.isEmpty {
                    featuredCarousel.stagger(appeared, 0)
                }
                browseTiles.stagger(appeared, 3)
                if query.isEmpty && topArtists.count > 1 { artistsRow.stagger(appeared, 4) }
                if !shown.isEmpty {
                    HStack(alignment: .firstTextBaseline) {
                        Text(wallTitle).font(.display(22)).foregroundStyle(Palette.text)
                            .contentTransition(.opacity)
                        Spacer()
                        Text("\(shown.count) pieces").font(.jakarta(12, .medium)).foregroundStyle(Palette.muted)
                            .contentTransition(.numericText())
                    }
                    .padding(.top, 4)
                    .stagger(appeared, 5)
                }
                if let loadError {
                    VStack(spacing: 8) {
                        Text(loadError).font(.jakarta(13)).foregroundStyle(Palette.danger)
                        Button("Try again") { Task { await load() } }.buttonStyle(OutlineButtonStyle())
                    }
                }
                if loading && artworks.isEmpty {
                    HStack(alignment: .top, spacing: 12) {
                        VStack(spacing: 12) { SkeletonBlock(height: 240, radius: 18); SkeletonBlock(height: 180, radius: 18) }
                        VStack(spacing: 12) { SkeletonBlock(height: 180, radius: 18); SkeletonBlock(height: 240, radius: 18) }
                        if sizeClass == .regular {
                            VStack(spacing: 12) { SkeletonBlock(height: 210, radius: 18); SkeletonBlock(height: 200, radius: 18) }
                        }
                    }
                } else if shown.isEmpty {
                    if sort == .saved {
                        EmptyCard(icon: "bookmark.fill", title: "Nothing saved yet", text: "Tap the bookmark on a drawing you love and it'll wait for you here.")
                    } else {
                        EmptyCard(icon: "paintpalette.fill", title: "The fan art wall is empty", text: "No fan art here yet. Hang the first piece up!", actionTitle: "Share fan art") { adding = true }
                    }
                }
                // Staggered columns, like a pinboard: two on iPhone, three on iPad.
                let columns = sizeClass == .regular ? 3 : 2
                HStack(alignment: .top, spacing: 12) {
                    ForEach(0..<columns, id: \.self) { c in
                        column(stride(from: c, to: shown.count, by: columns).map { shown[$0] }, offset: c)
                    }
                }
                // A new filter swaps the wall with a soft crossfade.
                .id(sort.rawValue + medium)
                .transition(.asymmetric(insertion: .opacity.combined(with: .offset(y: 12)), removal: .opacity.animation(Motion.exit)))
            }
            .padding(.horizontal, 16)
            .padding(.top, 8)
            .padding(.bottom, 30)
            .frame(maxWidth: 860)
            .frame(maxWidth: .infinity)
        }
        .scrollDismissesKeyboard(.interactively)
        .appearFade()
        .sugarBackground()
        .refreshable { await load() }
        .task { if artworks.isEmpty { await load() } }
        // Saved: bring in saved pieces that aren't among the loaded ones yet.
        .task(id: sort == .saved ? (model.me?.savedArtworks ?? []) : []) {
            guard sort == .saved, let ids = model.me?.savedArtworks else { return }
            let have = Set(artworks.map(\.id))
            let missing = ids.filter { !have.contains($0) }
            guard !missing.isEmpty, let docs = try? await FS.getMany("Artwork", Array(missing.suffix(100))) else { return }
            let fresh = docs.values.map { Artwork($0) }.filter { a in !artworks.contains { $0.id == a.id } }
            withMotion(Motion.standard) { artworks.append(contentsOf: fresh) }
        }
        .dropRemoved($artworks)
        .onReceive(NotificationCenter.default.publisher(for: ArtworkEvents.changed)) { note in
            guard let artwork = note.object as? Artwork, !artwork.isNSFW else { return }
            if let index = artworks.firstIndex(where: { $0.id == artwork.id }) { artworks[index] = artwork }
            else { artworks.insert(artwork, at: 0) }
        }
        .onAppear { appeared = true }
        .fullScreenCover(isPresented: $adding, onDismiss: { Task { await load() } }) { NewArtworkView() }

        if isRoot {
            content
                .quietTitle("Fan Art")
                .rootBar()
        } else {
            content.quietTitle("Fan Art")
        }
    }

    // The most-loved pieces (this week first), as a sliding showcase.
    private var featuredList: [Artwork] {
        let weekAgo = Dates.iso(Date().addingTimeInterval(-7 * 86_400))
        let recent = artworks.filter { $0.created > weekAgo }
        let pool = recent.count >= 3 ? recent : artworks
        return Array(pool.sorted { ($0.featured ? 1 : 0, $0.likeTotal) > ($1.featured ? 1 : 0, $1.likeTotal) }.prefix(5))
    }

    private var featuredCarousel: some View {
        let list = featuredList
        return VStack(spacing: 10) {
            TabView(selection: $featuredIndex) {
                ForEach(Array(list.enumerated()), id: \.element.id) { i, art in
                    Button { path.append(.artwork(art)) } label: {
                        GeometryReader { geo in
                            RemoteImage(url: art.imageURL)
                                .frame(width: geo.size.width, height: geo.size.height)
                                // A slow zoom while each piece is on show.
                                .scaleEffect(featuredIndex == i && !Motion.reduced ? 1.08 : 1)
                                .animation(Motion.reduced ? nil : .easeOut(duration: 5), value: featuredIndex)
                                .clipped()
                        }
                        .overlay {
                            LinearGradient(colors: [.clear, .clear, .black.opacity(0.62)], startPoint: .top, endPoint: .bottom)
                        }
                        .overlay(alignment: .topLeading) {
                            Text(i == 0 ? "Featured" : "Most loved")
                                .font(.jakarta(12, .semibold)).foregroundStyle(.white)
                                .lineLimit(1).minimumScaleFactor(0.85).padding(.horizontal, 10).frame(height: 26)
                                .background(.ultraThinMaterial.opacity(0.9), in: Capsule())
                                .environment(\.colorScheme, .dark)
                                .padding(14)
                        }
                        .overlay(alignment: .bottomLeading) {
                            VStack(alignment: .leading, spacing: 8) {
                                Text(art.title).font(.display(24)).foregroundStyle(.white).lineLimit(2)
                                HStack(spacing: 8) {
                                    Avatar(url: model.person(art.authorEmail)?.picture ?? art.authorPicture, name: art.authorName, size: 26)
                                    Text(model.name(art.authorEmail, art.authorName)).font(.jakarta(13, .semibold)).foregroundStyle(.white.opacity(0.95)).lineLimit(1)
                                    Spacer(minLength: 0)
                                    Label("\(art.likeTotal)", systemImage: "heart.fill").font(.jakarta(13, .semibold)).foregroundStyle(.white)
                                }
                            }
                            .padding(16)
                        }
                        .clipShape(RoundedRectangle(cornerRadius: 22, style: .continuous))
                        .zoomSource("art-" + art.id)
                        .padding(.horizontal, 2)
                    }
                    .buttonStyle(BouncyStyle(scale: 0.98))
                    .accessibilityLabel("Open \(art.title)")
                    .tag(i)
                }
            }
            .tabViewStyle(.page(indexDisplayMode: .never))
            .frame(height: 360)
            // Page dots: the current one stretches.
            HStack(spacing: 6) {
                ForEach(list.indices, id: \.self) { i in
                    Capsule().fill(i == featuredIndex ? Theme.main : Palette.borderStrong)
                        .frame(width: i == featuredIndex ? 18 : 6, height: 6)
                }
            }
            .animation(.spring(response: 0.35, dampingFraction: 0.75), value: featuredIndex)
        }
        // Moves on by itself every few seconds.
        .task(id: list.map(\.id)) {
            while !Task.isCancelled, list.count > 1 {
                try? await Task.sleep(for: .seconds(5))
                guard !Task.isCancelled else { return }
                withAnimation(.smooth(duration: 0.6)) { featuredIndex = (featuredIndex + 1) % list.count }
            }
        }
    }

    private var wallTitle: String {
        if !query.isEmpty { return "Results" }
        if medium != "all" { return medium.capitalized }
        switch sort {
        case .newest: return "Fresh on the wall"
        case .liked: return "Most loved"
        case .featured: return "Staff picks"
        case .saved: return "Your saved pieces"
        }
    }

    // Simple chips to browse the wall (and one per medium).
    private var browseTiles: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(Sort.allCases, id: \.self) { s in
                    let icon: String = {
                        switch s {
                        case .newest: return "clock"
                        case .liked: return "heart"
                        case .featured: return "star"
                        case .saved: return "bookmark"
                        }
                    }()
                    Chip(title: s.rawValue, icon: icon, active: sort == s && medium == "all") {
                        withMotion(Motion.standard) { sort = s; medium = "all" }
                    }
                }
                if mediums.count > 1 {
                    Rectangle().fill(Palette.border).frame(width: 1, height: 22).padding(.horizontal, 2)
                }
                ForEach(mediums.dropFirst(), id: \.self) { m in
                    Chip(title: m.replacingOccurrences(of: "_", with: " ").capitalized, active: medium == m) {
                        withMotion(Motion.standard) { medium = medium == m ? "all" : m }
                    }
                }
            }
            .padding(.vertical, 2).padding(.horizontal, 2)
        }
        .scrollClipDisabled()
    }

    // Fans with the most pieces, as round portraits.
    private var topArtists: [(email: String, count: Int)] {
        var count: [String: Int] = [:]
        for a in artworks { count[a.authorEmail, default: 0] += 1 }
        return count.sorted { $0.value > $1.value }.prefix(12).map { ($0.key, $0.value) }
    }

    private var artistsRow: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Artists on the wall").font(.jakarta(16, .bold)).foregroundStyle(Palette.text)
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 14) {
                    ForEach(topArtists, id: \.email) { entry in
                        let art = artworks.first { $0.authorEmail == entry.email }
                        Button { path.append(.person(entry.email)) } label: {
                            VStack(spacing: 6) {
                                Avatar(url: model.person(entry.email)?.picture ?? art?.authorPicture ?? "", name: model.name(entry.email, art?.authorName ?? ""), size: 58)
                                Text(model.name(entry.email, art?.authorName ?? "")).font(.jakarta(12, .medium)).foregroundStyle(Palette.text).lineLimit(1)
                                Text("\(entry.count) piece\(entry.count == 1 ? "" : "s")").font(.jakarta(11)).foregroundStyle(Palette.muted)
                            }
                            .frame(width: 72)
                        }
                        .buttonStyle(BouncyStyle(scale: 0.92))
                    }
                }
                .padding(.horizontal, 2).padding(.vertical, 2)
            }
        }
    }

    private func column(_ list: [Artwork], offset: Int) -> some View {
        LazyVStack(spacing: 16) {
            ForEach(Array(list.enumerated()), id: \.element.id) { i, art in
                GalleryCard(artwork: art, liked: LikeBook.shared.isLiked(art, me: model.me?.email ?? ""), onOpen: { path.append(.artwork(art)) }, onLike: { toggleLike(art) }, onProfile: { path.append(.person(art.authorEmail)) })
                    // Pieces glide up into place as they scroll in from below,
                    // following your finger (none blink or vanish).
                    .scrollTransition(.interactive.threshold(.visible(0.3))) { content, phase in
                        content
                            .opacity(phase == .bottomTrailing ? 0.4 : 1)
                            .scaleEffect(phase == .bottomTrailing && !Motion.reduced ? 0.94 : 1)
                            .offset(y: phase == .bottomTrailing && !Motion.reduced ? 18 : 0)
                    }
                    .onAppear { if i >= list.count - 3 { Task { await loadMore() } } }
            }
        }
    }

    private func toggleLike(_ art: Artwork) {
        guard let me = model.me, !pendingLikes.contains(art.id), let i = artworks.firstIndex(where: { $0.id == art.id }) else { return }
        pendingLikes.insert(art.id)
        let before = artworks[i]
        let liking = !LikeBook.shared.isLiked(before, me: me.email)
        TapSound.play(liking ? .like : .tap)
        artworks[i].setLiked(liking, me: me.email)
        Task {
            defer { pendingLikes.remove(art.id) }
            do {
                try await LikeBook.shared.write(before, liking: liking, me: me.email, owner: art.authorEmail)
                if let updated = artworks.first(where: { $0.id == art.id }) { ArtworkEvents.publish(updated) }
                if liking { Notify.send(to: art.authorEmail, from: me, type: "like", message: "\(me.displayName) loved your fan art", link: "/Gallery?art=\(art.id)") }
            } catch {
                if let j = artworks.firstIndex(where: { $0.id == art.id }) { artworks[j].restoreLikes(from: before) }
                model.showToast("Could not save your like. Try again.", icon: "exclamationmark.circle")
            }
        }
    }

    // Pages of 60 (newest first); more load as you scroll down the wall.
    private func load() async {
        defer { loading = false }
        guard let docs = try? await FS.query("Artwork", orderBy: "created_date", limit: 60) else { loadError = "Could not load fan art. Pull down to retry."; return }
        loadError = nil
        let page = docs.map(Artwork.init)
        let cutoff = page.map(\.created).min() ?? ""
        let older = artworks.filter { !cutoff.isEmpty && $0.created < cutoff }
        if artworks.isEmpty { hasMore = docs.count >= 60 }
        withAnimation(Motion.pick(.smooth(duration: 0.35))) { artworks = page + older }
        await LikeBook.shared.prime(page)
    }

    private func loadMore() async {
        guard hasMore, !loadingMore, let oldest = artworks.map(\.created).filter({ !$0.isEmpty }).min() else { return }
        loadingMore = true
        defer { loadingMore = false }
        guard let docs = try? await FS.query("Artwork", [.before("created_date", oldest)], orderBy: "created_date", limit: 60) else { return }
        hasMore = docs.count >= 60
        let known = Set(artworks.map(\.id))
        let page = docs.map(Artwork.init).filter { !known.contains($0.id) }
        artworks += page
        await LikeBook.shared.prime(page)
    }
}

// One pinboard card: the whole drawing, a heart you can tap (or double-tap
// the picture), title and artist.
struct GalleryCard: View {
    let artwork: Artwork
    let liked: Bool
    var onOpen: () -> Void
    var onLike: () -> Void
    var onProfile: () -> Void
    @Environment(AppModel.self) private var model
    @State private var saving = false
    @State private var pop: UUID?
    private var saved: Bool { model.me?.savedArtworks.contains(artwork.id) == true }

    // A big heart pops over the picture (and little ones fly) when you love it.
    private func love() {
        if !liked {
            let id = UUID()
            withAnimation(.spring(response: 0.35, dampingFraction: 0.55)) { pop = id }
            Task { @MainActor in
                try? await Task.sleep(for: .milliseconds(800))
                if pop == id { withAnimation(.easeOut(duration: 0.25)) { pop = nil } }
            }
        }
        onLike()
    }

    // A piece on the wall, Pinterest style: just the picture with a small
    // heart, and underneath a short title and the artist. No box around it.
    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            Button(action: onOpen) {
                ArtImage(url: artwork.imageURL, tallest: 0.62, widest: 1.5)
                    .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
                    .zoomSource("art-" + artwork.id)
                    .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).strokeBorder(Palette.border.opacity(0.6), lineWidth: 1))
                    .overlay(alignment: .topLeading) {
                        if artwork.featured {
                            Image(systemName: "star.fill").font(.system(size: 10, weight: .semibold)).foregroundStyle(Palette.warning)
                                .frame(width: 24, height: 24).background(.white.opacity(0.94), in: Circle())
                                .padding(8)
                                .accessibilityLabel("Staff pick")
                        }
                    }
            }
            .buttonStyle(BouncyStyle(scale: 0.97))
            .accessibilityLabel("Open \(artwork.title)")
            .contextMenu {
                Button { onOpen() } label: { Label("Open", systemImage: "arrow.up.left.and.arrow.down.right") }
                Button { save() } label: { Label(saved ? "Unsave" : "Save", systemImage: saved ? "bookmark.slash" : "bookmark") }
                Button { onProfile() } label: { Label("See the artist", systemImage: "person.crop.circle") }
            }
            .overlay {
                if let pop {
                    ZStack {
                        HeartPop(size: 14, spread: 46).id(pop)
                        Image(systemName: "heart.fill").font(.system(size: 50)).foregroundStyle(.white)
                            .budgetShadow(color: .black.opacity(0.25), radius: 10, y: 3)
                    }
                    .transition(.scale(scale: 0.8).combined(with: .opacity))
                    .allowsHitTesting(false)
                }
            }
            .overlay(alignment: .bottomTrailing) {
                Button(action: love) {
                    Image(systemName: liked ? "heart.fill" : "heart").font(.system(size: 13, weight: .semibold))
                        .foregroundStyle(liked ? Theme.main : Color(hex: 0x1B1A1E))
                        .symbolEffect(.bounce, value: liked)
                        .contentTransition(.symbolEffect(.replace))
                        .frame(width: 32, height: 32)
                        .background(.white.opacity(0.94), in: Circle())
                }
                .buttonStyle(BouncyStyle(scale: 0.85))
                .accessibilityLabel(liked ? "Unlike artwork" : "Like artwork")
                .padding(8)
            }
            Text(artwork.title).font(.jakarta(14, .semibold)).foregroundStyle(Palette.text).lineLimit(1)
                .padding(.horizontal, 2)
            HStack(spacing: 6) {
                Button(action: onProfile) {
                    HStack(spacing: 5) {
                        Avatar(url: model.person(artwork.authorEmail)?.picture ?? artwork.authorPicture, name: artwork.authorName, size: 18)
                        Text(model.name(artwork.authorEmail, artwork.authorName)).font(.jakarta(11, .semibold)).foregroundStyle(Palette.muted).lineLimit(1)
                    }
                }
                .buttonStyle(SoftPressStyle())
                Spacer(minLength: 0)
                if artwork.likeTotal > 0 {
                    Label("\(artwork.likeTotal)", systemImage: "heart.fill").font(.jakarta(11, .medium)).foregroundStyle(Palette.muted)
                        .labelStyle(.titleAndIcon)
                        .contentTransition(.numericText())
                }
            }
            .padding(.horizontal, 2)
        }
        .sensoryFeedback(.impact(weight: .light), trigger: liked)
        .sensoryFeedback(.selection, trigger: saved)
    }

    private func save() {
        guard let me = model.me, !saving else { return }
        saving = true
        var next = me.savedArtworks
        if saved { next.removeAll { $0 == artwork.id } } else { next.append(artwork.id) }
        Task {
            defer { saving = false }
            do { try await model.updateMe(["saved_artworks": next]) }
            catch { model.showToast("Couldn't save this artwork. Try again.", icon: "exclamationmark.circle") }
        }
    }
}

struct ArtworkDetailView: View {
    @State var artwork: Artwork
    @Binding var path: [Route]
    @Environment(AppModel.self) private var model
    @State private var zoom = false
    @State private var heart = false
    @State private var reporting: ReportSheet.Target?
    @State private var saving = false
    @State private var liking = false
    @State private var downloading = false

    private var me: String { model.me?.email ?? "" }
    private var mine: Bool { artwork.authorEmail == me }
    private var liked: Bool { LikeBook.shared.isLiked(artwork, me: me) }
    private var saved: Bool { model.me?.savedArtworks.contains(artwork.id) ?? false }

    var body: some View {
        CommentsScreen(collection: "Comment", field: "artwork_id", targetId: artwork.id, ownerEmail: artwork.authorEmail, link: "/Gallery?art=\(artwork.id)") {
            VStack(alignment: .leading, spacing: 14) {
                ArtImage(url: artwork.imageURL, tallest: 0.5, widest: 2.2)
                    .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: 20, style: .continuous).strokeBorder(Palette.border.opacity(0.6), lineWidth: 1))
                    .overlay {
                        Image(systemName: "heart.fill").font(.system(size: 90)).foregroundStyle(.white)
                            .budgetShadow(color: .black.opacity(0.25), radius: 14, y: 4)
                            .scaleEffect(heart ? 1 : 0.4)
                            .rotationEffect(.degrees(heart ? 0 : -12))
                            .offset(y: heart ? 0 : 12)
                            .opacity(heart ? 1 : 0)
                    }
                    .onTapGesture(count: 2) { doubleTap() }
                    .onTapGesture { zoom = true }
                // Who drew it and what it is, on one soft card.
                VStack(alignment: .leading, spacing: 12) {
                    if !artwork.title.isEmpty {
                        Text(artwork.title).font(.display(26)).foregroundStyle(Palette.text)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    HStack(spacing: 10) {
                        Button { path.append(.person(artwork.authorEmail)) } label: {
                            HStack(spacing: 10) {
                                Avatar(url: model.person(artwork.authorEmail)?.picture ?? artwork.authorPicture, name: model.name(artwork.authorEmail, artwork.authorName), size: 42)
                                VStack(alignment: .leading, spacing: 1) {
                                    Text(model.name(artwork.authorEmail, artwork.authorName)).font(.jakarta(15, .semibold)).foregroundStyle(Palette.text).lineLimit(1)
                                    Text(Dates.ago(artwork.created)).font(.jakarta(12)).foregroundStyle(Palette.muted)
                                }
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(SoftPressStyle())
                        Spacer(minLength: 8)
                        FollowButton(email: artwork.authorEmail, compact: true)
                    }
                    if !artwork.text.isEmpty {
                        Text(artwork.text).font(.jakarta(15)).foregroundStyle(Palette.text2)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    if !artwork.medium.isEmpty || !artwork.year.isEmpty {
                        HStack(spacing: 8) {
                            if !artwork.medium.isEmpty { tag(artwork.medium.replacingOccurrences(of: "_", with: " ").capitalized, "paintbrush.pointed.fill") }
                            if !artwork.year.isEmpty { tag(artwork.year, "calendar") }
                        }
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 4)
                HStack(spacing: 10) {
                    Button { toggleLike() } label: {
                        HStack(spacing: 6) {
                            Image(systemName: liked ? "heart.fill" : "heart")
                                .symbolEffect(.bounce, value: liked)
                                .contentTransition(.symbolEffect(.replace))
                            Text("\(artwork.likeTotal)").monospacedDigit().contentTransition(.numericText())
                        }
                        .font(.jakarta(15, .semibold))
                        .foregroundStyle(liked ? .white : Palette.text)
                        .lineLimit(1).minimumScaleFactor(0.85).padding(.horizontal, 16).frame(height: 42)
                        .background(liked ? Theme.main : Palette.surface2, in: Capsule())
                        .motion(Motion.playful, value: liked)
                    }
                    .buttonStyle(BouncyStyle(scale: 0.92))
                    .accessibilityLabel(liked ? "Unlike" : "Like")
                    .sensoryFeedback(.impact(weight: .light), trigger: liked)
                    MorphPill(on: saved, offTitle: "Save", onTitle: "Saved", offIcon: "bookmark", onIcon: "bookmark.fill", size: .large) { toggleSave() }
                    ShareLink(item: ReelLinks.artwork(artwork.id), subject: Text(artwork.title), message: Text("\(artwork.title) by \(artwork.authorName) on Sugerly")) { Image(systemName: "paperplane.fill") }
                        .buttonStyle(OutlineButtonStyle())
                    Spacer()
                    Menu {
                        if mine || artwork.allowDownload {
                            Button { Task { await download() } } label: { Label("Save to Photos", systemImage: "square.and.arrow.down") }
                                .disabled(downloading)
                        }
                        if mine {
                            Button { Task { await setAllowDownload(!artwork.allowDownload) } } label: {
                                Label(artwork.allowDownload ? "Stop others saving it" : "Let others save it",
                                      systemImage: artwork.allowDownload ? "lock" : "square.and.arrow.down.on.square")
                            }
                        }
                        if artwork.authorEmail != me {
                            Button { reporting = ReportSheet.Target(id: artwork.id, type: "artwork", ownerEmail: artwork.authorEmail, preview: artwork.title, link: "/Gallery?art=\(artwork.id)") } label: { Label("Report", systemImage: "flag") }
                        }
                        if artwork.authorEmail == me || model.me?.isModerator == true {
                            Button(role: .destructive) {
                                Task {
                                    do {
                                        try await FS.delete("Artwork", artwork.id)
                                        Removed.shared.add(artwork.id)
                                        model.showToast("Drawing deleted", icon: "trash.fill")
                                        if !path.isEmpty { path.removeLast() }
                                    } catch {
                                        model.showToast("Couldn't delete it. Try again.", error: true)
                                    }
                                }
                            } label: { Label("Delete", systemImage: "trash") }
                        }
                    } label: { Image(systemName: "ellipsis").font(.system(size: 18, weight: .bold)).foregroundStyle(Palette.muted).frame(width: 40, height: 40) }
                }
            }
            .padding(4)
        }
        .navigationBarTitleDisplayMode(.inline)
        .sheet(item: $reporting) { target in ReportSheet(target: target) }
        .fullScreenCover(isPresented: $zoom) { ZoomImage(url: artwork.imageURL) }
    }

    private func tag(_ text: String, _ icon: String) -> some View {
        Label(text, systemImage: icon).font(.jakarta(12, .medium)).foregroundStyle(Palette.text2)
            .padding(.horizontal, 10).padding(.vertical, 5)
            .background(Palette.surface2, in: Capsule())
    }

    private func doubleTap() {
        if !liked { toggleLike() }
        withAnimation(.spring(response: 0.32, dampingFraction: 0.55)) { heart = true }
        Task { try? await Task.sleep(for: .milliseconds(650)); withAnimation(.easeIn(duration: 0.2)) { heart = false } }
    }

    private func toggleLike() {
        guard let meProfile = model.me, !liking else { return }
        liking = true
        let before = artwork
        let liking = !LikeBook.shared.isLiked(before, me: me)
        TapSound.play(liking ? .like : .tap)
        artwork.setLiked(liking, me: me)
        Task {
            defer { self.liking = false }
            do {
                try await LikeBook.shared.write(before, liking: liking, me: me, owner: before.authorEmail)
                ArtworkEvents.publish(artwork)
                if liking { Notify.send(to: artwork.authorEmail, from: meProfile, type: "like", message: "\(meProfile.displayName) liked your artwork \"\(artwork.title)\"", link: "/Gallery?art=\(artwork.id)") }
            } catch { artwork.restoreLikes(from: before); model.showToast("Could not save your like. Try again.", error: true) }
        }
    }

    // Saves the drawing to your photos: someone else's always carries the
    // artist's @name, small and see-through, in the bottom corner.
    private func download() async {
        guard !downloading else { return }
        downloading = true
        defer { downloading = false }
        let artist = model.name(artwork.authorEmail, artwork.authorName)
        do {
            try await ArtworkSaver.save(artwork.imageURL, credit: mine ? nil : "@\(artist) · Sugerly")
            model.showToast("Saved to your photos", icon: "square.and.arrow.down")
        } catch {
            model.showToast((error as? APIError)?.message ?? "Couldn't save it. Try again.", error: true)
        }
    }

    private func setAllowDownload(_ on: Bool) async {
        let before = artwork.allowDownload
        artwork.allowDownload = on
        do {
            try await FS.update("Artwork", artwork.id, ["allow_download": on, "updated_date": FS.nowISO()])
            ArtworkEvents.publish(artwork)
            model.showToast(on ? "Others can save it (with your name on it)" : "Only you can save it now", icon: on ? "square.and.arrow.down" : "lock.fill")
        } catch {
            artwork.allowDownload = before
            model.showToast("Couldn't change that. Try again.", error: true)
        }
    }

    private func toggleSave() {
        guard let meProfile = model.me, !saving else { return }
        saving = true
        var next = meProfile.savedArtworks
        let saving = !next.contains(artwork.id)
        if saving { next.append(artwork.id) } else { next.removeAll { $0 == artwork.id } }
        Task {
            defer { self.saving = false }
            do {
                try await model.updateMe(["saved_artworks": next])
                model.showToast(saving ? "Saved to your collection" : "Removed from saved", icon: "bookmark")
            } catch { model.showToast("Could not save your change. Try again.", icon: "exclamationmark.circle") }
        }
    }
}

// Pinch to zoom (then drag to look around), double-tap to zoom in or out,
// and drag down to close.
struct ZoomImage: View {
    let url: String
    @Environment(\.dismiss) private var dismiss
    @State private var scale: CGFloat = 1
    @State private var baseScale: CGFloat = 1
    @State private var offset: CGSize = .zero
    @State private var baseOffset: CGSize = .zero

    private var zoomed: Bool { scale > 1.01 }

    private var backdrop: Double {
        guard !zoomed else { return 1 }
        let pulled = Double(abs(offset.height)) / 400.0
        return 1.0 - Swift.min(0.6, pulled)
    }

    var body: some View {
        ZStack(alignment: .topTrailing) {
            Color.black.ignoresSafeArea().opacity(backdrop)
            RemoteImage(url: url, contentMode: .fit)
                .scaleEffect(zoomed ? scale : 1 - Swift.min(0.15, abs(offset.height) / 1600))
                .offset(offset)
                .gesture(magnify.simultaneously(with: drag))
                .onTapGesture(count: 2) {
                    withAnimation(.spring(response: 0.38, dampingFraction: 0.86)) {
                        if zoomed { reset() } else { scale = 2.5; baseScale = 2.5 }
                    }
                }
            Button { dismiss() } label: {
                Image(systemName: "xmark").font(.system(size: 15, weight: .bold)).foregroundStyle(.white)
                    .frame(width: 40, height: 40).background(.white.opacity(0.18), in: Circle())
                    .contentShape(Circle())
            }
            .buttonStyle(BouncyStyle())
            .accessibilityLabel("Close")
            .padding(16)
            .opacity(backdrop)
        }
        .statusBarHidden()
        .sensoryFeedback(.impact(weight: .light), trigger: zoomed)
    }

    private var magnify: some Gesture {
        MagnifyGesture()
            .onChanged { v in scale = Swift.min(6, Swift.max(1, baseScale * v.magnification)) }
            .onEnded { _ in
                baseScale = scale
                if scale < 1.05 { withAnimation(.spring(response: 0.38, dampingFraction: 0.86)) { reset() } }
            }
    }

    private var drag: some Gesture {
        DragGesture()
            .onChanged { v in
                if zoomed {
                    offset = CGSize(width: baseOffset.width + v.translation.width, height: baseOffset.height + v.translation.height)
                } else {
                    offset = CGSize(width: 0, height: v.translation.height)
                }
            }
            .onEnded { v in
                if zoomed {
                    baseOffset = offset
                } else if abs(v.translation.height) > 140 || abs(v.predictedEndTranslation.height) > 420 {
                    dismiss()
                } else {
                    withAnimation(.spring(response: 0.38, dampingFraction: 0.86)) { offset = .zero; baseOffset = .zero }
                }
            }
    }

    private func reset() {
        scale = 1
        baseScale = 1
        offset = .zero
        baseOffset = .zero
    }
}

struct NewArtworkView: View {
    static let mediums = ["painting", "digital", "drawing", "photography", "sculpture", "mixed_media", "other"]
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var title = ""
    @State private var text = ""
    @State private var medium = "digital"
    @State private var allowDownload = true
    @State private var item: PhotosPickerItem?
    @State private var image: UIImage?
    @State private var nsfw: Bool?
    @State private var busy = false
    @State private var status: String?
    @State private var error: String?

    private var named: Bool { !title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    var body: some View {
        ComposerScaffold(title: "New fan art", actionTitle: "Share", busy: busy, canPost: nsfw != nil && image != nil && named,
                         hint: nsfw == nil ? "Choose General or NSFW" : image == nil ? "Add your drawing first" : "Give your drawing a title",
                         status: status, error: error,
                         onClose: { dismiss() }, onPost: { Task { await share() } }) {
            ContentRatingPicker(selection: $nsfw)
            PhotoPickerCard(item: $item, image: $image)
            VStack(alignment: .leading, spacing: 8) {
                Text("Title").font(.jakarta(13, .bold)).foregroundStyle(Palette.text2)
                SugarField(placeholder: "Name your drawing", text: $title)
            }
            VStack(alignment: .leading, spacing: 8) {
                Text("About it").font(.jakarta(13, .bold)).foregroundStyle(Palette.text2)
                SugarField(placeholder: "Tell people about it (optional)", text: $text, lines: 3...6)
            }
            VStack(alignment: .leading, spacing: 8) {
                Text("Medium").font(.jakarta(13, .bold)).foregroundStyle(Palette.text2)
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(Self.mediums, id: \.self) { m in
                            Chip(title: m.replacingOccurrences(of: "_", with: " ").capitalized, active: medium == m) { medium = m }
                        }
                    }
                    .padding(.vertical, 6)
                }
                .scrollClipDisabled()
            }
            // Others can save it to their photos, always with your @name
            // on it; off keeps it on Sugerly only.
            Toggle(isOn: $allowDownload) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Allow saving").font(.jakarta(15, .bold)).foregroundStyle(Palette.text)
                    Text("People can save it to their photos with your @\(model.me?.displayName ?? "name") on it. You can change this later.")
                        .font(.jakarta(12)).foregroundStyle(Palette.muted)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .tint(Theme.main)
            .padding(14)
            .frostedFill(in: RoundedRectangle(cornerRadius: 20, style: .continuous))
            .accessibilityIdentifier("artwork-allow-saving")
        }
        .onChange(of: image == nil) { _, _ in error = nil }
    }

    private func share() async {
        guard let nsfw, let me = model.me, let image else { return }
        error = nil
        guard await TextGuard.clear([title, text], kind: .caption, model: model) else { return }
        busy = true
        status = "Getting your drawing ready…"
        defer { busy = false; status = nil }
        let picture = image
        guard let data = await Task.detached(priority: .userInitiated, operation: { ImageTools.jpeg(picture) }).value else {
            TextGuard.forget(.caption, model: model)
            error = "Couldn't read that picture. Try another one."
            return
        }
        do {
            status = "Uploading…"
            let url = try await StorageClient.upload(data, contentType: "image/jpeg", fileExtension: "jpg", markedNSFW: nsfw)
            status = "Hanging it on the wall…"
            let now = FS.nowISO()
            let doc: Doc = [
                "title": title.trimmingCharacters(in: .whitespacesAndNewlines), "description": text.trimmingCharacters(in: .whitespacesAndNewlines),
                "nsfw": nsfw, "image_url": url, "medium": medium, "tags": Hashtags.tags(title, text),
                "year": "\(Calendar.current.component(.year, from: Date()))", "is_featured": false,
                "user_email": me.email, "user_display_name": me.displayName, "user_profile_picture": me.picture,
                "likes": [String](), "created_by": me.email, "created_date": now, "updated_date": now,
                "allow_download": allowDownload,
            ]
            let created = try await FS.create("Artwork", RatedContent.forStorage(doc))
            if !nsfw { ArtworkEvents.publish(Artwork(created)) }
            try? await model.addToMe(["xp": 25, "coins": 5])
            dismiss()
            model.showToast(nsfw ? "Posted to NSFW" : "Added to the fan art wall · +25 XP", icon: "paintpalette.fill")
        } catch {
            TextGuard.forget(.caption, model: model)
            self.error = PostProblem.message(error)
        }
    }
}
