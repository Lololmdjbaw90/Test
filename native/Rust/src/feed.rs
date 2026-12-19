pub fn sugar_home_score(likes: isize, has_image: bool) -> isize {
    likes.saturating_add(if has_image { 3 } else { 0 })
}

pub fn sugar_post_score(
    likes: isize,
    comments: isize,
    age_seconds: f64,
    following: bool,
    affinity: f64,
) -> f64 {
    let engagement = likes as f64 + 2. * comments as f64;
    let boost = if following { 1.6 } else { 1. };
    let interest = if affinity.is_nan() {
        0.
    } else {
        (affinity / 2.).tanh()
    };
    let hours = age_seconds.max(0.) / 3600.;
    (engagement + 1.) * boost * (1. + 0.8 * interest) / (hours + 2.).powf(1.15)
}

#[test]
fn relevance_and_recency() {
    let base = sugar_post_score(4, 0, 0., false, 0.);
    assert_eq!(sugar_post_score(0, 2, -1., false, 0.), base);
    assert!(sugar_post_score(4, 0, 3600., false, 0.) < base);
    assert!(sugar_post_score(4, 0, 0., true, 0.) > base);
    assert!(sugar_post_score(4, 0, 0., false, -1.) < base);
    assert_eq!(sugar_home_score(4, true), 7);
}
