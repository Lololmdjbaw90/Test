#[derive(Default, Clone, Copy)]
pub struct ReelSignals {
    now: f64,
    created: f64,
    likes: f64,
    views: f64,
    rank: f64,
    topics: f64,
    similarity: f64,
    author: f64,
    last_seen: f64,
    following: bool,
    own: bool,
}

/// Inputs for missing timestamps and server rank are NaN. Random exploration
/// is added by the caller so ranking at a fixed time is reproducible.
pub fn sugar_reel_score(r: ReelSignals) -> f64 {
    let hours = ((r.now - r.created) / 3600.).max(0.);
    let likes = r.likes.max(0.);
    let views = r.views.max(0.);
    let mut score = (likes * 4. + views).ln_1p() * 0.55 + (likes + 1.) / (views + 4.) * 2.5;
    if r.rank.is_finite() && r.created.is_finite() {
        score += (r.rank - (r.created - 1.7e9) / 45000.).max(0.) * 0.45;
    }
    score += 4. / (hours + 2.).powf(0.4);
    if hours < 6. {
        score += 2.5 * (1. - hours / 6.);
    }
    score += (r.topics / 2.).tanh() * 2.6 + r.similarity * 3.2 + (r.author / 2.).tanh() * 2.2;
    if r.following {
        score += 1.1;
    }
    if r.own && hours > 1. {
        score -= 3.;
    }
    if r.last_seen.is_finite() {
        score -= if r.now - r.last_seen < 86400. {
            7.
        } else {
            3.5
        };
    }
    score
}

#[test]
fn recency_and_seen_penalties() {
    let r = ReelSignals {
        now: 100000.,
        created: 95000.,
        rank: f64::NAN,
        last_seen: f64::NAN,
        ..Default::default()
    };
    let base = sugar_reel_score(r);
    assert_eq!(
        sugar_reel_score(ReelSignals {
            last_seen: r.now,
            ..r
        }),
        base - 7.
    );
    assert_eq!(
        sugar_reel_score(ReelSignals {
            last_seen: r.now - 86400.,
            ..r
        }),
        base - 3.5
    );
    assert_eq!(sugar_reel_score(ReelSignals { own: true, ..r }), base - 3.);
    assert!(sugar_reel_score(ReelSignals {
        created: f64::NAN,
        ..r
    })
    .is_finite());
}
