//! Direct messages: grouping into conversations, who may write, and the
//! records the app reads and writes. Same fields as the Swift app.
use crate::catalog::{strings, text};
use serde_json::{json, Map, Value};

#[derive(Debug, Clone, PartialEq)]
pub struct Conversation {
    pub id: String,
    pub members: Vec<String>,
    pub is_group: bool,
    pub group_name: String,
    /// Index of the newest message in the slice it was built from.
    pub last: usize,
    pub unread: usize,
}

impl Conversation {
    pub fn others<'a>(&'a self, me: &str) -> impl Iterator<Item = &'a str> {
        let me = me.to_lowercase();
        self.members
            .iter()
            .map(String::as_str)
            .filter(move |m| !m.eq_ignore_ascii_case(&me))
    }

    /// The other person in a one-to-one chat.
    pub fn peer(&self, me: &str) -> Option<&str> {
        if self.is_group {
            return None;
        }
        self.others(me).next()
    }

    /// Group name, else the other person's name from their newest message,
    /// else the part of their email before the @.
    pub fn title(&self, messages: &[Value], me: &str) -> String {
        if self.is_group && !self.group_name.is_empty() {
            return self.group_name.clone();
        }
        let named = messages.iter().rev().find_map(|m| {
            let from = text(m, "user_email");
            let name = text(m, "user_display_name");
            (text(m, "conversation_id") == self.id
                && !from.eq_ignore_ascii_case(me)
                && !name.is_empty())
            .then(|| name.to_string())
        });
        named.unwrap_or_else(|| {
            let others: Vec<_> = self
                .others(me)
                .map(|e| e.split('@').next().unwrap_or(e).to_string())
                .collect();
            if others.is_empty() {
                "Just you".into()
            } else {
                others.join(", ")
            }
        })
    }
}

/// Same id the website and the Swift app use for a one-to-one chat.
pub fn dm_id(a: &str, b: &str) -> String {
    let mut pair = [a.to_lowercase(), b.to_lowercase()];
    pair.sort();
    pair.join("__dm__")
}

/// Text shown for a message in a list or bubble.
pub fn preview(m: &Value) -> String {
    let words = text(m, "content").trim();
    if text(m, "type") == "call" {
        return "Call".into();
    }
    if !words.is_empty() {
        return words.to_string();
    }
    if !text(m, "audio_url").is_empty() {
        "Voice message".into()
    } else if !text(m, "video_url").is_empty() {
        "Video".into()
    } else if !text(m, "image_url").is_empty() {
        "Photo".into()
    } else {
        "Message".into()
    }
}

/// Group messages (any order) into conversations, newest first.
pub fn conversations(messages: &[Value], me: &str) -> Vec<Conversation> {
    let mut out: Vec<Conversation> = Vec::new();
    for (i, m) in messages.iter().enumerate() {
        let id = text(m, "conversation_id");
        if id.is_empty() {
            continue;
        }
        let mine = text(m, "user_email").eq_ignore_ascii_case(me);
        let unread = !mine
            && text(m, "type") != "call"
            && !strings(m, "read_by").any(|r| r.eq_ignore_ascii_case(me));
        let newer =
            |c: &Conversation| text(m, "created_date") >= text(&messages[c.last], "created_date");
        match out.iter_mut().find(|c| c.id == id) {
            Some(c) => {
                if newer(c) {
                    c.last = i;
                }
                c.unread += unread as usize;
            }
            None => out.push(Conversation {
                id: id.to_string(),
                members: strings(m, "member_emails").map(str::to_lowercase).collect(),
                is_group: text(m, "conversation_type") == "group",
                group_name: text(m, "group_name").to_string(),
                last: i,
                unread: unread as usize,
            }),
        }
    }
    out.sort_by(|a, b| {
        text(&messages[b.last], "created_date").cmp(text(&messages[a.last], "created_date"))
    });
    out
}

/// Messages of one conversation, oldest first.
pub fn thread(messages: &[Value], conversation: &str, me: &str) -> Vec<Value> {
    let mut rows: Vec<Value> = messages
        .iter()
        .filter(|m| {
            text(m, "conversation_id") == conversation
                && strings(m, "member_emails").any(|e| e.eq_ignore_ascii_case(me))
        })
        .cloned()
        .collect();
    rows.sort_by(|a, b| text(a, "created_date").cmp(text(b, "created_date")));
    rows
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DmState {
    Open,
    New,
    RequestSent,
    RequestReceived,
    Blocked,
    BlockedMe,
}

impl DmState {
    pub fn can_send(self) -> bool {
        matches!(self, Self::Open | Self::New | Self::RequestReceived)
    }
    pub fn notice(self) -> &'static str {
        match self {
            Self::Open => "",
            Self::New => "Your first message is sent as a request.",
            Self::RequestSent => "Request sent. You can write again once they reply.",
            Self::RequestReceived => "Replying accepts this message request.",
            Self::Blocked => "You blocked this person.",
            Self::BlockedMe => "You can't message this person.",
        }
    }
}

fn lower_list(profile: &Value, key: &str) -> Vec<String> {
    strings(profile, key).map(str::to_lowercase).collect()
}

/// Who may write in a one-to-one chat (same rules as DMRules.swift):
/// friends always; anyone else gets one message as a request until the
/// other person replies or accepts; blocking stops both ways.
pub fn dm_state(me: &Value, peer: &Value, thread: &[Value]) -> DmState {
    let my_email = text(me, "email").to_lowercase();
    let other = text(peer, "email").to_lowercase();
    if other.is_empty() || other == my_email {
        return DmState::Open;
    }
    if lower_list(me, "blocked").contains(&other) {
        return DmState::Blocked;
    }
    if lower_list(peer, "blocked").contains(&my_email) {
        return DmState::BlockedMe;
    }
    let friends = lower_list(me, "following").contains(&other)
        && lower_list(peer, "following").contains(&my_email);
    let accepted = lower_list(me, "accepted_chats").contains(&other)
        || lower_list(peer, "accepted_chats").contains(&my_email);
    if friends || accepted {
        return DmState::Open;
    }
    let wrote = |who: &str| {
        thread
            .iter()
            .any(|m| text(m, "user_email").eq_ignore_ascii_case(who) && text(m, "type") != "call")
    };
    match (wrote(&other), wrote(&my_email)) {
        (true, true) => DmState::Open,
        (true, false) => DmState::RequestReceived,
        (false, true) => DmState::RequestSent,
        (false, false) => DmState::New,
    }
}

/// A new text message, as plain JSON (see `encode` for Firestore).
pub fn new_message(c: &Conversation, me: &Value, words: &str, now: &str) -> Option<Value> {
    let words = words.trim();
    let email = text(me, "email").to_lowercase();
    if words.is_empty() || email.is_empty() || words.chars().count() > 4000 {
        return None;
    }
    let name = text(me, "display_name");
    let name = if name.is_empty() {
        email.split('@').next().unwrap_or("")
    } else {
        name
    };
    Some(json!({
        "conversation_id": c.id,
        "conversation_type": if c.is_group { "group" } else { "dm" },
        "group_name": if c.is_group { c.group_name.as_str() } else { "" },
        "content": words,
        "image_url": "",
        "user_email": email,
        "user_display_name": name,
        "user_profile_picture": text(me, "profile_picture"),
        "member_emails": c.members,
        "read_by": [email],
        "reactions": {},
        "is_edited": false,
        "created_by": email,
        "created_date": now,
        "updated_date": now,
    }))
}

/// Plain JSON -> Firestore REST value.
pub fn encode(v: &Value) -> Value {
    match v {
        Value::Null => json!({"nullValue": null}),
        Value::Bool(b) => json!({"booleanValue": b}),
        Value::Number(n) if n.is_i64() => json!({"integerValue": n.to_string()}),
        Value::Number(n) => json!({"doubleValue": n.as_f64()}),
        Value::String(s) => json!({"stringValue": s}),
        Value::Array(a) => {
            json!({"arrayValue": {"values": a.iter().map(encode).collect::<Vec<_>>()}})
        }
        Value::Object(o) => json!({"mapValue": {"fields": encode_fields(o)}}),
    }
}
pub fn encode_fields(o: &Map<String, Value>) -> Value {
    Value::Object(o.iter().map(|(k, v)| (k.clone(), encode(v))).collect())
}

/// Messages of one conversation that include me (the rules require both).
pub fn thread_query(conversation: &str, me: &str) -> Value {
    json!({"structuredQuery":{
        "from":[{"collectionId":"DirectMessage"}],
        "where":{"compositeFilter":{"op":"AND","filters":[
            {"fieldFilter":{"field":{"fieldPath":"conversation_id"},"op":"EQUAL","value":{"stringValue":conversation}}},
            {"fieldFilter":{"field":{"fieldPath":"member_emails"},"op":"ARRAY_CONTAINS","value":{"stringValue":me}}}
        ]}},
        "orderBy":[{"field":{"fieldPath":"created_date"},"direction":"DESCENDING"}],
        "limit":50
    }})
}

/// Look a person up by email (for the request / block rules).
pub fn person_query(email: &str) -> Value {
    json!({"structuredQuery":{
        "from":[{"collectionId":"User"}],
        "where":{"fieldFilter":{"field":{"fieldPath":"email"},"op":"EQUAL","value":{"stringValue":email}}},
        "limit":1
    }})
}

/// UTC time as ISO 8601 with milliseconds, like the Swift app's FS.nowISO().
pub fn iso(unix_ms: u64) -> String {
    let secs = unix_ms / 1000;
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + (month <= 2) as i64;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rem / 3600,
        rem / 60 % 60,
        rem % 60,
        unix_ms % 1000
    )
}

pub fn now_iso() -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    iso(ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(conv: &str, from: &str, at: &str, read: &[&str]) -> Value {
        json!({"conversation_id":conv,"user_email":from,"created_date":at,
               "member_emails":["a@x","b@x"],"read_by":read,"content":format!("hi from {from}"),
               "user_display_name": from.to_uppercase()})
    }

    #[test]
    fn groups_newest_first_and_counts_unread() {
        let list = [
            msg("c1", "b@x", "2026-01-01", &[]),
            msg("c2", "a@x", "2026-01-03", &["a@x"]),
            msg("c1", "B@X", "2026-01-02", &["A@X"]),
            json!({"conversation_id":"c1","user_email":"b@x","type":"call","created_date":"2026-01-01"}),
        ];
        let convs = conversations(&list, "a@x");
        assert_eq!(convs.len(), 2);
        assert_eq!(convs[0].id, "c2");
        assert_eq!(convs[1].last, 2);
        assert_eq!(convs[1].unread, 1);
        assert_eq!(convs[0].unread, 0);
        assert_eq!(convs[1].title(&list, "a@x"), "B@X");
        assert_eq!(convs[1].peer("a@x"), Some("b@x"));
        let t = thread(&list, "c1", "a@x");
        assert_eq!(text(&t[0], "created_date"), "2026-01-01");
        assert!(thread(&list, "c1", "z@x").is_empty());
    }

    #[test]
    fn titles_fall_back_to_email() {
        let c = Conversation {
            id: "x".into(),
            members: vec!["me@x".into(), "mimi@sugar.app".into()],
            is_group: false,
            group_name: String::new(),
            last: 0,
            unread: 0,
        };
        assert_eq!(c.title(&[], "me@x"), "mimi");
        assert_eq!(dm_id("B@x", "a@x"), "a@x__dm__b@x");
    }

    #[test]
    fn request_and_block_rules() {
        let me = json!({"email":"a@x","following":["b@x"]});
        let peer = json!({"email":"b@x"});
        let mine = msg("c", "a@x", "1", &[]);
        let theirs = msg("c", "b@x", "2", &[]);
        assert_eq!(dm_state(&me, &peer, &[]), DmState::New);
        assert_eq!(dm_state(&me, &peer, &[mine.clone()]), DmState::RequestSent);
        assert!(!DmState::RequestSent.can_send());
        assert_eq!(
            dm_state(&me, &peer, &[theirs.clone()]),
            DmState::RequestReceived
        );
        assert_eq!(dm_state(&me, &peer, &[mine, theirs]), DmState::Open);
        let friend = json!({"email":"b@x","following":["A@X"]});
        assert_eq!(dm_state(&me, &friend, &[]), DmState::Open);
        let blocker = json!({"email":"b@x","following":["a@x"],"blocked":["a@x"]});
        assert_eq!(dm_state(&me, &blocker, &[]), DmState::BlockedMe);
        let me_blocking = json!({"email":"a@x","blocked":["B@x"]});
        assert_eq!(dm_state(&me_blocking, &friend, &[]), DmState::Blocked);
        let accepted = json!({"email":"b@x","accepted_chats":["a@x"]});
        assert_eq!(dm_state(&me, &accepted, &[]), DmState::Open);
    }

    #[test]
    fn new_messages_and_encoding() {
        let c = Conversation {
            id: "a@x__dm__b@x".into(),
            members: vec!["a@x".into(), "b@x".into()],
            is_group: false,
            group_name: String::new(),
            last: 0,
            unread: 0,
        };
        let me = json!({"email":"A@x"});
        assert!(new_message(&c, &me, "   ", "t").is_none());
        let m = new_message(&c, &me, " ciao ", "2026-12-19T09:00:00.000Z").unwrap();
        assert_eq!(m["content"], "ciao");
        assert_eq!(m["user_display_name"], "a");
        assert_eq!(m["read_by"], json!(["a@x"]));
        let enc = encode_fields(m.as_object().unwrap());
        assert_eq!(enc["is_edited"], json!({"booleanValue": false}));
        assert_eq!(
            enc["member_emails"]["arrayValue"]["values"][1],
            json!({"stringValue":"b@x"})
        );
        assert_eq!(enc["reactions"], json!({"mapValue":{"fields":{}}}));
        assert_eq!(encode(&json!(3)), json!({"integerValue":"3"}));
        // Round trip through the reader used for every page.
        let back =
            crate::catalog::fields(&json!({"name":"p/DirectMessage/abc","fields":enc})).unwrap();
        assert_eq!(back["content"], "ciao");
        assert_eq!(back["id"], "abc");
    }

    #[test]
    fn iso_dates() {
        assert_eq!(iso(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso(1_797_672_794_123), "2026-12-19T09:33:14.123Z");
        assert_eq!(iso(951_782_400_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(preview(&json!({"image_url":"https://x"})), "Photo");
    }
}
