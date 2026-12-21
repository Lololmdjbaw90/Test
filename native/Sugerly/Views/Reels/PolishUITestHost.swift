#if DEBUG
import SwiftUI
import PhotosUI
import ImageIO

// Isolated real controls: no login, account mutations, or remote fixtures.
struct PolishUITestHost: View {
    @Environment(AppModel.self) private var model
    static let overlayID = UUID(uuidString: "00000000-0000-0000-0000-000000000001")!
    @State private var stickers = [TextSticker(id: overlayID, text: "Hello Sugerly", start: 1, end: 7)]
    @State private var selected: UUID?
    @State private var selectedSlide: Int?
    @State private var photoItem: PhotosPickerItem?
    @State private var slideSeconds: [Double] = []
    @State private var playhead = 0.0
    @State private var editor: TextSticker?
    private var preview: Bool { ProcessInfo.processInfo.arguments.contains("--design-preview") }
    @State private var commentSheet = false
    @State private var tab = 0
    @State private var likes = false
    @State private var action = "Ready"
    @State private var path: [Route] = []
    @State private var posts: PostsStore = {
        let store = PostsStore()
        store.hasMore = false
        store.posts = [Post(["id": "sample-post", "user_email": "fixture@example.invalid", "user_display_name": "Luna", "title": "A tiny work in progress", "content": "Trying a new colour palette today. Pink skies or peach skies?", "created_date": FS.nowISO()])]
        return store
    }()
    @State private var notes = NotificationsStore()
    @State private var player = Player()
    @State private var chats = ChatStore()
    private let art = Artwork(["id": "ui-art", "title": "Pink sketch", "user_display_name": "Luna", "user_email": "fixture@example.invalid"])

    var body: some View {
        VStack(spacing: 12) {
            if ProcessInfo.processInfo.arguments.contains("--record-home-scroll") {
                Text(RenderingBudget.shared.recording ? "Recording budget active" : "Normal rendering").accessibilityIdentifier("home-recording-state")
            }
            if !preview {
            Picker("Screen", selection: $tab) {
                Text("Editor").tag(0)
                Text("Fanart").tag(1)
                Text("Community").tag(2)
                Text("Wall").tag(3)
                Text("Home").tag(4)
                Text("Chats").tag(5)
            }.pickerStyle(.segmented).padding()
            }
            if ProcessInfo.processInfo.arguments.contains("--check-provider-policy") {
                Text(ProviderReleaseFixture.result).accessibilityIdentifier("provider-policy")
            }
            if ProcessInfo.processInfo.arguments.contains("--check-performance-policy") {
                Text(PerformanceFixture.result).font(.caption2).accessibilityIdentifier("performance-policy")
            }
            if ProcessInfo.processInfo.arguments.contains("--check-recording-policy") {
                RecordingPerformanceFixture()
            } else if tab == 15 {
                Button("Open comments") { commentSheet = true }
                    .sheet(isPresented: $commentSheet) {
                        Button("Check comment") {
                            let message = "OMG ITS SO CUTE!!!"
                            let ok = !ModEngine.analyze(message, kind: .comment).blocked && !ModEngine.analyze(message, kind: .message).blocked
                            model.showToast(ok ? "Excited comment allowed" : "Unexpected filter warning")
                        }
                    }
            } else if tab == 0 {
                Text(stickers.first.map { String(format: "%.2f,%.2f", $0.start, $0.end ?? 10) } ?? "Deleted")
                    .accessibilityIdentifier("timing-value")
                Text(StickerFont.allCases.allSatisfy { UIFont(name: $0.uiName, size: 16) != nil } ? "Fonts loaded" : "Missing font")
                Spacer()
                ReelTimeline(length: 10, playhead: playhead, playing: false, thumbs: [], slides: [],
                             slideSeconds: $slideSeconds, stickers: $stickers, selected: $selected, selectedSlide: $selectedSlide,
                             photoItem: $photoItem, onSeek: { playhead = $0 }, onScrub: { _ in }, onTogglePlay: {},
                             onAddText: { editor = TextSticker(text: "") }, onAddSticker: {}, onEditText: { editor = $0 },
                             onCheckpoint: {}, onMoveSlide: { _, _ in }, onDeleteSlide: { _ in })
                    .frame(height: 270).background(Color(hex: 0x24101B))
                Spacer()
            } else if tab == 1 {
                Text(action).accessibilityIdentifier("art-action")
                GalleryCard(artwork: art, liked: likes, onOpen: { action = "Opened artwork" }, onLike: { likes.toggle(); action = "Liked artwork" }, onProfile: { action = "Opened artist" })
                    .frame(width: 190)
                Spacer()
            } else if tab == 2 {
                NavigationStack(path: $path) {
                    CommunityView(path: $path, compose: {})
                }
            } else if tab == 3 {
                NavigationStack(path: $path) {
                    GalleryView(path: $path, initialArtworks: [art])
                }
            } else if tab == 10 {
                // A call coming in over Home, as it shows in the app.
                NavigationStack(path: $path) {
                    HomeView(path: $path, compose: { _ in }, loadContent: false)
                }
                .overlay(alignment: .top) {
                    IncomingCallBanner(call: CallInfo(["id": "preview-call", "caller_email": "luna@example.invalid", "caller_name": "Luna",
                                                       "member_emails": ["luna@example.invalid", "test@example.invalid"],
                                                       "member_names": ["luna@example.invalid": "Luna"], "status": "ringing"]))
                        .padding(.top, 4)
                }
            } else if tab == 11 {
                SplashView()
            } else if tab == 12 {
                Text(ArtworkSaverFixture.result).font(.caption2).accessibilityIdentifier("artwork-watermark")
                NewArtworkView()
            } else if tab == 13 {
                NavigationStack(path: $path) {
                    VStack(spacing: 0) {
                        ChatSectionSwitch(selection: .constant(1), unread: 3).padding(.horizontal, 16).padding(.vertical, 8)
                        ServerList(path: $path, initialServers: ServerPreviewFixture.servers)
                    }
                }
            } else if tab == 14 {
                NavigationStack(path: $path) {
                    ServerPanel(store: ServerPreviewFixture.store, path: $path, onLeft: {})
                        .navigationTitle("Doodle Club").navigationBarTitleDisplayMode(.inline)
                }
            } else if tab == 9 {
                NavigationStack {
                    ChatView(conversation: Conversation(id: "stress-chat", members: ["test@example.invalid", "friend@example.invalid"], isGroup: true, groupName: "History test", last: nil, unread: 0), loadMessages: false,
                        previewMessages: (0..<400).map { i in Message(["id": "history-\(i)", "content": "History message \(i)", "user_email": i % 2 == 0 ? "test@example.invalid" : "friend@example.invalid", "created_date": Dates.iso(Date(timeIntervalSince1970: 1_790_000_000 + Double(i)))]) })
                }
            } else if tab == 8 {
                NewCommissionView(existing: Commission([
                    "id": "fixture-listing", "title": "Pet portraits", "description": "A local editing fixture",
                    "tiers": [["name": "Sketch", "price": 10], ["name": "Colour", "price": 20], ["name": "Portrait", "price": 30]]
                ]), initialSamples: [UIImage(systemName: "star.fill"), UIImage(systemName: "heart.fill"), UIImage(systemName: "moon.fill")].compactMap { $0 }) {}
            } else if tab == 6 {
                EditProfileView()
            } else if tab == 7 {
                NavigationStack { Form { AppearanceSettings() }.navigationTitle("Appearance") }
            } else if tab == 5 {
                NavigationStack(path: $path) { ChatListView(path: $path) }
            } else {
                NavigationStack(path: $path) {
                    HomeView(path: $path, compose: { _ in }, loadContent: false)
                }
            }
        }
        .sugarBackground()
        .background(ToastPresenter(model: model))
        // Everything the real pages read (the top bar's bell, the music and
        // call bar), without logging in.
        .environment(posts).environment(notes).environment(player).environment(chats)
        .environment(VoiceEngine.shared).environment(CallCenter.shared)
        .onAppear {
            if ProcessInfo.processInfo.arguments.contains("--record-home-scroll") { RenderingBudget.shared.simulateRecording(true) }
            model.me = UserProfile(["id": "fixture-user", "email": "test@example.invalid", "display_name": "Mimi", "coins": 1280, "xp": 340])
            if preview {
                let args = ProcessInfo.processInfo.arguments
                tab = args.contains("--preview-servers") ? 13 : args.contains("--preview-server-page") ? 14 : args.contains("--preview-call") ? 10 : args.contains("--preview-loading") ? 11 : args.contains("--preview-new-art") ? 12 : args.contains("--preview-chat-history") ? 9 : args.contains("--preview-commission") ? 8 : args.contains("--preview-profile") ? 6 : args.contains("--preview-appearance") ? 7 : args.contains("--preview-community") ? 2 : args.contains("--preview-chats") ? 5 : 4
                if args.contains("--preview-toast") { tab = 15 }
                posts.posts = [
                    Post(["id": "sample-post", "user_email": "luna@example.invalid", "user_display_name": "Luna", "title": "Little things, big smiles", "content": "Made time to draw today. What are you working on? #art", "created_date": FS.nowISO()]),
                    Post(["id": "sample-post-2", "user_email": "kai@example.invalid", "user_display_name": "Kai", "title": "Your daily reminder", "content": "You don’t have to finish everything today. A little progress counts too.", "created_date": FS.nowISO()]),
                    Post(["id": "sample-post-3", "user_email": "bea@example.invalid", "user_display_name": "Bea", "title": "Sketchbook check-in", "content": "Pink skies or peach skies? Help me choose! #sketchbook", "created_date": FS.nowISO()])
                ]
                chats.conversations = ["Luna", "Kai", "Art friends", "Bea"].enumerated().map { i, name in
                    let email = name.lowercased().replacingOccurrences(of: " ", with: "") + "@example.invalid"
                    let last = Message(["id": "preview-message-\(i)", "user_email": email, "user_display_name": name, "content": ["That looks so cute!!", "Want to draw together later?", "Bea: Just shared my new sketch", "Thanks for the inspiration ♡"][i], "created_date": Dates.iso(Date().addingTimeInterval(-Double(i + 1) * 180)), "member_emails": ["test@example.invalid", email]])
                    return Conversation(id: "preview-chat-\(i)", members: ["test@example.invalid", email], isGroup: i == 2, groupName: i == 2 ? name : "", last: last, unread: i == 0 ? 2 : 0)
                }
            }
        }
        .sheet(item: $editor) { sticker in
            TextStickerEditor(sticker: sticker) { updated in
                if let i = stickers.firstIndex(where: { $0.id == updated.id }) { stickers[i] = updated } else { stickers.append(updated) }
            } onDelete: { id in stickers.removeAll { $0.id == id } }
        }
    }
}
// Sample servers for the Servers previews (nothing is loaded or saved).
@MainActor
private enum ServerPreviewFixture {
    static let servers: [Server] = [
        Server(["id": "preview-doodle", "name": "Doodle Club", "description": "Daily sketch prompts and gentle feedback.", "owner_email": "luna@example.invalid",
                "member_emails": ["test@example.invalid", "luna@example.invalid", "kai@example.invalid", "bea@example.invalid"]]),
        Server(["id": "preview-study", "name": "Study Buddies", "description": "Focus rooms and lo-fi.", "owner_email": "kai@example.invalid",
                "member_emails": ["test@example.invalid", "kai@example.invalid"]]),
        Server(["id": "preview-cozy", "name": "Cozy Games", "description": "Farming sims, puzzle games and good vibes. Weekly game nights on Fridays.", "owner_email": "bea@example.invalid",
                "member_emails": ["bea@example.invalid", "kai@example.invalid", "mo@example.invalid"]]),
        Server(["id": "preview-pets", "name": "Pet Portraits", "description": "Show us your pets, drawn or photographed.", "owner_email": "mo@example.invalid",
                "member_emails": ["mo@example.invalid"]]),
    ]
    static let store: ServerStore = {
        let store = ServerStore(servers[0])
        store.channels = [
            ServerChannel(["id": "c1", "community_id": "preview-doodle", "name": "general", "type": "text", "description": "Say hi!", "position": 0]),
            ServerChannel(["id": "c2", "community_id": "preview-doodle", "name": "daily-prompt", "type": "text", "description": "Today's sketch idea", "position": 1]),
            ServerChannel(["id": "c3", "community_id": "preview-doodle", "name": "feedback", "type": "text", "position": 2]),
            ServerChannel(["id": "c4", "community_id": "preview-doodle", "name": "Draw together", "type": "voice", "position": 3]),
        ]
        store.loaded = true
        return store
    }()
}

// Someone else's drawing saved to Photos gets the artist's @name in the
// bottom right corner; the rest of the picture stays as it was.
private enum ArtworkSaverFixture {
    static let result: String = {
        let size = CGSize(width: 400, height: 300)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let plain = UIGraphicsImageRenderer(size: size, format: format).image { context in
            UIColor(red: 0.1, green: 0.1, blue: 0.2, alpha: 1).setFill()
            context.fill(CGRect(origin: .zero, size: size))
        }
        let signed = ArtworkSaver.signed(plain, credit: "@Luna · Sugerly")
        guard signed.size == size, let image = signed.cgImage,
              let data = image.dataProvider?.data, let bytes = CFDataGetBytePtr(data) else { return "Watermark missing" }
        let row = image.bytesPerRow, step = image.bitsPerPixel / 8
        func bright(_ x: Int, _ y: Int) -> Int { let o = y * row + x * step; return Int(bytes[o]) + Int(bytes[o + 1]) + Int(bytes[o + 2]) }
        let corner = (300..<392).flatMap { x in (270..<292).map { y in bright(x, y) } }.max() ?? 0
        let elsewhere = bright(20, 20)
        return corner > elsewhere + 150 ? "Watermark drawn" : "Watermark missing"
    }()
}

private struct RecordingPerformanceFixture: View {
    private let budget = RenderingBudget.shared
    @State private var captureID = UUID()
    private static let gif: UIImage = {
        let renderer = UIGraphicsImageRenderer(size: CGSize(width: 32, height: 32))
        let frames = [UIColor.systemPink, UIColor.systemTeal].map { color in
            renderer.image { context in color.setFill(); context.fill(CGRect(x: 0, y: 0, width: 32, height: 32)) }
        }
        return UIImage.animatedImage(with: frames, duration: 0.4)!
    }()
    var body: some View {
        VStack(spacing: 16) {
            Text(budget.limited ? "Recording budget active" : "Normal rendering").accessibilityIdentifier("recording-budget-state")
            LoadedImage(image: Self.gif, fill: false).frame(width: 64, height: 64)
            Button("Start recording simulation") { budget.simulateRecording(true) }
            Button("Stop recording simulation") { budget.simulateRecording(false) }
            Button("Start scene capture") { budget.simulateRecording(nil); budget.sceneCapture(true, id: captureID) }
            Button("Stop scene capture") { budget.sceneCapture(false, id: captureID) }
        }
        .onAppear { budget.simulateRecording(false) }
        .onDisappear { budget.sceneCapture(false, id: captureID); budget.simulateRecording(nil) }
    }
}

// Exercise the real image decoders without network access or private accounts.
@MainActor
private enum PerformanceFixture {
    static let result: String = {
        let data = NSMutableData()
        guard let destination = CGImageDestinationCreateWithData(data, "com.compuserve.gif" as CFString, 2, nil) else { return "GIF fixture failed" }
        let renderer = UIGraphicsImageRenderer(size: CGSize(width: 16, height: 16))
        for (index, color) in [UIColor.red, UIColor.blue].enumerated() {
            let image = renderer.image { context in color.setFill(); context.fill(CGRect(x: 0, y: 0, width: 16, height: 16)) }
            guard let cg = image.cgImage else { return "GIF frame failed" }
            CGImageDestinationAddImage(destination, cg, [kCGImagePropertyGIFDictionary: [kCGImagePropertyGIFDelayTime: index == 0 ? 0.02 : 10_000_000]] as CFDictionary)
        }
        guard CGImageDestinationFinalize(destination),
              let poster = AnimatedImages.decode(data as Data, maxPixel: 16, maxFrames: 1), poster.images == nil,
              let animated = AnimatedImages.decode(data as Data, maxPixel: 16, maxFrames: 2), (animated.images?.count ?? 0) >= 2 else { return "GIF playback policy failed" }
        let links = UserProfile(["website": "legacy.example.com", "websites": ["example.com", "https://portfolio.example.com", "javascript://bad.com", "example.com"]])
        guard links.profileLinks.count == 2, ProfileLinks.url("javascript://bad.com") == nil else { return "Profile link validation failed" }
        guard ["toggle", "toggleOff", "like", "send", "receive", "chime", "error", "reward"].allSatisfy({ TapSound.bundled($0) != nil }) else { return "Bundled sounds missing" }
        guard !Motion.ambient else { return "Decorative animations still running" }
        guard ImagePipeline.cacheKey("fixture", maxPixel: 96) != ImagePipeline.cacheKey("fixture") else { return "Thumbnail cache collision" }
        return "Performance fixtures passed"
    }()
}
enum ProviderReleaseFixture {
    static var result: String {
        let blocked = ["https://media.giphy.com/a.gif#sticker", "https://i.giphy.com/a.webp", "https://cdn-images.dzcdn.net/a.jpg", "https://api.deezer.com/track/1"]
        let local = ["https://firebasestorage.googleapis.com/v0/b/app/o/user.gif", "https://sugerly.netlify.app/art.png", "file:///tmp/original.mov"]
        let old = Track(id: "deezer_123", title: "Old draft", artist: "", audioURL: "https://example.com/audio.mp3", coverURL: "", external: nil)
        let passes = !ProviderMedia.giphyEnabled && !ProviderMedia.catalogMusicEnabled && blocked.allSatisfy { !ProviderMedia.allows($0) } && local.allSatisfy { ProviderMedia.allows($0) } && !ProviderMedia.allows(old) && !ProviderMedia.allowsReelMusic(source: "deezer:123", url: "https://example.com/audio.mp3")
        return passes ? "Provider release policy passed" : "Provider release policy failed"
    }
}
#endif
