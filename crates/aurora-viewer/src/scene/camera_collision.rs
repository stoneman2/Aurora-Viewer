//! Incremental local broad phase for desktop first-person clearance. The pick
//! index already receives every drawable move; camera queries reuse that feed
//! without repeating a whole-scene ray scan for each near-plane sample.

use glam::Vec3;
use std::collections::{HashMap, HashSet};

type Cell = (i32, i32, i32);
const CELL: f32 = 4.0;
const MAX_CELLS: i64 = 128;

#[derive(Default)]
pub(super) struct Grid {
    cells: HashMap<Cell, HashSet<usize>>,
    large: HashSet<usize>,
}

fn cells(center: Vec3, radius: f32) -> Option<Vec<Cell>> {
    if !center.is_finite() || !radius.is_finite() || radius < 0.0 {
        return None;
    }
    let lo = ((center - Vec3::splat(radius)) / CELL).floor().as_ivec3();
    let hi = ((center + Vec3::splat(radius)) / CELL).floor().as_ivec3();
    let extent = hi.as_i64vec3() - lo.as_i64vec3() + glam::I64Vec3::ONE;
    if extent.min_element() <= 0 || extent.max_element() > MAX_CELLS || extent.x * extent.y * extent.z > MAX_CELLS {
        return None;
    }
    let mut out = Vec::new();
    for x in lo.x..=hi.x {
        for y in lo.y..=hi.y {
            for z in lo.z..=hi.z {
                out.push((x, y, z));
            }
        }
    }
    Some(out)
}

impl Grid {
    pub fn update(&mut self, idx: usize, old: Option<(Vec3, f32)>, new: Option<(Vec3, f32)>) {
        if old == new {
            return;
        }
        if let Some((center, radius)) = old {
            if let Some(keys) = cells(center, radius) {
                for key in keys {
                    if let Some(entries) = self.cells.get_mut(&key) {
                        entries.remove(&idx);
                        if entries.is_empty() {
                            self.cells.remove(&key);
                        }
                    }
                }
            } else {
                self.large.remove(&idx);
            }
        }
        if let Some((center, radius)) = new {
            if let Some(keys) = cells(center, radius) {
                for key in keys {
                    self.cells.entry(key).or_default().insert(idx);
                }
            } else {
                self.large.insert(idx);
            }
        }
    }

    pub fn candidates(&self, center: Vec3, radius: f32, out: &mut Vec<usize>) {
        out.clear();
        out.extend(self.large.iter().copied());
        if let Some(keys) = cells(center, radius) {
            for key in keys {
                if let Some(entries) = self.cells.get(&key) {
                    out.extend(entries);
                }
            }
        } else {
            for entries in self.cells.values() {
                out.extend(entries);
            }
        }
        out.sort_unstable();
        out.dedup();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn immersive_broad_phase_tracks_moves_removal_and_large_objects() {
        let mut grid = Grid::default();
        let mut hits = Vec::new();
        grid.update(1, None, Some((Vec3::ZERO, 1.0)));
        grid.update(2, None, Some((Vec3::splat(100.0), 1000.0)));
        grid.candidates(Vec3::ZERO, 0.1, &mut hits);
        assert_eq!(hits, vec![1, 2]);
        grid.update(1, Some((Vec3::ZERO, 1.0)), Some((Vec3::X * 30.0, 1.0)));
        grid.candidates(Vec3::ZERO, 0.1, &mut hits);
        assert_eq!(hits, vec![2]);
        grid.update(2, Some((Vec3::splat(100.0), 1000.0)), None);
        grid.candidates(Vec3::ZERO, 0.1, &mut hits);
        assert!(hits.is_empty());
    }
}
