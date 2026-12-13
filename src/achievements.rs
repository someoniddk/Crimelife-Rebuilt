//! The achievements of the original, with its pop-up and sound.

use bevy::prelude::*;

use crate::audio::{GameAudio, Sfx};
use crate::crime::Crime;
use crate::dialog::{Menu, MenuKind, Row};
use crate::effects::Effect;
use crate::hud::Notices;
use crate::npcs::{Cause, Harm, Ped};
use crate::progress::Progress;
use crate::vehicles::{DrivingState, Vehicle};

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Achievement {
    SmellyShoes,
    Carmagedon,
    Carbooom,
    Millionaire,
    WheelieMaster,
    ForSafety,
    ThreeForMyKind,
    StillHungry,
    TaxiDriver,
    Firefighter,
    CarTheft,
}

struct Entry {
    name: &'static str,
    points: u32,
    how: &'static str,
    icon: &'static str,
}

const fn entry(name: &'static str, points: u32, how: &'static str, icon: &'static str) -> Entry {
    Entry {
        name,
        points,
        how,
        icon,
    }
}

const COUNT: usize = 11;

const ENTRIES: [Entry; COUNT] = [
    entry("SMELLY SHOES", 20, "Walk and run until your shoes smell.", "s_sprite5133_0"),
    entry("CARMAGEDON", 20, "Run over 100 people.", "s_sprite5134_0"),
    entry("CARBOOOM", 25, "Blow up 50 vehicles.", "s_sprite5136_0"),
    entry("MILLIONAIRE", 45, "Own a million dollars.", "s_sprite5137_0"),
    entry("WHEELIE MASTER", 10, "Keep a bike on one wheel for 18 seconds.", "s_sprite5143_0"),
    entry("FOR SAFETY", 10, "Buy something at Weapon-Nation.", "s_sprite6512_0"),
    entry("THREE FOR MY KIND", 25, "Lose three stars in a paint shop.", "s_sprite6535_0"),
    entry("STILL HUNGRY", 5, "Eat at Burgers World.", "s_sprite6537_0"),
    entry("TAXI DRIVER", 10, "Drive ten clients in one shift.", "s_sprite6555_0"),
    entry("FIREFIGHTER", 10, "Put out ten fires in one shift.", "s_sprite6592_0"),
    entry("CAR THEFT", 20, "Find every vehicle for the garage.", "s_sprite6602_0"),
];

const LOCKED: &str = "s_sprite5138_0";
const WALK_GOAL: f32 = 4000.0;
const RUN_OVER_GOAL: u32 = 100;
const BLOWN_UP_GOAL: u32 = 50;
const MONEY_GOAL: u32 = 999_999;
const WHEELIE_GOAL: u32 = 530;

/// The page that the computers of @NLINEspot show.
pub fn page(progress: &Progress) -> Menu {
    let earned = |index: usize| progress.achievements & (1 << index) != 0;
    let points = |count: &dyn Fn(usize) -> bool| -> u32 {
        (0..COUNT).filter(|index| count(*index)).map(|index| ENTRIES[index].points).sum()
    };
    let rows = ENTRIES.iter().enumerate().map(|(index, entry)| Row {
        picture: Some(if earned(index) { entry.icon } else { LOCKED }.to_string()),
        title: format!("{} - {}g", entry.name, entry.points),
        detail: match index {
            0 if !earned(0) => {
                format!("{} ({:.0}%)", entry.how, progress.walked / WALK_GOAL * 100.0)
            }
            1 if !earned(1) => format!("{} ({}/100)", entry.how, progress.run_over),
            2 if !earned(2) => format!("{} ({}/50)", entry.how, progress.blown_up),
            _ => entry.how.to_string(),
        },
    });
    Menu {
        kind: MenuKind::Achievements,
        title: format!("ACHIEVEMENTS  {}g / {}g", points(&earned), points(&|_| true)),
        rows: rows.collect(),
        cursor: 0,
    }
}

/// Count what counts.
#[allow(clippy::too_many_arguments)]
pub fn keep_count(
    mut wheelie: Local<u32>,
    mut progress: ResMut<Progress>,
    crime: Res<Crime>,
    driving: Res<DrivingState>,
    vehicles: Query<&Vehicle>,
    peds: Query<&Ped>,
    mut harm: MessageReader<Harm>,
    mut effects: MessageReader<Effect>,
    mut achieved: MessageWriter<Achievement>,
) {
    // Runs before the harm is done, so everybody counts once.
    let mut victims: Vec<Entity> = harm
        .read()
        .filter(|harm| harm.by_player && harm.cause == Cause::Car)
        .map(|harm| harm.target)
        .filter(|target| peds.get(*target).is_ok_and(Ped::alive))
        .collect();
    victims.sort();
    victims.dedup();
    let wrecks = effects
        .read()
        .filter(|effect| matches!(effect, Effect::Wreck { by_player: true, .. }))
        .count();
    let held = driving
        .active
        .and_then(|active| vehicles.get(active).ok())
        .is_some_and(|vehicle| vehicle.wheelie > 0.0 && vehicle.motion.speed() > 4.0);
    *wheelie = if held { *wheelie + 1 } else { 0 };

    if !victims.is_empty() || wrecks > 0 {
        progress.run_over += victims.len() as u32;
        progress.blown_up += wrecks as u32;
    }
    for (done, achievement) in [
        (progress.walked > WALK_GOAL, Achievement::SmellyShoes),
        (progress.run_over >= RUN_OVER_GOAL, Achievement::Carmagedon),
        (progress.blown_up >= BLOWN_UP_GOAL, Achievement::Carbooom),
        (crime.money > MONEY_GOAL, Achievement::Millionaire),
        (*wheelie > WHEELIE_GOAL, Achievement::WheelieMaster),
    ] {
        if done && progress.achievements & (1 << achievement as usize) == 0 {
            achieved.write(achievement);
        }
    }
}

pub fn award(
    mut achieved: MessageReader<Achievement>,
    mut progress: ResMut<Progress>,
    mut notices: ResMut<Notices>,
    audio: Res<GameAudio>,
) {
    for achievement in achieved.read() {
        let bit = 1 << *achievement as usize;
        if progress.achievements & bit != 0 {
            continue;
        }
        progress.achievements |= bit;
        let entry = &ENTRIES[*achievement as usize];
        notices.pop_up(format!("{} - {}g", entry.name, entry.points));
        audio.play(Sfx::Achievement);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_achievement_has_its_pictures() {
        let pictures = crate::modelfmt::asset_root().join("textures");
        for name in ENTRIES.iter().map(|entry| entry.icon).chain([LOCKED]) {
            assert!(pictures.join(format!("{name}.png")).exists(), "{name}");
        }
        assert_eq!(ENTRIES[Achievement::CarTheft as usize].name, "CAR THEFT");
    }

    #[test]
    fn the_page_shows_what_is_earned() {
        let progress = Progress {
            achievements: 0b10,
            ..Default::default()
        };
        let page = page(&progress);
        assert_eq!(page.title, "ACHIEVEMENTS  20g / 200g");
        assert_eq!(page.rows[0].picture.as_deref(), Some(LOCKED));
        assert_eq!(page.rows[1].picture.as_deref(), Some("s_sprite5134_0"));
    }
}
