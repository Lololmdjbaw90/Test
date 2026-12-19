//! Sugerly for iOS. Only the UIKit host depends on the platform.
pub mod catalog;
pub mod chat;
pub mod demo;
pub mod feed;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
mod keychain;
mod lexicon;
pub mod moderation;
#[cfg(target_os = "ios")]
mod net;
pub mod orders;
pub mod player;
pub mod reels;
pub mod session;

pub struct Progress {
    pub index: isize,
    pub earned: isize,
    pub needed: isize,
    pub fraction: f64,
}

pub const LEVELS: [isize; 8] = [0, 100, 300, 700, 1500, 3000, 6000, 10000];

pub fn sugar_progress(xp: isize) -> Progress {
    let xp = xp.max(0);
    let i = LEVELS.partition_point(|&threshold| threshold <= xp) - 1;
    let (earned, needed, fraction) = match LEVELS.get(i + 1) {
        Some(next) => {
            let earned = xp - LEVELS[i];
            let needed = next - LEVELS[i];
            (earned, needed, earned as f64 / needed as f64)
        }
        None => (0, 0, 1.0),
    };
    Progress {
        index: i as isize,
        earned,
        needed,
        fraction,
    }
}

#[test]
fn levels_and_boundaries() {
    assert_eq!(sugar_progress(-1).fraction, 0.);
    for (i, &xp) in LEVELS.iter().enumerate() {
        let p = sugar_progress(xp);
        assert_eq!(p.index, i as isize);
        assert_eq!(p.earned, 0);
        if i > 0 {
            assert_eq!(sugar_progress(xp - 1).index, i as isize - 1);
        }
    }
    let p = sugar_progress(548);
    assert_eq!((p.earned, p.needed, p.fraction), (248, 400, 0.62));
    assert_eq!(sugar_progress(isize::MAX).fraction, 1.);
}
