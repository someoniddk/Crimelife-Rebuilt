//! The towns one can play in: that of Crimelife 3 and that of Crimelife 2.
//!
//! Both lie in the same world, Torina City far in the west, so that everything
//! that happens on a street works in either. What is different is where they
//! are, and that only Seaside City has its story, jobs and shops so far.

use bevy::math::Vec2;
use bevy::prelude::Res;

use crate::progress::Progress;

/// Where the corner of the room `City1` of Crimelife 2 is.
pub const TORINA_CORNER: Vec2 = Vec2::new(-40_000.0, 0.0);
/// Everything west of here belongs to Torina City.
const BORDER: f32 = -12_000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum City {
    #[default]
    Seaside,
    Torina,
}

impl City {
    pub const ALL: [Self; 2] = [Self::Seaside, Self::Torina];

    pub fn name(self) -> &'static str {
        match self {
            Self::Seaside => "Seaside City",
            Self::Torina => "Torina City",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        // What Torina City was called here before its own intro told its name.
        // Games saved then still say so.
        if name == "Devit City" {
            return Some(Self::Torina);
        }
        Self::ALL.into_iter().find(|city| city.name() == name)
    }

    pub fn at(position: Vec2) -> Self {
        if position.x < BORDER { Self::Torina } else { Self::Seaside }
    }

    /// The edges of the rooms, less a step. Seaside City goes on to the west,
    /// over the open sea to the vacation island and a little beyond.
    pub fn bounds(self) -> [Vec2; 2] {
        match self {
            Self::Seaside => [Vec2::new(-9500.0, 80.0), Vec2::new(12220.0, 9920.0)],
            Self::Torina => {
                [TORINA_CORNER + Vec2::splat(80.0), TORINA_CORNER + Vec2::new(17620.0, 14320.0)]
            }
        }
    }

    /// Where one leaves the hospital, and facing which way.
    pub fn hospital_door(self) -> (Vec2, f32) {
        match self {
            Self::Seaside => (Vec2::new(8144.0, 4672.0), 180.0),
            Self::Torina => (TORINA_CORNER + Vec2::new(6672.0, 4790.0), 90.0),
        }
    }
}

/// Run condition for the story, the jobs and the shops of Crimelife 3.
pub fn in_seaside(progress: Res<Progress>) -> bool {
    progress.city == City::Seaside
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn towns_are_found_by_their_names() {
        for city in City::ALL {
            assert_eq!(City::named(city.name()), Some(city));
        }
        assert_eq!(City::Torina.name(), "Torina City");
        assert_eq!(City::named("Devit City"), Some(City::Torina), "older saved games");
        assert_eq!(City::named("Nowhere"), None);
    }
}
