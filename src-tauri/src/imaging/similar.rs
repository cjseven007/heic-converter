//! Group burst / near-duplicate photos and pick the best one in each group.

use serde::{Deserialize, Serialize};

use super::analysis::{Analysis, hamming};

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct SimilarOptions {
    /// Max differing bits (of 64) for two photos to count as the same shot
    pub max_distance: u32,
    /// Only compare photos taken within this many seconds of each other.
    /// None = compare every pair (slower; for photos without dates).
    pub window_seconds: Option<f64>,
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct GroupPhoto {
    pub id: String,
    /// Sharpness relative to the sharpest photo in the group (0..1)
    pub sharpness: f32,
    pub taken_at_ms: Option<i64>,
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SimilarGroup {
    /// In capture order
    pub photos: Vec<GroupPhoto>,
    pub best_id: String,
    /// Time between first and last shot
    pub span_seconds: f64,
}

pub fn group_similar(items: &[(String, Analysis)], o: SimilarOptions) -> Vec<SimilarGroup> {
    // Sort by capture time so the time window only needs to look ahead a little
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&i| {
        (
            items[i].1.taken_at_ms.unwrap_or(i64::MAX),
            items[i].0.clone(),
        )
    });
    let sorted: Vec<&(String, Analysis)> = order.iter().map(|&i| &items[i]).collect();

    let mut uf = UnionFind::new(sorted.len());
    for i in 0..sorted.len() {
        let a = &sorted[i].1;
        for (j, (_, b)) in sorted.iter().enumerate().skip(i + 1) {
            if let Some(window) = o.window_seconds {
                match (a.taken_at_ms, b.taken_at_ms) {
                    (Some(ta), Some(tb)) if (tb - ta) as f64 <= window * 1000.0 => {}
                    (Some(_), Some(_)) => break, // sorted: everything after is later still
                    _ => continue,               // no date: can't use the time window
                }
            }
            if hamming(a.dhash, b.dhash) <= o.max_distance {
                uf.union(i, j);
            }
        }
    }

    let mut members: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for i in 0..sorted.len() {
        members.entry(uf.find(i)).or_default().push(i);
    }

    let mut groups: Vec<SimilarGroup> = members
        .into_values()
        .filter(|m| m.len() >= 2)
        .map(|m| {
            let score = |i: usize| {
                let a = &sorted[i].1;
                // Prefer sharp photos; penalise lots of blown-out/black pixels
                a.sharpness * (1.0 - a.clipped).clamp(0.5, 1.0)
            };
            let best = *m
                .iter()
                .max_by(|&&x, &&y| score(x).total_cmp(&score(y)))
                .unwrap();
            let max_sharp = m
                .iter()
                .map(|&i| sorted[i].1.sharpness)
                .fold(f32::EPSILON, f32::max);
            let times: Vec<i64> = m.iter().filter_map(|&i| sorted[i].1.taken_at_ms).collect();
            let span = match (times.iter().min(), times.iter().max()) {
                (Some(a), Some(b)) => (b - a) as f64 / 1000.0,
                _ => 0.0,
            };
            SimilarGroup {
                photos: m
                    .iter()
                    .map(|&i| GroupPhoto {
                        id: sorted[i].0.clone(),
                        sharpness: sorted[i].1.sharpness / max_sharp,
                        taken_at_ms: sorted[i].1.taken_at_ms,
                    })
                    .collect(),
                best_id: sorted[best].0.clone(),
                span_seconds: span,
            }
        })
        .collect();
    groups.sort_by_key(|g| g.photos[0].taken_at_ms.unwrap_or(i64::MAX));
    groups
}

struct UnionFind(Vec<usize>);

impl UnionFind {
    fn new(n: usize) -> Self {
        Self((0..n).collect())
    }
    fn find(&mut self, mut x: usize) -> usize {
        while self.0[x] != x {
            self.0[x] = self.0[self.0[x]]; // path halving
            x = self.0[x];
        }
        x
    }
    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.0[rb.max(ra)] = ra.min(rb);
        }
    }
}
