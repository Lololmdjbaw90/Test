//! Staying signed in: the refresh token lives in the Keychain (see
//! keychain.rs) and buys a fresh ID token when the old one runs out.
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct Tokens {
    pub id_token: String,
    pub refresh: String,
    pub uid: String,
    /// Seconds the ID token is good for, minus a safety margin.
    pub lifetime: f64,
}

/// Same margin as the Swift app: refresh two minutes before expiry.
const MARGIN: f64 = 120.;

fn pick<'a>(v: &'a Value, keys: [&str; 2]) -> &'a str {
    keys.iter()
        .find_map(|k| v[*k].as_str().filter(|s| !s.is_empty()))
        .unwrap_or("")
}

/// Reads both the sign-in answer (idToken, refreshToken, localId,
/// expiresIn) and the securetoken answer (id_token, refresh_token,
/// user_id, expires_in).
pub fn parse(v: &Value) -> Option<Tokens> {
    let id_token = pick(v, ["idToken", "id_token"]);
    let refresh = pick(v, ["refreshToken", "refresh_token"]);
    let uid = pick(v, ["localId", "user_id"]);
    if id_token.is_empty() || refresh.is_empty() || uid.is_empty() || uid.contains('/') {
        return None;
    }
    let secs = pick(v, ["expiresIn", "expires_in"])
        .parse::<f64>()
        .ok()
        .filter(|s| s.is_finite() && *s > 0.)
        .unwrap_or(3600.);
    Some(Tokens {
        id_token: id_token.into(),
        refresh: refresh.into(),
        uid: uid.into(),
        lifetime: (secs - MARGIN).max(0.),
    })
}

pub fn refresh_body(refresh: &str) -> Value {
    serde_json::json!({"grant_type": "refresh_token", "refresh_token": refresh})
}

#[test]
fn both_token_shapes() {
    use serde_json::json;
    let a =
        parse(&json!({"idToken":"i","refreshToken":"r","localId":"u","expiresIn":"3600"})).unwrap();
    assert_eq!(a.lifetime, 3480.);
    let b = parse(&json!({"id_token":"i","refresh_token":"r","user_id":"u","expires_in":"nope"}))
        .unwrap();
    assert_eq!((b.uid.as_str(), b.lifetime), ("u", 3480.));
    assert!(parse(&json!({"idToken":"i","refreshToken":"r","localId":"../x"})).is_none());
    assert!(parse(&json!({"idToken":"i","localId":"u"})).is_none());
    assert_eq!(refresh_body("r")["grant_type"], "refresh_token");
}
