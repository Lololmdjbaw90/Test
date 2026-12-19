//! Made-up sample data for previews (launch with `--preview <page>`): every
//! screen can be shown without signing in or touching the real database.
use crate::catalog::Page;
use serde_json::{json, Value};

pub const ME: &str = "mimi@example.com";

pub fn page(name: &str) -> Option<Page> {
    Some(match name {
        "home" => Page::Home,
        "community" => Page::Community,
        "art" => Page::Art,
        "reels" => Page::Reels,
        "chat" => Page::Chat,
        "thread" => Page::Thread,
        "music" => Page::Music,
        "shops" => Page::Shops,
        "orders" => Page::Orders,
        "settings" => Page::Settings,
        _ => return None,
    })
}

pub fn profile() -> Value {
    json!({"id":"demo","email":ME,"display_name":"Mimi","xp":548,"role":"user",
           "following":["bun@example.com"],"blocked":[],"accepted_chats":[]})
}

/// The other person in the sample chat: follows back, so it's an open chat.
pub fn peer() -> Value {
    json!({"email":"bun@example.com","display_name":"Bun","following":[ME]})
}

fn dm(id: &str, from: &str, name: &str, words: &str, at: &str, read: bool) -> Value {
    let conv = crate::chat::dm_id(ME, "bun@example.com");
    json!({"id":id,"conversation_id":conv,"conversation_type":"dm","content":words,
           "user_email":from,"user_display_name":name,"member_emails":[ME,"bun@example.com"],
           "read_by": if read { json!([from, ME]) } else { json!([from]) },"created_date":at})
}

pub fn items(page: Page) -> Vec<Value> {
    match page {
        Page::Home | Page::Community => vec![
            json!({"id":"p1","title":"First sketch of the day","content":"Trying soft pastel shading on Mimi's ears.","user_display_name":"Bun","like_count":12}),
            json!({"id":"p2","title":"Colour palette help?","content":"Pink and mint or pink and lavender?","user_display_name":"Lumi","like_count":8}),
            json!({"id":"p3","title":"Weekly challenge: bunnies in hats","content":"Post yours by Sunday!","user_display_name":"Sugerly","like_count":30}),
        ],
        Page::Art => vec![
            json!({"id":"a1","title":"Strawberry bunny","description":"Digital, 2 hours","artist_display_name":"Bun","tags":["bunny","pink"]}),
            json!({"id":"a2","title":"Night garden","description":"Watercolour","artist_display_name":"Lumi","tags":["flowers"]}),
        ],
        Page::Reels => vec![
            json!({"id":"r1","caption":"Speedpaint: Mimi in a beret","user_display_name":"Bun","kind":"video"}),
            json!({"id":"r2","caption":"My desk setup","user_display_name":"Lumi","kind":"photos"}),
        ],
        Page::Music => vec![
            json!({"id":"m1","title":"Cotton Candy Sky","artist_display_name":"Lumi","genre":"Lo-fi"}),
            json!({"id":"m2","title":"Bunny Hop","artist_display_name":"Bun","genre":"Pop"}),
        ],
        Page::Shops => vec![
            json!({"id":"s1","title":"Chibi portraits","artist_display_name":"Bun","is_open":true,"currency":"eur",
                   "tiers":[{"price":15.0},{"price":30.0}],"rating_sum":19.0,"rating_count":4,"description":"Cute chibi of you or your OC."}),
            json!({"id":"s2","title":"Full illustrations","artist_display_name":"Lumi","is_open":false,"currency":"eur",
                   "tiers":[{"price":80.0}],"rating_sum":10.0,"rating_count":2,"description":"Detailed scenes with background."}),
        ],
        Page::Orders => vec![
            json!({"id":"o1","commission_title":"Chibi portrait","artist_display_name":"Bun","status":"delivered","buyer_email":ME}),
            json!({"id":"o2","commission_title":"Sticker pack","artist_display_name":"Lumi","status":"in_progress","buyer_email":ME}),
        ],
        Page::Chat | Page::Thread => vec![
            dm(
                "d1",
                "bun@example.com",
                "Bun",
                "Hi Mimi! Loved your new drawing 🐰",
                "2026-12-19T09:00:00.000Z",
                true,
            ),
            dm(
                "d2",
                ME,
                "Mimi",
                "Thank you!! It took forever 😅",
                "2026-12-19T09:01:00.000Z",
                true,
            ),
            dm(
                "d3",
                "bun@example.com",
                "Bun",
                "Want to do the hat challenge together?",
                "2026-12-19T09:02:00.000Z",
                false,
            ),
        ],
        Page::Settings => vec![],
    }
}

#[test]
fn every_screen_has_sample_data() {
    for name in [
        "home",
        "community",
        "art",
        "reels",
        "chat",
        "thread",
        "music",
        "shops",
        "orders",
    ] {
        assert!(!items(page(name).unwrap()).is_empty(), "{name}");
    }
    let chats = crate::chat::conversations(&items(Page::Chat), ME);
    assert_eq!((chats.len(), chats[0].unread), (1, 1));
    let rule = crate::chat::dm_state(&profile(), &peer(), &items(Page::Thread));
    assert!(rule.can_send());
}
