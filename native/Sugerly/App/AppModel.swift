import Foundation
import Observation
import SwiftUI
import UIKit

// The signed-in person and everything shared across tabs.
@MainActor
@Observable
final class AppModel {
    enum Phase: Equatable { case loading, signedOut, signedIn, offline(String), banned(String) }

    var phase: Phase = .loading
    var me: UserProfile?
    // Everyone on Sugerly, by email (names and pictures for chats and posts).
    var people: [String: UserProfile] = [:]
    // The little pop-up at the top ("Saved", "Posted!", errors).
    var toast: Toast?
    // Opens the notifications page (the bell, or a notification tap).
    var showNotifications = false
    // Your account (your picture in the top left corner).
    var showMenu = false
    // The "Create something" sheet (the + in the top right corner).
    var showCreate = false
    // Ask the shell to switch tabs (e.g. "See all" art → Gallery tab).
    var tabRequest: AppTab?
    // "Use this sound" on a reel: opens the reel maker with that sound.
    var soundRequest: Track?
    // A brand-new account sees the welcome setup before the app.
    var needsSetup = false
    // The soft "see you soon" screen shown over everything while logging out.
    var goodbye = false
    // "Setting things up for you" over everything while logging in, so the
    // app's first pages build and load behind it instead of popping in.
    var settingUp = false
    // Home says when its first look has loaded (ends the setting-up screen).
    @ObservationIgnored var shellReady = false
    @ObservationIgnored private var leaving = false

    private var auth: AuthClient { AuthClient.shared }

    func showToast(_ text: String, icon: String = "checkmark.circle.fill", error: Bool = false) {
        let next = Toast(text: text, icon: error ? "exclamationmark.circle.fill" : icon, error: error)
        TapSound.play(error || icon.hasPrefix("exclamationmark") ? .error : .chime)
        withMotion(.spring(response: 0.36, dampingFraction: 0.82)) { toast = next }
        Task {
            try? await Task.sleep(for: .seconds(error ? 4.5 : 2.4))
            if toast?.id == next.id { withAnimation(.easeOut(duration: 0.25)) { toast = nil } }
        }
    }

    func start() async {
        guard auth.hasSession else { phase = .signedOut; return }
        do {
            try await loadProfile()
            phase = entryPhase
        } catch let error as APIError where error.status == -1 {
            phase = .offline(error.message)
        } catch {
            auth.signOut()
            phase = .signedOut
        }
    }

    func signIn(email: String, password: String) async throws {
        try await auth.signIn(email: email, password: password)
        try await loadProfile()
        await enterGently { self.phase = self.entryPhase }
    }

    // Email code, backup code or quick login: the server's one-time pass.
    func signIn(token: String, email: String?) async throws {
        try await auth.signIn(customToken: token, email: email)
        try await loadProfile()
        await enterGently { self.phase = self.entryPhase }
    }

    func signUp(name: String, email: String, password: String) async throws {
        try await auth.signUp(email: email, password: password, name: name)
        try await loadProfile(newName: name)
        await enterGently { self.phase = self.entryPhase }
    }

    // Banned accounts see the ban screen instead of the app.
    var entryPhase: Phase {
        guard let me, me.isBanned else { return .signedIn }
        return .banned(Self.banMessage(me))
    }

    static func banMessage(_ u: UserProfile) -> String {
        var text = u.banReason.isEmpty ? "An admin banned this account." : u.banReason
        if let until = Dates.parse(u.bannedUntil) {
            text += "\nThe ban ends \(until.formatted(date: .abbreviated, time: .shortened))."
        }
        return text
    }

    // Checked every couple of minutes while the app is open.
    func checkBan() async {
        guard let uid = auth.uid, let doc = try? await FS.get("User", uid) else { return }
        let fresh = UserProfile(doc)
        if fresh.isBanned { phase = .banned(Self.banMessage(fresh)) }
    }

    // Loads User/<uid>, creating it the same way the website does on first login.
    func loadProfile(newName: String? = nil) async throws {
        guard let uid = auth.uid else { throw APIError(message: "Please log in again.", status: 401) }
        Drafts.owner = uid
        Drafts.adoptLegacy()
        let email = (auth.email ?? "").lowercased()
        if let doc = try await FS.get("User", uid) {
            me = UserProfile(doc)
        } else {
            let name = (newName?.isEmpty == false ? newName! : String(email.split(separator: "@").first ?? "artist"))
            let now = FS.nowISO()
            let profile: Doc = [
                "id": uid, "email": email, "full_name": name, "display_name": name, "profile_picture": "",
                "role": FirebaseConfig.siteOwners.contains(email) ? "admin" : "user",
                "bio": "", "following": [String](), "xp": 0, "coins": 0, "nitro_active": false,
                "onboarding_completed": false, "theme": "light", "accent": "rose",
                "saved_artworks": [String](), "saved_posts": [String](),
                "last_seen": now, "created_date": now, "updated_date": now,
            ]
            let created = try await FS.create("User", profile, id: uid)
            me = UserProfile(created)
        }
        if let me { people[me.email] = me }
        needsSetup = me?.setupDone == false
        profilesSince = Date()
        let searchName = (me?.displayName ?? "").lowercased()
        Task { try? await FS.update("User", uid, ["last_seen": FS.nowISO(), "search_name": searchName]) }
        // The rest waits until the first screen is up, so logging in stays smooth.
        Task {
            try? await Task.sleep(for: .seconds(1.5))
            await loadPeople()
        }
        Task {
            try? await Task.sleep(for: .seconds(3))
            await Referrals.ensureCode(self)
            await Referrals.claim(self)
        }
    }

    // A starter set of the most recently active people (not everyone: there
    // could be billions). Anyone else is fetched on demand the first time
    // they show up on screen (see person()).
    func loadPeople() async {
        let recent = (try? await FS.query("User", orderBy: "last_seen", limit: 300)) ?? []
        var map = people
        for doc in recent {
            let user = UserProfile(doc)
            if !user.email.isEmpty { map[user.email] = user }
        }
        if let me { map[me.email] = me }
        people = map
    }

    func refreshAdminPeople() async {
        guard me?.isAdmin == true else { return }
        let known = Array(people.values.filter { $0.email != me?.email }.prefix(300))
        do {
            let fresh = try await FS.getMany("User", known.map(\.id))
            for user in known where fresh[user.id] == nil {
                people.removeValue(forKey: user.email)
                Removed.shared.add(user.id)
            }
            await loadPeople()
        } catch { /* Keep the last successful list when offline. */ }
    }

    func person(_ email: String) -> UserProfile? {
        let key = email.lowercased()
        // You always see your own newest name and picture, straight away.
        if let me, me.email == key { return me }
        if let hit = people[key] { return hit }
        request(key)
        return nil
    }

    // People we still need, fetched 30 at a time a moment later.
    @ObservationIgnored private var wanted = Set<String>()
    @ObservationIgnored private var unknown = Set<String>()
    @ObservationIgnored private var fetchingPeople = false

    private func request(_ email: String) {
        guard email.contains("@"), !unknown.contains(email), !wanted.contains(email) else { return }
        wanted.insert(email)
        guard !fetchingPeople else { return }
        fetchingPeople = true
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(150))
            while !wanted.isEmpty {
                let batch = Array(wanted.prefix(30))
                wanted.subtract(batch)
                guard let docs = try? await FS.query("User", [.isIn("email", batch)], limit: 30) else { continue }
                var map = people
                for doc in docs {
                    let user = UserProfile(doc)
                    if !user.email.isEmpty { map[user.email] = user }
                }
                for email in batch where map[email] == nil { unknown.insert(email) }
                people = map
            }
            fetchingPeople = false
        }
    }

    // Someone's newest name (or what was saved with their post if we don't
    // know them yet).
    func name(_ email: String, _ fallback: String) -> String { person(email)?.displayName ?? fallback }

    // Live profiles: when anyone changes their name, picture or looks (here
    // or on the website), it shows everywhere within a few seconds, and who's
    // online stays current. Only changed profiles are read, so it stays cheap.
    @ObservationIgnored private var profilesSince = Date()
    @ObservationIgnored private var writingMe = 0
    // When you last changed your own profile from this phone.
    @ObservationIgnored private var lastMeStamp: Date?
    @ObservationIgnored private var syncing = false

    func syncProfiles(presence: Bool) async {
        guard me != nil, !syncing else { return }
        syncing = true
        defer { syncing = false }
        // Phones' clocks differ a little, so look back a couple of minutes.
        let since = Dates.iso(profilesSince.addingTimeInterval(-120))
        let started = Date()
        if let docs = try? await FS.query("User", [.after("updated_date", since)], orderBy: "updated_date", limit: 100) {
            merge(docs)
            profilesSince = started
        }
        if presence {
            let online = Dates.iso(Date().addingTimeInterval(-5 * 60))
            if let docs = try? await FS.query("User", [.after("last_seen", online)], orderBy: "last_seen", limit: 100) { merge(docs, presenceOnly: true) }
        }
    }

    // Fresh copies of people, applied only where something really changed
    // (so nothing redraws for no reason). For who's online, only a change
    // in online / idle / busy counts.
    private func merge(_ docs: [Doc], presenceOnly: Bool = false) {
        var map = people
        var changed = false
        for doc in docs {
            let user = UserProfile(doc)
            guard !user.email.isEmpty else { continue }
            if presenceOnly {
                guard user.email != me?.email else { continue }
                if let old = map[user.email], old.presenceNow == user.presenceNow { continue }
                map[user.email] = user
                changed = true
                continue
            }
            if user.email == me?.email {
                // A copy older than your last change here is skipped: a check
                // that set off just before you saved (e.g. claimed the daily
                // reward) would otherwise put the old coins back on screen.
                if let mine = lastMeStamp, let stamp = Dates.parse(doc.str("updated_date")), stamp < mine { continue }
                // Your own profile changed somewhere else (e.g. the website).
                if writingMe == 0, user != me {
                    me = user
                    map[user.email] = user
                    changed = true
                }
                continue
            }
            if map[user.email] != user {
                map[user.email] = user
                changed = true
            }
        }
        if changed { people = map }
    }

    // Look people up by name on the server (prefix search).
    func searchPeople(_ text: String) async -> [UserProfile] {
        let q = text.trimmingCharacters(in: .whitespaces)
        guard !q.isEmpty else { return [] }
        async let lower = try? FS.prefix("User", field: "search_name", q.lowercased(), limit: 20)
        async let exact = try? FS.prefix("User", field: "display_name", q, limit: 20)
        async let capital = try? FS.prefix("User", field: "display_name", q.prefix(1).uppercased() + q.dropFirst(), limit: 20)
        var found: [String: UserProfile] = [:]
        for doc in (await lower ?? []) + (await exact ?? []) + (await capital ?? []) {
            let u = UserProfile(doc)
            if !u.email.isEmpty { found[u.email] = u }
        }
        var map = people
        for (k, v) in found { map[k] = v }
        people = map
        return Array(found.values)
    }

    var accent: Accent { Accent(rawValue: me?.accent ?? "") ?? .rose }
    var colorScheme: ColorScheme? {
        switch me?.theme {
        case "dark": return .dark
        case "light": return .light
        default: return nil
        }
    }

    // Changes your profile at once and saves in the background; undone if saving fails.
    func updateMe(_ fields: Doc) async throws {
        guard let current = me else { return }
        var next = fields
        if let name = fields["display_name"] as? String { next["search_name"] = name.lowercased() }
        let stamp = FS.nowISO()
        next["updated_date"] = stamp
        let before = currentDoc(current)
        var merged = before
        for (k, v) in next { merged[k] = v }
        showMe(UserProfile(merged))
        let lastStamp = lastMeStamp
        lastMeStamp = Dates.parse(stamp)
        writingMe += 1
        defer { writingMe -= 1 }
        do {
            try await FS.update("User", current.id, next)
        } catch {
            // Take back only this change: anything else saved meanwhile stays.
            if let now = me {
                var doc = currentDoc(now)
                for k in next.keys { doc[k] = before[k] }
                showMe(UserProfile(doc))
            }
            lastMeStamp = lastStamp
            throw error
        }
    }

    // Adds coins, XP and the like with the database doing the sum, so two
    // rewards landing at the same moment can't cancel each other out.
    func addToMe(_ amounts: [String: Int], set extra: Doc = [:]) async throws {
        guard let current = me else { return }
        let stamp = FS.nowISO()
        var fields = extra
        fields["updated_date"] = stamp
        let before = currentDoc(current)
        var merged = before
        for (k, v) in extra { merged[k] = v }
        for (k, v) in amounts { merged[k] = ((before[k] as? Int) ?? 0) + v }
        showMe(UserProfile(merged))
        let lastStamp = lastMeStamp
        lastMeStamp = Dates.parse(stamp)
        writingMe += 1
        defer { writingMe -= 1 }
        do {
            try await FS.change("User", current.id, amounts.map { FS.Change.increment($0.key, $0.value) }, set: fields)
        } catch {
            if let now = me {
                var doc = currentDoc(now)
                for (k, v) in amounts { doc[k] = ((doc[k] as? Int) ?? 0) - v }
                for k in extra.keys { doc[k] = before[k] }
                showMe(UserProfile(doc))
            }
            lastMeStamp = lastStamp
            throw error
        }
    }

    // The daily reward. It's checked against the saved account (the copy on
    // screen can be a few seconds old, e.g. right after signing up) and the
    // coins are added by the database. nil = already collected today.
    func claimDaily() async throws -> Int? {
        guard let uid = me?.id, !uid.isEmpty else { throw APIError(message: "Please log in again.", status: 401) }
        if writingMe == 0, let doc = try await FS.get("User", uid) {
            let saved = UserProfile(doc)
            if saved.email == me?.email { showMe(saved) }
        }
        guard let current = me else { return nil }
        let today = DailyReward.todayKey()
        guard current.lastDailyClaim != today else { return nil }
        let day = current.lastDailyClaim == DailyReward.yesterdayKey() ? current.dailyStreak + 1 : 1
        let reward = DailyReward.amount(day)
        try await addToMe(["coins": reward, "xp": 10], set: ["last_daily_claim": today, "daily_streak": day])
        return reward
    }

    private func showMe(_ user: UserProfile) {
        me = user
        BunnyCatalog.shared.usePersonal(user.bunnyItemsJSON)
        people[user.email] = user
    }

    private func currentDoc(_ u: UserProfile) -> Doc {
        [
            "id": u.id, "email": u.email, "display_name": u.displayName, "profile_picture": u.picture,
            "banner_url": u.banner, "bio": u.bio, "role": u.role, "following": u.following,
            "saved_posts": u.savedPosts, "blocked": u.blocked, "xp": u.xp, "coins": u.coins, "last_seen": u.lastSeen,
            "accent": u.accent, "theme": u.theme, "last_daily_claim": u.lastDailyClaim, "daily_streak": u.dailyStreak,
            "created_date": u.joined, "saved_artworks": u.savedArtworks, "saved_reels": u.savedReels,
            "nitro_active": u.nitroActive, "nitro_until": u.nitroUntil, "name_style": u.nameStyle, "banner_color": u.bannerColor,
            "interests": u.interests, "pronouns": u.pronouns, "custom_status": u.status, "profile_color": u.profileColor,
            "bunny_picture": u.bunnyPicture, "bunny_items": u.bunnyItemsJSON, "artist_portfolio": u.artistPortfolio, "role_tag": u.roleTag,
            "profile_effect": u.profileEffect, "website": u.website, "websites": u.websites, "stickers": u.stickers, "my_gifs": u.myGifs,
            "accepted_chats": u.acceptedChats, "ignored": u.ignored, "presence": u.presence, "custom_status_until": u.statusUntil,
            "banned": u.banned, "ban_reason": u.banReason, "banned_until": u.bannedUntil,
            "muted_until_ms": u.mutedUntilMs, "mod_strikes": u.modStrikes,
            "invite_code": u.inviteCode, "invites_joined": u.invitesJoined,
            "effect_color": u.effectColor, "effect_amount": u.effectAmount, "name_color": u.nameColor,
            "avatar_frame": u.avatarFrame, "banner_pattern": u.bannerPattern,
            "accent_main": u.accentMain, "accent_sub": u.accentSub, "onboarding_completed": u.setupDone,
        ]
    }

    // Your own colours from Settings (main + sub tone), if you set them.
    var myColors: (main: UInt32, light: UInt32)? {
        guard let me, let main = SiteTheme.hex(me.accentMain) else { return nil }
        return (main, SiteTheme.hex(me.accentSub) ?? main)
    }

    // After the welcome setup: into the app through the same calm screen.
    func finishSetup() async {
        await enterGently { self.needsSetup = false }
    }

    // The setting-up screen fades in, the app switches behind it, and it
    // fades away once Home has loaded (never longer than a few seconds).
    private func enterGently(_ change: () -> Void) async {
        guard !settingUp else { change(); return }
        shellReady = false
        withAnimation(.easeInOut(duration: 0.3)) { settingUp = true }
        try? await Task.sleep(for: .milliseconds(320))
        var quiet = Transaction()
        quiet.disablesAnimations = true
        withTransaction(quiet) { change() }
        let started = Date()
        try? await Task.sleep(for: .milliseconds(900))
        while !shellReady && phase == .signedIn && !needsSetup && Date().timeIntervalSince(started) < 3.5 {
            try? await Task.sleep(for: .milliseconds(120))
        }
        withAnimation(.easeOut(duration: 0.45)) { settingUp = false }
    }

    func signOut() {
        guard !leaving else { return }
        Task { await leaveGently { self.auth.signOut() } }
    }

    // Logging out without a jolt: pop-ups and sheets slide away as usual, a
    // calm goodbye screen fades in, the account is cleared behind it, and it
    // fades out onto the login page. (It used to cut straight to the login
    // page while everything closed at once.)
    private func leaveGently(_ finish: (() -> Void)? = nil) async {
        leaving = true
        defer { leaving = false }
        // Sheets close with their own animation (a custom one made the
        // menu's exit jump now and then).
        showMenu = false
        showCreate = false
        withAnimation(.easeOut(duration: 0.25)) { showNotifications = false }
        // Let the "Log out?" question finish closing, then slide sheets down.
        try? await Task.sleep(for: .milliseconds(300))
        if closeSheets(animated: true) { try? await Task.sleep(for: .milliseconds(380)) }
        withAnimation(.easeInOut(duration: 0.35)) { goodbye = true }
        // Calls for this account stop ringing this phone.
        let forgetting = Task { await IncomingCalls.shared.forget() }
        try? await Task.sleep(for: .milliseconds(420))
        await forgetting.value
        finish?()
        resetForNextAccount()
        var quiet = Transaction()
        quiet.disablesAnimations = true
        withTransaction(quiet) { phase = .signedOut }
        try? await Task.sleep(for: .milliseconds(200))
        withAnimation(.easeOut(duration: 0.45)) { goodbye = false }
    }

    // Closes whatever UIKit is showing on top (sheets, full-screen pages).
    // Says whether anything was open.
    @discardableResult
    private func closeSheets(animated: Bool) -> Bool {
        var any = false
        for scene in UIApplication.shared.connectedScenes {
            for window in (scene as? UIWindowScene)?.windows ?? [] {
                guard let root = window.rootViewController, root.presentedViewController != nil else { continue }
                any = true
                root.dismiss(animated: animated)
            }
        }
        return any
    }

    // Everything tied to the account that just left: close every page and
    // pop-up, and forget what this phone remembered for them, so the next
    // account starts fresh.
    static let signingOut = Notification.Name("sugerly.signingOut")

    private func resetForNextAccount() {
        NotificationCenter.default.post(name: Self.signingOut, object: nil)
        me = nil
        needsSetup = false
        lastMeStamp = nil
        people = [:]
        wanted = []
        unknown = []
        toast = nil
        showNotifications = false
        showMenu = false
        showCreate = false
        tabRequest = nil
        soundRequest = nil
        Drafts.owner = "guest"
        let defaults = UserDefaults.standard
        for key in ["sugerly.closedDMs", "sugerly.storiesSeen", "sugerly.recentSearches", "sugerly.reelbrain.v1",
                    "sugerly.name", "sugerly.chat.section", "sugerly.dismissedAnnouncement"] {
            defaults.removeObject(forKey: key)
        }
        for key in defaults.dictionaryRepresentation().keys where key.hasPrefix("sugerly.alerts.since.") {
            defaults.removeObject(forKey: key)
        }
        WidgetBridge.clear()
        Alerts.shared.setBadge(0)
        // Anything still open closes at once (it's behind the goodbye screen).
        closeSheets(animated: false)
    }

    // Same as the website (src/lib/safety.js): checks the password (which also
    // makes the sign-in fresh, as Firebase requires for deleting), deletes what
    // you created, then the account itself. Other people's messages stay.
    func deleteAccount(password: String) async throws {
        guard let me else { throw APIError(message: "Please log in again.") }
        let email = me.email
        try await auth.signIn(email: email, password: password)

        func rows(_ collection: String, _ filters: [FS.Filter]) async -> [Doc] {
            (try? await FS.query(collection, filters, limit: 5000, includeNSFW: true)) ?? []
        }
        func wipe(_ collection: String, _ docs: [Doc]) async {
            let ids = docs.map { $0.str("id") }.filter { !$0.isEmpty }
            await withTaskGroup(of: Void.self) { group in
                for (i, id) in ids.enumerated() {
                    if i >= 16 { _ = await group.next() }   // a few at a time
                    group.addTask { try? await FS.delete(collection, id) }
                }
            }
        }
        for collection in ["CommunityPost", "MusicReview", "Reel", "CommunityComment", "Comment", "ChannelMessage", "ServerMember"] {
            await wipe(collection, await rows(collection, [.equals("user_email", email)]))
        }
        await wipe("Artwork", await rows("Artwork", [.equals("created_by", email)]))
        await wipe("Commission", await rows("Commission", [.equals("artist_email", email)]))
        await wipe("CommunityComment", await rows("CommunityComment", [.equals("post_id", "profile_\(email)")]))
        // Auth deletion triggers server-side DM cleanup and notices for the other members.
        await wipe("Friendship", await rows("Friendship", [.equals("requester_email", email)]))
        await wipe("Friendship", await rows("Friendship", [.equals("receiver_email", email)]))
        await wipe("Notification", await rows("Notification", [.equals("to_email", email)]))
        await wipe("SupportMessage", await rows("SupportMessage", [.equals("ticket_id", email.lowercased())]))
        try? await FS.delete("SupportTicket", email.lowercased())
        for server in await rows("Community", [.contains("member_emails", email)]) {
            let id = server.str("id")
            if server.str("owner_email") == email {
                try? await FS.delete("Community", id)
            } else {
                try? await FS.change("Community", id, [.remove("member_emails", email)], set: ["updated_date": FS.nowISO()])
            }
        }
        try? await FS.delete("PayoutInfo", me.id)
        try? await FS.delete("PushToken", me.email)
        try? await FS.delete("User", me.id)

        try await auth.deleteAccount()
        await leaveGently()
    }
}

struct Toast: Identifiable, Equatable {
    let id = UUID()
    var text: String
    var icon: String
    var error: Bool
}

// What you deleted while the app is open. Pages keep their own copy of what
// they loaded, so each one drops these straight away instead of showing a
// deleted drawing, post or reel until the app restarts.
@MainActor
@Observable
final class Removed {
    static let shared = Removed()
    private(set) var ids: Set<String> = []
    func add(_ id: String) { ids.insert(id) }
}

extension View {
    // Takes anything you just deleted out of a page's own list.
    func dropRemoved<T: Identifiable>(_ list: Binding<[T]>) -> some View where T.ID == String {
        onChange(of: Removed.shared.ids, initial: true) { _, gone in
            guard !gone.isEmpty, list.wrappedValue.contains(where: { gone.contains($0.id) }) else { return }
            withMotion(Motion.standard) { list.wrappedValue.removeAll { gone.contains($0.id) } }
        }
        .onChange(of: list.wrappedValue.map(\.id)) { _, _ in
            let gone = Removed.shared.ids
            if list.wrappedValue.contains(where: { gone.contains($0.id) }) {
                list.wrappedValue.removeAll { gone.contains($0.id) }
            }
        }
    }
}
