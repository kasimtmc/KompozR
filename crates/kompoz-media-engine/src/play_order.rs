//! A playlist's items and the order they play in (Nucleus's `PlayOrder`): in order, or shuffled — each item once
//! per pass, the current one first.

use crate::types::{MediaItem, RepeatMode};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Default)]
pub(crate) struct PlayOrder {
    pub(crate) items: Vec<MediaItem>,
    /// Index in `items` of the current item, or -1.
    pub(crate) index: i32,
    /// Indices of `items` in play order.
    order: Vec<i32>,
}

impl PlayOrder {
    pub(crate) fn new() -> PlayOrder {
        PlayOrder { items: Vec::new(), index: -1, order: Vec::new() }
    }

    pub(crate) fn set(&mut self, items: Vec<MediaItem>, start: i32, shuffle: bool) {
        self.order = order_of(items.len() as i32, start, shuffle);
        self.items = items;
        self.index = start;
    }

    /// A new order from the current item: shuffled again, or back to the playlist's.
    pub(crate) fn reorder(&mut self, shuffle: bool) {
        self.order = order_of(self.items.len() as i32, self.index, shuffle);
    }

    /// The item after `from`, or -1 at the end ([`RepeatMode::ALL`] wraps to the first).
    pub(crate) fn next(&self, from: i32, repeat: RepeatMode) -> i32 {
        let Some(at) = self.order.iter().position(|&i| i == from) else { return -1 };
        if at + 1 < self.order.len() {
            self.order[at + 1]
        } else if repeat == RepeatMode::ALL {
            self.order[0]
        } else {
            -1
        }
    }

    /// The item before `from`, or -1 at the start ([`RepeatMode::ALL`] wraps to the last).
    pub(crate) fn previous(&self, from: i32, repeat: RepeatMode) -> i32 {
        let Some(at) = self.order.iter().position(|&i| i == from) else { return -1 };
        if at > 0 {
            self.order[at - 1]
        } else if repeat == RepeatMode::ALL {
            *self.order.last().unwrap_or(&-1)
        } else {
            -1
        }
    }
}

/// `0..size` in order, or shuffled after `first`.
fn order_of(size: i32, first: i32, shuffle: bool) -> Vec<i32> {
    if !shuffle || size <= 1 {
        return (0..size).collect();
    }
    let mut rest: Vec<i32> = (0..size).filter(|&i| i != first).collect();
    // (Fisher–Yates with a SplitMix64 stream seeded from the clock: Kotlin's `shuffled()` is random too, and an
    // order needs no cryptographic quality)
    for i in (1..rest.len()).rev() {
        let j = (next_random() % (i as u64 + 1)) as usize;
        rest.swap(i, j);
    }
    if (0..size).contains(&first) {
        let mut all = Vec::with_capacity(size as usize);
        all.push(first);
        all.extend(rest);
        all
    } else {
        rest
    }
}

fn next_random() -> u64 {
    static STATE: AtomicU64 = AtomicU64::new(0);
    let mut s = STATE.load(Ordering::Relaxed);
    if s == 0 {
        s = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x9E37_79B9_7F4A_7C15, |d| d.as_nanos() as u64)
            | 1;
    }
    s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
    STATE.store(s, Ordering::Relaxed);
    let mut z = s;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shuffled_order_has_every_item_once_the_first_first() {
        for _ in 0..50 {
            let o = order_of(7, 3, true);
            assert_eq!(o[0], 3);
            let mut sorted = o.clone();
            sorted.sort();
            assert_eq!(sorted, (0..7).collect::<Vec<_>>());
        }
        assert_eq!(order_of(3, 1, false), [0, 1, 2]);
    }
}
