//! "Gang Mayhem", a side mission that is not in the original: the West Gang
//! comes in waves, at the train station, on the basketball court and where the
//! truck of the player's father stands. First ten waves, then thirty, fifty and
//! a hundred, and after that without an end.
//!
//! One begins with bare hands and gets better guns from wave to wave, and so do
//! they. The player's own weapons are put aside until it is over.

use bevy::prelude::*;
use rand::Rng;

use crate::audio::Sfx;
use crate::beacons::Glow;
use crate::cities::City;
use crate::dialog::Question;
use crate::interiors::Place;
use crate::jobs::Jobs;
use crate::missions::Story;
use crate::npcs::NewPed;
use crate::physics::{direction_vector, turn_between, vector_direction};
use crate::pickups::Goody;
use crate::player::blocked_at;
use crate::progress::Began;
use crate::scene::Scene;
use crate::weapons::WeaponKind;
use crate::world::CollisionWorld;

struct Arena {
    name: &'static str,
    marker: Vec2,
}

const ARENAS: [Arena; 3] = [
    Arena { name: "TRAIN STATION", marker: Vec2::new(1400.0, 1300.0) },
    Arena { name: "BASKETBALL COURT", marker: Vec2::new(5750.0, 3800.0) },
    Arena { name: "DAD'S OLD TRUCK", marker: Vec2::new(4736.0, 4816.0) },
];

/// How many waves, and what surviving them is worth.
const STAGES: [(u32, u32); 4] = [(10, 2000), (30, 8000), (50, 15_000), (100, 40_000)];
/// What each wave survived without an end is worth.
const ENDLESS_REWARD: u32 = 250;

/// What the player gets, in this order.
const GUNS: [(WeaponKind, &str); 9] = [
    (WeaponKind::Pistol, "PISTOL"),
    (WeaponKind::Mk23, "MK23"),
    (WeaponKind::Uzi, "UZI"),
    (WeaponKind::Shotgun, "SHOTGUN"),
    (WeaponKind::Molotov, "MOLOTOVS"),
    (WeaponKind::Grenade, "GRENADES"),
    (WeaponKind::Ak47, "AK-47"),
    (WeaponKind::Flamethrower, "FLAMETHROWER"),
    (WeaponKind::Rpg, "RPG-7"),
];
/// Without an end there is a new gun every so many waves, and after this many
/// the gang has the best there is.
const ENDLESS_GUN: u32 = 3;
const ENDLESS_WORST: f32 = 40.0;

/// Health and armour come after so many waves.
const GOODY_WAVES: u32 = 5;
/// So many of the gang are there at once.
const MOST_AT_ONCE: usize = 7;
/// Steps between two waves, and between two of the gang who turn up.
const PAUSE: u32 = 90;
const NEXT_ONE: u32 = 14;
/// How far from the player they come from.
const NEAREST: f32 = 240.0;
const FURTHEST: f32 = 430.0;
/// Every so often whoever cannot get to the player tries again from elsewhere.
const LOST_STEPS: u32 = 450;
const LOST: f32 = 150.0;
/// Beyond this the player has run away; so many steps they may.
const ARENA: f32 = 750.0;
const AWAY_STEPS: u32 = 300;

struct Fight {
    arena: usize,
    /// `None` goes on for ever.
    waves: Option<u32>,
    wave: u32,
    /// Of this wave, those who have yet to come.
    coming: u32,
    pause: u32,
    clock: u32,
    away: u32,
    /// What the player had before.
    ammo: Vec<u16>,
    selected: Option<WeaponKind>,
    goodies: [Option<Entity>; 2],
    /// The game this belongs to.
    game: u64,
}

#[derive(Resource, Default)]
pub struct Mayhem {
    /// Where the player has been asked.
    offer: Option<usize>,
    fight: Option<Fight>,
    /// What a dead player gets back in front of the hospital.
    owed: Option<(Vec<u16>, u64)>,
}

/// How far a mission has come at a wave, 0 to 1.
fn share(wave: u32, waves: Option<u32>) -> f32 {
    match waves {
        Some(waves) => wave as f32 / waves as f32,
        None => (wave as f32 / ENDLESS_WORST).min(1.0),
    }
}

/// How many guns the player has in a wave. The first has none.
fn guns(wave: u32, waves: Option<u32>) -> usize {
    let every = waves.map_or(ENDLESS_GUN, |waves| waves / 10).max(1);
    ((wave.saturating_sub(1) / every) as usize).min(GUNS.len())
}

/// How many of the gang make up a wave.
fn crowd(wave: u32) -> u32 {
    (2 + wave / 2).min(12)
}

/// What one of them carries.
fn gun_of_gang(share: f32, rng: &mut impl Rng) -> Option<WeaponKind> {
    let choices: &[Option<WeaponKind>] = match share {
        s if s <= 0.2 => &[None],
        s if s <= 0.4 => &[None, Some(WeaponKind::Pistol)],
        s if s <= 0.6 => &[None, Some(WeaponKind::Pistol), Some(WeaponKind::Uzi)],
        s if s <= 0.8 => &[Some(WeaponKind::Pistol), Some(WeaponKind::Uzi), Some(WeaponKind::Shotgun)],
        _ => &[Some(WeaponKind::Uzi), Some(WeaponKind::Shotgun), Some(WeaponKind::Ak47)],
    };
    choices[rng.gen_range(0..choices.len())]
}

fn health(share: f32) -> f32 {
    20.0 + 24.0 * share
}

/// Somewhere around the player, best out of sight.
fn doorstep(world: &CollisionWorld, here: Vec2, yaw: f32, rng: &mut impl Rng) -> Option<Vec2> {
    let mut found = None;
    for _ in 0..16 {
        let way = rng.gen_range(0.0..360.0);
        let spot = here + direction_vector(way) * rng.gen_range(NEAREST..FURTHEST);
        if blocked_at(world, spot.x, spot.y, 9.0) || world.in_sea(spot) {
            continue;
        }
        let shown = turn_between(yaw, vector_direction(spot - here)).abs() < 45.0;
        if !shown || !world.sees(here, spot) {
            return Some(spot);
        }
        found.get_or_insert(spot);
    }
    found
}

pub fn run(
    mut mayhem: ResMut<Mayhem>,
    mut jobs: ResMut<Jobs>,
    (story, place, world, began): (Res<Story>, Res<Place>, Res<CollisionWorld>, Res<Began>),
    mut scene: Scene,
) {
    let mayhem = &mut *mayhem;
    if mayhem.fight.as_ref().is_some_and(|fight| fight.game != began.count) {
        *mayhem = Mayhem::default();
        scene.send_gang_away();
    }
    if scene.crime.alive() {
        if let Some((ammo, game)) = mayhem.owed.take() {
            if game == began.count {
                scene.weapons.restore(&ammo);
            }
        }
    }
    if let Some(mut fight) = mayhem.fight.take() {
        match step(&mut fight, &mut scene, &place, &world) {
            Outcome::Goes => mayhem.fight = Some(fight),
            outcome => finish(mayhem, fight, &mut scene, outcome),
        }
    } else if scene.progress.city == City::Seaside && !place.indoors() && !story.busy() && !jobs.busy() {
        offer(mayhem, &mut scene, began.count);
    }
    jobs.elsewhere = mayhem.fight.is_some();
}

fn offer(mayhem: &mut Mayhem, scene: &mut Scene, game: u64) {
    let stage = STAGES.get(scene.progress.mayhem);
    if scene.dialogs.answer(Question::Mayhem) == Some(true) && scene.on_foot() {
        if let Some(arena) = mayhem.offer.take() {
            scene.save();
            mayhem.fight = Some(begin(arena, stage.map(|stage| stage.0), scene, game));
            return;
        }
    }
    for (number, arena) in ARENAS.iter().enumerate() {
        if !scene.on_foot() {
            scene.beacons.show(arena.marker, Glow::Orange);
            continue;
        }
        if scene.here().distance(arena.marker) < 70.0 {
            scene.notices.offer = "GANG MAYHEM".into();
        }
        if !scene.beacons.entered(arena.marker, Glow::Orange) {
            continue;
        }
        if scene.crime.wanted > 0 {
            scene.dialogs.say("Lose the police first.");
            continue;
        }
        mayhem.offer = Some(number);
        let text = match stage {
            Some((waves, reward)) => {
                format!("- GANG MAYHEM, {} -\nSurvive {waves} waves of the West Gang.\nReward {reward}$\nStart?", arena.name)
            }
            None => format!(
                "- GANG MAYHEM, {} -\nINFINITE MODE. Your best: {} waves\nStart?",
                arena.name, scene.progress.best_wave
            ),
        };
        scene.dialogs.ask(Question::Mayhem, text);
    }
}

fn begin(arena: usize, waves: Option<u32>, scene: &mut Scene, game: u64) -> Fight {
    let fight = Fight {
        arena,
        waves,
        wave: 0,
        coming: 0,
        pause: PAUSE,
        clock: 0,
        away: 0,
        ammo: scene.weapons.ammo().to_vec(),
        selected: scene.weapons.selected,
        goodies: [None; 2],
        game,
    };
    scene.weapons.restore(&[]);
    scene.notices.answer("GANG MAYHEM! YOU HAVE NOTHING BUT YOUR FISTS".into());
    fight
}

enum Outcome {
    Goes,
    Survived,
    Dead,
    RanAway,
}

fn step(fight: &mut Fight, scene: &mut Scene, place: &Place, world: &CollisionWorld) -> Outcome {
    if !scene.crime.alive() {
        return Outcome::Dead;
    }
    if place.indoors() {
        return Outcome::RanAway;
    }
    // This is between the player and the West Gang.
    scene.crime.forget();
    let arena = &ARENAS[fight.arena];
    let mut rng = rand::thread_rng();
    let here = scene.here();
    fight.clock += 1;
    let gang = scene.gang();
    let of = fight.waves.map_or(String::new(), |waves| format!("/{waves}"));

    let away = here.distance(arena.marker) > ARENA || !scene.on_foot();
    fight.away = if away { fight.away + 1 } else { 0 };
    if fight.away >= AWAY_STEPS {
        return Outcome::RanAway;
    }
    if away {
        scene.beacons.target = Some(arena.marker);
        let left = (AWAY_STEPS - fight.away).div_ceil(30);
        scene.notices.offer = format!("GO BACK AND FIGHT ON FOOT  {left}");
    }

    if fight.coming == 0 && gang.is_empty() {
        if fight.pause == PAUSE {
            // The end of a wave.
            if fight.wave > 0 {
                scene.audio.play(Sfx::Chime);
            }
            if fight.waves == Some(fight.wave) {
                return Outcome::Survived;
            }
            if fight.wave > 0 && fight.wave % GOODY_WAVES == 0 {
                lay_out(fight, scene, world, here);
            }
        }
        fight.pause -= 1;
        let next = fight.wave + 1;
        scene.notices.status = format!("GANG MAYHEM   WAVE {next}{of} COMES");
        scene.notices.countdown = Some(fight.pause.div_ceil(PAUSE / 3) as usize);
        if fight.pause > 0 {
            return Outcome::Goes;
        }
        fight.pause = PAUSE;
        fight.wave = next;
        fight.coming = crowd(next);
        arm(fight, scene);
        return Outcome::Goes;
    }

    let share = share(fight.wave, fight.waves);
    if fight.coming > 0 && gang.len() < MOST_AT_ONCE && fight.clock % NEXT_ONE == 0 {
        if let Some(spot) = doorstep(world, here, scene.camera.yaw, &mut rng) {
            fight.coming -= 1;
            scene.arrive(NewPed::fighter(spot, gun_of_gang(share, &mut rng), health(share)));
        }
    }
    if fight.clock % LOST_STEPS == 0 {
        let lost: Vec<Entity> = scene
            .peds
            .iter()
            .filter(|(_, ped)| ped.alive() && ped.on_post())
            .filter(|(_, ped)| ped.position.distance(here) > LOST && !world.sees(ped.position, here))
            .map(|(entity, _)| entity)
            .collect();
        for entity in lost {
            scene.dismiss(entity);
            fight.coming += 1;
        }
    }
    let left = fight.coming as usize + gang.len();
    scene.notices.status = format!("GANG MAYHEM   WAVE {}{of}   LEFT {left}", fight.wave);
    scene.notices.enemies.extend(gang);
    Outcome::Goes
}

/// A new gun now and then, and full pockets for every wave.
fn arm(fight: &Fight, scene: &mut Scene) {
    let had = guns(fight.wave.saturating_sub(1), fight.waves);
    let has = guns(fight.wave, fight.waves);
    for (kind, _) in &GUNS[..has] {
        scene.weapons.top_up(*kind);
    }
    if let Some((kind, name)) = GUNS[..has].last().filter(|_| has > had) {
        scene.weapons.selected = Some(*kind);
        scene.audio.play(Sfx::WeaponPickup);
        scene.notices.answer(format!("NEW GUN: {name}"));
    }
}

/// Health and armour from Crimelife 2 near the player, unless there are some.
fn lay_out(fight: &mut Fight, scene: &mut Scene, world: &CollisionWorld, here: Vec2) {
    let free = |way: f32| {
        [70.0, 50.0, 100.0]
            .into_iter()
            .flat_map(|far| (0..8).map(move |turn| (far, turn)))
            .map(|(far, turn)| here + direction_vector(way + turn as f32 * 45.0) * far)
            .find(|at| !blocked_at(world, at.x, at.y, 8.0) && world.sees(here, *at) && !world.in_sea(*at))
    };
    let mut laid = false;
    for (number, goody) in [Goody::Health, Goody::Armor].into_iter().enumerate() {
        let lies = fight.goodies[number].is_some_and(|it| scene.commands.get_entity(it).is_ok());
        let way = scene.camera.yaw + if number == 0 { 25.0 } else { -25.0 };
        if let Some(at) = free(way).filter(|_| !lies) {
            fight.goodies[number] = Some(scene.lay_out(goody, at));
            laid = true;
        }
    }
    if laid {
        scene.notices.answer("HEALTH AND ARMOR FOR YOU".into());
    }
}

fn finish(mayhem: &mut Mayhem, fight: Fight, scene: &mut Scene, outcome: Outcome) {
    scene.send_gang_away();
    let survived = fight.wave.saturating_sub(1);
    let endless = fight.waves.is_none();
    if endless {
        scene.progress.best_wave = scene.progress.best_wave.max(survived);
    }
    if let Outcome::Dead = outcome {
        // The hospital takes every weapon; it gives these back.
        mayhem.owed = Some((fight.ammo, fight.game));
    } else {
        scene.weapons.restore(&fight.ammo);
        scene.weapons.selected = fight.selected;
    }
    match outcome {
        Outcome::Survived => {
            let stage = scene.progress.mayhem;
            scene.progress.mayhem = stage + 1;
            if stage + 1 == STAGES.len() {
                scene.notices.answer("GANG MAYHEM: INFINITE MODE UNLOCKED".into());
            } else {
                scene.notices.answer(format!("NEXT: GANG MAYHEM WITH {} WAVES", STAGES[stage + 1].0));
            }
            scene.pass(STAGES[stage].1);
        }
        _ if endless => {
            let reward = survived * ENDLESS_REWARD;
            scene.crime.money += reward;
            scene.notices.answer(format!("YOU SURVIVED {survived} WAVES: ${reward}"));
            if !matches!(outcome, Outcome::Dead) {
                scene.save();
            }
        }
        _ => scene.notices.answer("GANG MAYHEM FAILED".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::town_collision;

    #[test]
    fn one_begins_with_fists_and_ends_with_every_gun() {
        for (waves, _) in STAGES {
            let all: Vec<usize> = (1..=waves).map(|wave| guns(wave, Some(waves))).collect();
            assert_eq!((all[0], *all.last().unwrap()), (0, GUNS.len()), "{waves}");
            assert!(all.windows(2).all(|two| two[1] == two[0] || two[1] == two[0] + 1));
        }
        assert_eq!((guns(1, None), guns(4, None), guns(1000, None)), (0, 1, GUNS.len()));
    }

    #[test]
    fn the_gang_gets_better_guns_and_more_people() {
        let mut rng = rand::thread_rng();
        for (waves, _) in STAGES {
            for _ in 0..50 {
                assert_eq!(gun_of_gang(share(1, Some(waves)), &mut rng), None);
                let last = gun_of_gang(share(waves, Some(waves)), &mut rng);
                assert!(!matches!(last, None | Some(WeaponKind::Pistol)));
            }
        }
        assert!((1..200).all(|wave| crowd(wave) <= crowd(wave + 1) && crowd(wave) <= 12));
        assert!(share(9999, None) == 1.0 && health(1.0) > health(0.1));
    }

    /// Everybody can walk to the markers, and the gang finds places to come from.
    #[test]
    fn the_arenas_are_open_ground() {
        let world = town_collision();
        let mut rng = rand::thread_rng();
        for arena in &ARENAS {
            let at = arena.marker;
            for turn in 0..8 {
                let spot = at + direction_vector(turn as f32 * 45.0) * 20.0;
                assert!(!blocked_at(&world, spot.x, spot.y, 8.0), "{}", arena.name);
            }
            assert!(crate::roads::distance_to_street(at) > 45.0, "{} is on a street", arena.name);
            let mut ways = crate::paths::Ways::default();
            ways.find(at, &world, &[]);
            let mut reached = 0;
            for _ in 0..40 {
                let spot = doorstep(&world, at, 0.0, &mut rng).expect(arena.name);
                let far = spot.distance(at);
                assert!((NEAREST - 1.0..FURTHEST + 1.0).contains(&far));
                reached += usize::from(!ways.route(spot).is_empty());
            }
            println!("{}: {reached} of 40 find a way", arena.name);
            assert!(reached >= 34, "{}: {reached}", arena.name);
        }
    }
}
