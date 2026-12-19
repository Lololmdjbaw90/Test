use crate::orders::{sugar_shop_before, sugar_shop_matches, Listing};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Home,
    Community,
    Art,
    Reels,
    Chat,
    Music,
    Shops,
    Settings,
    Orders,
    /// One open conversation; loaded with chat::thread_query.
    Thread,
}
pub const TABS: [Page; 5] = [
    Page::Home,
    Page::Community,
    Page::Art,
    Page::Reels,
    Page::Chat,
];

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Community => "Community",
            Self::Art => "Fan Art",
            Self::Reels => "Reels",
            Self::Chat => "Chat",
            Self::Music => "Music",
            Self::Shops => "Commissions",
            Self::Settings => "Settings",
            Self::Orders => "My orders",
            Self::Thread => "Chat",
        }
    }
    pub fn query(self, email: &str) -> Option<Value> {
        let collection = match self {
            Self::Home | Self::Community => "CommunityPost",
            Self::Art => "Artwork",
            Self::Reels => "Reel",
            Self::Chat => "DirectMessage",
            Self::Music => "MusicReview",
            Self::Shops => "Commission",
            Self::Orders => "CommissionOrder",
            Self::Settings | Self::Thread => return None,
        };
        let limit = if self == Self::Chat { 150 } else { 25 };
        let mut q = json!({"from":[{"collectionId":collection}],"limit":limit,"orderBy":[{"field":{"fieldPath":"created_date"},"direction":"DESCENDING"}]});
        if matches!(self, Self::Chat | Self::Orders) {
            if email.is_empty() {
                return None;
            }
            let (field, op) = if self == Self::Chat {
                ("member_emails", "ARRAY_CONTAINS")
            } else {
                ("buyer_email", "EQUAL")
            };
            q["where"] = json!({"fieldFilter":{"field":{"fieldPath":field},"op":op,"value":{"stringValue":email}}});
        }
        Some(json!({"structuredQuery":q}))
    }
}

fn unpack(value: &Value) -> Value {
    if let Some(fields) = value.pointer("/mapValue/fields").and_then(Value::as_object) {
        return unpack_fields(fields);
    }
    if let Some(arr) = value
        .pointer("/arrayValue/values")
        .and_then(Value::as_array)
    {
        return Value::Array(arr.iter().map(unpack).collect());
    }
    if let Some(i) = value["integerValue"]
        .as_str()
        .and_then(|v| v.parse::<i64>().ok())
    {
        return i.into();
    }
    [
        "doubleValue",
        "stringValue",
        "booleanValue",
        "timestampValue",
    ]
    .iter()
    .find_map(|k| value.get(k).cloned())
    .unwrap_or_default()
}
fn unpack_fields(fields: &serde_json::Map<String, Value>) -> Value {
    Value::Object(fields.iter().map(|(k, v)| (k.clone(), unpack(v))).collect())
}
/// A Firestore document as plain JSON, with its id under "id" like the Swift app.
pub fn fields(doc: &Value) -> Option<Value> {
    let mut v = doc["fields"].as_object().map(unpack_fields)?;
    if let Some(id) = doc["name"].as_str().and_then(|n| n.rsplit('/').next()) {
        v["id"] = id.into();
    }
    Some(v)
}
pub fn text<'a>(item: &'a Value, key: &str) -> &'a str {
    item[key].as_str().unwrap_or("")
}
pub fn strings<'a>(item: &'a Value, key: &str) -> impl Iterator<Item = &'a str> {
    item[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}
pub fn allowed_media(url: &str) -> bool {
    let Some(host) = url
        .strip_prefix("https://")
        .and_then(|v| v.split('/').next())
    else {
        return false;
    };
    matches!(
        host,
        "firebasestorage.googleapis.com"
            | "storage.googleapis.com"
            | "umikoworks-86333.firebasestorage.app"
    )
}
pub fn listing(v: &Value) -> Listing {
    let price = v["tiers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t["price"].as_f64())
        .filter(|p| *p >= 0.)
        .reduce(f64::min)
        .unwrap_or(f64::NAN);
    Listing {
        open: v["is_open"]
            .as_bool()
            .unwrap_or(text(v, "status") == "open"),
        price,
        rating_sum: v["rating_sum"].as_f64().unwrap_or(0.),
        reviews: v["rating_count"].as_i64().unwrap_or(0) as isize,
    }
}

pub fn results(page: Page, response: &Value, profile: &Value, email: &str) -> Vec<Value> {
    let hidden: std::collections::HashSet<_> = strings(profile, "blocked")
        .chain(strings(profile, "ignored"))
        .map(str::to_lowercase)
        .collect();
    let mut items: Vec<_> = response
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| fields(&row["document"]))
        .filter(|v| {
            if ["user_email", "artist_email"]
                .iter()
                .any(|key| hidden.contains(&text(v, key).to_lowercase()))
                || v["deleted"] == true
                || v["is_deleted"] == true
            {
                return false;
            }
            match page {
                Page::Chat => {
                    !email.is_empty()
                        && strings(v, "member_emails").any(|x| x.eq_ignore_ascii_case(email))
                }
                Page::Orders => {
                    !email.is_empty() && text(v, "buyer_email").eq_ignore_ascii_case(email)
                }
                Page::Music => allowed_media(text(v, "music_url")),
                _ => true,
            }
        })
        .collect();
    if page == Page::Home {
        items.sort_by_cached_key(|v| {
            std::cmp::Reverse(crate::feed::sugar_home_score(
                v["like_count"]
                    .as_i64()
                    .unwrap_or_else(|| strings(v, "likes").count() as i64) as isize,
                !text(v, "image_url").is_empty(),
            ))
        });
        items.truncate(6);
    }
    items
}
pub fn visible(items: &[Value], page: Page, filter: u8, search: &str) -> Vec<usize> {
    let query = search.to_lowercase();
    let mut rows: Vec<_> = items
        .iter()
        .enumerate()
        .filter(|(_, v)| {
            let matches = query.split_whitespace().all(|term| {
                [
                    "title",
                    "description",
                    "artist_display_name",
                    "user_display_name",
                    "mood",
                    "genre",
                    "caption",
                    "content",
                ]
                .iter()
                .any(|k| text(v, k).to_lowercase().contains(term))
                    || strings(v, "tags").any(|tag| tag.to_lowercase().contains(term))
            });
            matches && (page != Page::Shops || sugar_shop_matches(listing(v), filter))
        })
        .map(|(i, _)| i)
        .collect();
    if page == Page::Shops {
        rows.sort_by(|&a, &b| {
            let (a, b) = (listing(&items[a]), listing(&items[b]));
            sugar_shop_before(b, a, filter == 3).cmp(&sugar_shop_before(a, b, filter == 3))
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_queries_are_scoped() {
        assert!(Page::Chat.query("").is_none());
        for page in [Page::Chat, Page::Orders] {
            assert_eq!(
                page.query("a@b").unwrap()["structuredQuery"]["where"]["fieldFilter"]["value"]
                    ["stringValue"],
                "a@b"
            );
            assert!(results(
                page,
                &json!([{"document":{"fields":{"title":{"stringValue":"oops"}}}}]),
                &Value::Null,
                "a@b"
            )
            .is_empty());
        }
    }
    #[test]
    fn hidden_creators_and_nested_fields() {
        let row = json!({"document":{"fields":{"user_email":{"stringValue":"A@B"},"tiers":{"arrayValue":{"values":[{"mapValue":{"fields":{"price":{"integerValue":"42"}}}}]}}}}});
        let response = json!([row,{"readTime":"today"}]);
        assert!(results(Page::Art, &response, &json!({"blocked":["a@b"]}), "").is_empty());
        assert_eq!(
            listing(&results(Page::Shops, &response, &Value::Null, "")[0]).price,
            42.
        );
    }
    #[test]
    fn search_and_media() {
        assert_eq!(
            visible(
                &[json!({"title":"Sunset","tags":["BASS"]})],
                Page::Music,
                0,
                "sun bass"
            ),
            vec![0]
        );
        assert!(!allowed_media(
            "https://storage.googleapis.com.example.org/test"
        ));
        assert!(allowed_media(
            "https://firebasestorage.googleapis.com/v0/b/x"
        ));
    }
}
