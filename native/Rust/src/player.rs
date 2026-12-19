/// Return the next playable index, or -1 to restart/finish the current track.
pub fn sugar_skip(queue: &[u8], current: isize, previous: bool, elapsed: f64) -> isize {
    if current < 0 || current as usize >= queue.len() || (previous && elapsed > 3.) {
        return -1;
    }
    let i = current as usize;
    let target = if previous {
        queue[..i].iter().rposition(|&ok| ok != 0)
    } else {
        queue[i + 1..]
            .iter()
            .position(|&ok| ok != 0)
            .map(|offset| i + 1 + offset)
    };
    target.map_or(-1, |n| n as isize)
}

#[test]
fn skips_unplayable_both_directions_without_wrapping() {
    let queue = [1u8, 0, 0, 1];
    let skip = |i, prev, t| sugar_skip(&queue, i, prev, t);
    assert_eq!(skip(0, false, 20.), 3);
    assert_eq!(skip(3, true, 3.), 0);
    assert_eq!(skip(3, true, 3.01), -1);
    assert_eq!(skip(3, false, 0.), -1);
    assert_eq!(skip(0, true, 0.), -1);
    assert_eq!(skip(-1, false, 0.), -1);
    assert_eq!(sugar_skip(&[], 0, false, 0.), -1);
}
