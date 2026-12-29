//! Chooses where the islands are.

use std::ops::RangeInclusive;

use bevy_ghx_proc_gen::proc_gen::ghx_grid::hex::coordinates::Hex3D;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::position::GridPosition;
use bevy_ghx_proc_gen::proc_gen::ghx_grid::regular_grid::RegularGrid;

use rand::Rng;

use crate::{GRID_X, GRID_Z, MAX_ISLANDS_COUNT};

/// The number of steps from the mountain of an island to its hills. A larger one makes a larger
/// island.
const RADII: RangeInclusive<u32> = 1..=3;
/// The number of steps from a hill to the closest deep sea: lowland, beach, shallow sea, deep sea.
const STEPS_TO_DEEP_SEA: u32 = 4;
/// How many places are tried. Many of them are too close to another island.
const TRIES_COUNT: usize = 300;
/// How many of the cells far from the islands are deep sea from the start. Without them, the
/// islands grow until they fill the map.
const OPEN_SEA_PROBABILITY: f64 = 0.2;

const MIN_MAP_SIZE: u32 = 2 * (*RADII.end() + STEPS_TO_DEEP_SEA) + 1;
const _: () = assert!(
    GRID_X >= MIN_MAP_SIZE && GRID_Z >= MIN_MAP_SIZE,
    "The map is too small for the largest island."
);

/// An island before the generation: a mountain in the middle, and hills around it.
pub struct Island {
    pub middle: GridPosition,
    pub radius: u32,
}

/// Chooses islands that don't touch each other nor the edge of the map.
pub fn choose_islands(grid: &RegularGrid<Hex3D>, random: &mut impl Rng) -> Vec<Island> {
    let mut islands: Vec<Island> = Vec::new();
    for _ in 0..TRIES_COUNT {
        if islands.len() == MAX_ISLANDS_COUNT {
            break;
        }
        let radius = random.gen_range(RADII);
        let margin = radius + STEPS_TO_DEEP_SEA;
        let middle = GridPosition::new(
            random.gen_range(margin..GRID_X - margin),
            0,
            random.gen_range(margin..GRID_Z - margin),
        );
        let is_free = islands.iter().all(|other| {
            let min_distance = margin + other.radius + STEPS_TO_DEEP_SEA;
            grid.distance(middle, other.middle) >= min_distance
        });
        if is_free {
            islands.push(Island { middle, radius });
        }
    }
    islands
}

/// Chooses the cells that are deep sea from the start: the edge of the map, the cells halfway
/// between two islands, and a few others.
pub fn choose_sea(
    grid: &RegularGrid<Hex3D>,
    islands: &[Island],
    random: &mut impl Rng,
) -> Vec<GridPosition> {
    let cells = grid
        .indexes()
        .filter_map(|index| grid.pos_from_index(index));
    cells
        .filter(|&cell| {
            is_on_edge(cell)
                || is_between_islands(grid, islands, cell)
                || (is_open_sea(grid, islands, cell) && random.gen_bool(OPEN_SEA_PROBABILITY))
        })
        .collect()
}

/// Returns whether a cell is at about the same distance from the hills of its two closest islands.
///
/// These cells separate the islands. They are far enough from the hills, because
/// [`choose_islands`] leaves the space for it.
fn is_between_islands(grid: &RegularGrid<Hex3D>, islands: &[Island], cell: GridPosition) -> bool {
    let mut distances: Vec<i64> = islands
        .iter()
        .map(|island| i64::from(grid.distance(cell, island.middle)) - i64::from(island.radius))
        .collect();
    distances.sort_unstable();
    matches!(distances.as_slice(), [closest, second, ..] if second - closest <= 1)
}

fn is_open_sea(grid: &RegularGrid<Hex3D>, islands: &[Island], cell: GridPosition) -> bool {
    islands
        .iter()
        .all(|island| grid.distance(cell, island.middle) > island.radius + STEPS_TO_DEEP_SEA)
}

fn is_on_edge(cell: GridPosition) -> bool {
    cell.x == 0 || cell.x == GRID_X - 1 || cell.z == 0 || cell.z == GRID_Z - 1
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use rand::rngs::StdRng;

    use super::*;

    /// Returns the cells that can be reached from a cell without going through the sea.
    fn reach(
        grid: &RegularGrid<Hex3D>,
        sea: &HashSet<GridPosition>,
        start: GridPosition,
    ) -> HashSet<GridPosition> {
        use bevy_ghx_proc_gen::proc_gen::ghx_grid::coordinate_system::CoordinateSystem;

        let mut reached = HashSet::from([start]);
        let mut to_visit = vec![start];
        while let Some(cell) = to_visit.pop() {
            for &direction in grid.coord_system().directions() {
                let Some(next) = grid.step_by(cell, direction, 1) else {
                    continue;
                };
                if !sea.contains(&next) && reached.insert(next) {
                    to_visit.push(next);
                }
            }
        }
        reached
    }

    #[test]
    fn the_sea_separates_the_islands_and_leaves_room_for_their_beaches() {
        use rand::SeedableRng;

        let grid = RegularGrid::new_hex_3d(GRID_X, 1, GRID_Z);
        for seed in 0..100 {
            let mut random = StdRng::seed_from_u64(seed);
            let islands = choose_islands(&grid, &mut random);
            assert!(islands.len() > 1, "seed {seed}: no second island");
            let sea: HashSet<GridPosition> = choose_sea(&grid, &islands, &mut random)
                .into_iter()
                .collect();
            for (x, z) in [
                (0, 0),
                (GRID_X - 1, 0),
                (0, GRID_Z - 1),
                (GRID_X - 1, GRID_Z - 1),
            ] {
                let corner = GridPosition::new(x, 0, z);
                assert!(sea.contains(&corner), "seed {seed}: no sea in a corner");
            }
            for island in &islands {
                let reached = reach(&grid, &sea, island.middle);
                let islands_count = islands
                    .iter()
                    .filter(|other| reached.contains(&other.middle))
                    .count();
                assert_eq!(islands_count, 1, "seed {seed}: two islands touch");
                let closest_sea = sea.iter().map(|&cell| grid.distance(cell, island.middle));
                assert!(
                    closest_sea.min() >= Some(island.radius + STEPS_TO_DEEP_SEA),
                    "seed {seed}: the sea is too close to a hill"
                );
            }
        }
    }
}
