//! The baselines on a page, and whether there is one near another.

use std::collections::HashMap;

/// How far apart two baselines of one row can be.
const ONE_ROW: f32 = 2.0;

/// Baselines, without looking at each of them when asked for one.
///
/// Of those within the same two points only the lowest and the highest are
/// kept. A height within these two points is in one row with both, and any
/// other height is nearer to one of the two than to whatever lies between.
#[derive(Default)]
pub(super) struct Baselines(HashMap<i64, (f32, f32)>);

impl Baselines {
    pub(super) fn add(&mut self, y: f32) {
        let ends = self.0.entry(step_of(y)).or_insert((y, y));
        *ends = (ends.0.min(y), ends.1.max(y));
    }

    /// Whether one of the baselines is in one row with `y`.
    pub(super) fn has(&self, y: f32) -> bool {
        // Two steps to each side: what is a trifle more than two points apart
        // is two points apart when that is rounded.
        (-2..=2).any(|side| {
            let ends = self.0.get(&step_of(y).saturating_add(side));
            ends.is_some_and(|(low, high)| (low - y).abs().min((high - y).abs()) <= ONE_ROW)
        })
    }
}

fn step_of(y: f32) -> i64 {
    (y / ONE_ROW).floor() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_baseline_is_found_as_if_each_were_looked_at() {
        // A trifle to each side of what is exactly two points away, on both
        // sides of zero, and heights that no page has.
        let trifles = [0.0, 1.0e-7, 2.4e-7, 0.01, 0.99, 1.0, 1.5, 2.0];
        let near = [-700.0, -4.0, -2.0, 0.0, 2.0, 3.0, 40.0, 700.0, 100_000.0]
            .into_iter()
            .flat_map(|y| trifles.map(|by| y + by).into_iter().chain(trifles.map(|by| y - by)));
        let odd = [f32::MAX, f32::MIN, f32::INFINITY, f32::NEG_INFINITY, f32::NAN];
        let all: Vec<f32> = near.chain(odd).collect();
        for (first, a) in all.iter().enumerate() {
            for b in &all[first..] {
                let mut baselines = Baselines::default();
                let added = [*a, *b, (a + b) / 2.0];
                added.into_iter().for_each(|y| baselines.add(y));
                for y in &all {
                    let one_by_one = added.iter().any(|one| (one - y).abs() <= 2.0);
                    assert_eq!(baselines.has(*y), one_by_one, "{y} beside {added:?}");
                }
            }
        }
    }
}
