//! Who bleeds without being hit just now: the wounded leave a trail of drops,
//! whoever flies through the air loses more, and a pool spreads under the
//! player when it is over.

use bevy::prelude::*;
use rand::Rng;

use crate::crime::Crime;
use crate::effects::Effect;
use crate::npcs::Ped;
use crate::player::PlayerState;
use crate::vehicles::DrivingState;
use crate::world::CollisionWorld;

/// Below this the player drips.
const BADLY_HURT: f32 = 35.0;
/// About so many steps between two drops of a wound.
const DRIPS: u32 = 9;
/// Farther from the player than this nobody sees it.
const SEEN: f32 = 700.0;

pub fn bleed(
    mut effects: MessageWriter<Effect>,
    mut lay_dead: Local<bool>,
    crime: Res<Crime>,
    driving: Res<DrivingState>,
    player: Res<PlayerState>,
    world: Res<CollisionWorld>,
    peds: Query<&Ped>,
) {
    let mut rng = rand::thread_rng();
    let here = player.position();
    for ped in &peds {
        if ped.position.distance(here) > SEEN {
            continue;
        }
        if ped.thrown() {
            effects.write(Effect::Blood { at: ped.position, z: ped.z + 12.0, drops: 1 });
        } else if ped.wounded() && rng.gen_range(0..DRIPS) == 0 {
            effects.write(Effect::Blood { at: ped.position, z: 14.0, drops: 1 });
        }
    }
    let on_foot = driving.active.is_none() && !world.in_sea(here);
    let dead = !crime.alive();
    if on_foot && dead && !*lay_dead {
        effects.write(Effect::Blood { at: here, z: player.z + 16.0, drops: 16 });
        effects.write(Effect::Pool { at: here, size: 20.0 });
    }
    *lay_dead = dead;
    if on_foot && !dead && crime.health < BADLY_HURT && rng.gen_range(0..DRIPS) == 0 {
        effects.write(Effect::Blood { at: here, z: player.z + 14.0, drops: 1 });
    }
}
