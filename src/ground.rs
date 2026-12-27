//! What the ground of the towns is made of, for the dust under the tyres.
//!
//! `tools/make_ground.py` reads it off the pictures of the two maps.

use std::sync::OnceLock;

use bevy::prelude::*;

use crate::cities::{City, TORINA_CORNER};
use crate::world::CollisionWorld;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// Asphalt, stone and planks; also wherever nothing else is known.
    Hard,
    Grass,
    Sand,
}

struct Grid {
    cell: f32,
    corner: Vec2,
    rows: Vec<Vec<Ground>>,
}

impl Grid {
    fn read(text: &str) -> Self {
        let mut lines = text.lines();
        let head: Vec<f32> = lines
            .next()
            .into_iter()
            .flat_map(str::split_whitespace)
            .map(|number| number.parse().expect("a number"))
            .collect();
        let rows = lines.map(|line| {
            let mut row = Vec::new();
            let mut count = 0;
            for letter in line.chars() {
                if let Some(digit) = letter.to_digit(10) {
                    count = count * 10 + digit as usize;
                    continue;
                }
                let ground = match letter {
                    's' => Ground::Sand,
                    'g' => Ground::Grass,
                    _ => Ground::Hard,
                };
                row.extend(std::iter::repeat_n(ground, count));
                count = 0;
            }
            row
        });
        Self { cell: head[0], corner: Vec2::new(head[1], head[2]), rows: rows.collect() }
    }

    fn at(&self, point: Vec2) -> Ground {
        let cell = (point - self.corner) / self.cell;
        if cell.min_element() < 0.0 {
            return Ground::Hard;
        }
        let row = self.rows.get(cell.y as usize);
        row.and_then(|row| row.get(cell.x as usize)).copied().unwrap_or(Ground::Hard)
    }
}

pub fn ground_at(world: &CollisionWorld, point: Vec2) -> Ground {
    static SEASIDE: OnceLock<Grid> = OnceLock::new();
    static TORINA: OnceLock<Grid> = OnceLock::new();
    if world.on_island(point) {
        return Ground::Sand;
    }
    match City::at(point) {
        City::Seaside => SEASIDE
            .get_or_init(|| Grid::read(include_str!("../assets/ground_seaside.txt")))
            .at(point),
        City::Torina => TORINA
            .get_or_init(|| Grid::read(include_str!("../assets/ground_torina.txt")))
            .at(point - TORINA_CORNER),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roads::Lane;

    #[test]
    fn streets_are_hard_and_beaches_are_sand() {
        let world = crate::world::town_collision();
        for city in [City::Seaside, City::Torina] {
            let mut all = 0;
            let mut hard = 0;
            for lane in Lane::all(city) {
                for step in 0..20 {
                    all += 1;
                    let point = lane.point(lane.length() * step as f32 / 20.0);
                    hard += usize::from(ground_at(&world, point) == Ground::Hard);
                }
            }
            assert!(hard * 100 > all * 93, "{city:?}: {hard} of {all}");
        }
        assert_eq!(ground_at(&world, Vec2::new(6000.0, 9500.0)), Ground::Sand);
        assert_eq!(ground_at(&world, crate::island::MIDDLE), Ground::Sand);
        assert_eq!(ground_at(&world, TORINA_CORNER + Vec2::new(1000.0, 2000.0)), Ground::Sand);
        assert_eq!(ground_at(&world, Vec2::new(9000.0, 5000.0)), Ground::Grass);
        assert_eq!(ground_at(&world, Vec2::new(-1.0e6, 1.0e6)), Ground::Hard);
    }
}
