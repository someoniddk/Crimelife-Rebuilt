//! "Gang Mayhem", a side mission that is not in the original: the West Gang
//! comes in waves, at the train station, on the basketball court and where the
//! truck of the player's father stands. First ten waves, then thirty, fifty and
//! a hundred, and after that without an end.
//!
//! One begins with bare hands and gets better guns from wave to wave, and so do
//! they. The player's own weapons are put aside until it is over.
//!
//! All this happens inside a box of blue light. Every few waves it moves on to
//! another place, and the player has to go along with it.

use bevy::prelude::*;
use rand::Rng;

use crate::audio::Sfx;
use crate::beacons::Glow;
use crate::cities::City;
use crate::dialog::Question;
use crate::interiors::Place;
use crate::jobs::Jobs;
use crate::library::Library;
use crate::missions::Story;
use crate::modelfmt::{build_mesh, gm_to_bevy};
use crate::npcs::NewPed;
use crate::paths::Ways;
use crate::physics::{direction_vector, turn_between, vector_direction};
use crate::pickups::Goody;
use crate::player::blocked_at;
use crate::progress::Began;
use crate::scene::Scene;
use crate::steps::Stepped;
use crate::textures::Tiles;
use crate::weapons::WeaponKind;
use crate::world::CollisionWorld;

struct Arena {
    name: &'static str,
    marker: Vec2,
    /// Where the blue box goes from there, one after the other, and back again.
    stops: [Vec2; 3],
}

const ARENAS: [Arena; 3] = [
    Arena {
        name: "TRAIN STATION",
        marker: Vec2::new(1400.0, 1300.0),
        stops: [Vec2::new(600.0, 2020.0), Vec2::new(320.0, 1420.0), Vec2::new(440.0, 780.0)],
    },
    Arena {
        name: "BASKETBALL COURT",
        marker: Vec2::new(5750.0, 3800.0),
        stops: [Vec2::new(5110.0, 4480.0), Vec2::new(4670.0, 4000.0), Vec2::new(5030.0, 3320.0)],
    },
    Arena {
        name: "DAD'S OLD TRUCK",
        marker: Vec2::new(4736.0, 4816.0),
        stops: [Vec2::new(4216.0, 5136.0), Vec2::new(4256.0, 4576.0), Vec2::new(4536.0, 4016.0)],
    },
];

impl Arena {
    /// The place of the box after it has moved so many times.
    fn stop(&self, moves: usize) -> Vec2 {
        match moves % 4 {
            0 => self.marker,
            number => self.stops[number - 1],
        }
    }
}

/// From the middle of the box to its walls, and how high the light reaches.
const BOX: f32 = 290.0;
const LIGHT: f32 = 110.0;
/// Pictures on each wall, and how much of one is used, so that its bottom does
/// not shine through at the top.
const PANES: f32 = 8.0;
const PANE: [f32; 2] = [0.02, 0.97];
const WALL: &str = "mayhem_wall";
/// How fast the box moves, while they fight and between two waves.
const BOX_FIGHTS: f32 = 1.4;
const BOX_MOVES: f32 = 3.6;
/// Squares of the map looked at in a step for its way.
const LOOKS: usize = 900;

/// Where they are, for the map.
#[cfg(test)]
pub fn markers() -> impl Iterator<Item = Vec2> {
    ARENAS.iter().map(|arena| arena.marker)
}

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
/// Whoever leaves the blue box for so many steps has run away.
const AWAY_STEPS: u32 = 300;

struct Fight {
    arena: usize,
    zone: Zone,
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

/// The blue box.
struct Zone {
    at: Vec2,
    /// How often it has moved, and the way that is still ahead of it.
    moves: usize,
    way: Vec<Vec2>,
    /// To the next place, looked for while it stands still.
    ways: Ways,
}

impl Zone {
    fn new(arena: &Arena) -> Self {
        Self { at: arena.marker, moves: 0, way: Vec::new(), ways: Ways::default() }
    }

    fn holds(&self, at: Vec2) -> bool {
        let off = (at - self.at).abs();
        off.x <= BOX && off.y <= BOX
    }

    fn moving(&self) -> bool {
        !self.way.is_empty()
    }

    /// Set off for the next place.
    fn go(&mut self, arena: &Arena, world: &CollisionWorld) {
        let next = arena.stop(self.moves + 1);
        while !self.ways.knows(next) {
            self.ways.renew(next, world, &[], &[], LOOKS);
        }
        self.way = self.ways.route(self.at);
        self.way.push(next);
        self.way.reverse();
        self.moves += 1;
    }

    /// `true` in the step in which it arrives.
    fn step(&mut self, arena: &Arena, world: &CollisionWorld, speed: f32) -> bool {
        if !self.moving() {
            let next = arena.stop(self.moves + 1);
            if !self.ways.knows(next) {
                self.ways.renew(next, world, &[], &[], LOOKS);
            }
            return false;
        }
        let mut left = speed;
        while let Some(to) = self.way.last().copied() {
            let far = self.at.distance(to);
            if far > left {
                self.at += (to - self.at) / far * left;
                return false;
            }
            left -= far;
            self.at = to;
            self.way.pop();
        }
        true
    }
}

/// After how many waves the box moves on.
fn waves_in_a_place(waves: Option<u32>) -> u32 {
    waves.map_or(4, |waves| (waves / 10).clamp(2, 5))
}

/// Whether it moves on as this wave begins.
fn moves_on(wave: u32, waves: Option<u32>) -> bool {
    wave > 1 && (wave - 1) % waves_in_a_place(waves) == 0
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
    // This is between the player and the West Gang.
    if scene.crime.truce() != jobs.elsewhere {
        scene.crime.set_truce(jobs.elsewhere);
    }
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
        zone: Zone::new(&ARENAS[arena]),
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
    scene.crime.set_truce(true);
    scene.notices.answer("GANG MAYHEM! YOU HAVE NOTHING BUT YOUR FISTS. STAY IN THE BLUE BOX".into());
    fight
}

enum Outcome {
    Goes,
    Survived,
    Dead,
    RanAway,
}

fn step(fight: &mut Fight, scene: &mut Scene, place: &Place, world: &CollisionWorld) -> Outcome {
    if scene.crime.is_down() {
        // A friend may still come.
        scene.notices.zone = Some((fight.zone.at, BOX));
        let gang = scene.gang();
        scene.notices.enemies.extend(gang);
        return Outcome::Goes;
    }
    if !scene.crime.alive() {
        return Outcome::Dead;
    }
    if place.indoors() {
        return Outcome::RanAway;
    }
    let arena = &ARENAS[fight.arena];
    let mut rng = rand::thread_rng();
    let here = scene.here();
    fight.clock += 1;
    let gang = scene.gang();
    let of = fight.waves.map_or(String::new(), |waves| format!("/{waves}"));

    let quiet = fight.coming == 0 && gang.is_empty();
    let speed = if quiet { BOX_MOVES } else { BOX_FIGHTS };
    if fight.zone.step(arena, world, speed) {
        scene.audio.play(Sfx::Chime);
        scene.notices.answer("STAY HERE. DO NOT LEAVE THE BLUE BOX".into());
    }
    let zone = &fight.zone;
    scene.notices.zone = Some((zone.at, BOX));
    let moving = zone.moving();
    scene.notices.hint = if moving {
        "The blue box is moving. Go along with it!".into()
    } else {
        "Stay inside the blue box.".into()
    };

    let away = !zone.holds(here) || !scene.on_foot();
    fight.away = if away { fight.away + 1 } else { 0 };
    if fight.away >= AWAY_STEPS {
        return Outcome::RanAway;
    }
    if away {
        scene.beacons.target = Some(fight.zone.at);
        let left = (AWAY_STEPS - fight.away).div_ceil(30);
        scene.notices.offer = format!("GO BACK INTO THE BLUE BOX ON FOOT  {left}");
    } else if moving {
        scene.beacons.target = Some(arena.stop(fight.zone.moves));
    }

    if quiet {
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
        let next = fight.wave + 1;
        if moving {
            // They wait until the box is there, and the player in it.
            fight.pause = PAUSE - 1;
            scene.notices.status = format!("GANG MAYHEM   ON TO WAVE {next}{of}");
            return Outcome::Goes;
        }
        fight.pause -= 1;
        scene.notices.status = format!("GANG MAYHEM   WAVE {next}{of} COMES");
        scene.notices.countdown = Some(fight.pause.div_ceil(PAUSE / 3) as usize);
        if fight.pause > 0 {
            return Outcome::Goes;
        }
        fight.pause = PAUSE;
        fight.wave = next;
        fight.coming = crowd(next);
        arm(fight, scene);
        if moves_on(next, fight.waves) {
            fight.zone.go(arena, world);
            scene.notices.answer("THE BLUE BOX MOVES ON. GO WITH IT!".into());
        }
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

/// The four walls of light, below one middle.
#[derive(Component)]
pub(crate) struct Walls;

/// One wall, its picture side by side a few times.
fn wall() -> Mesh {
    let [top, bottom] = PANE;
    build_mesh(
        vec![[-BOX, LIGHT, 0.0], [BOX, LIGHT, 0.0], [BOX, 0.0, 0.0], [-BOX, 0.0, 0.0]],
        vec![[0.0, top], [PANES, top], [PANES, bottom], [0.0, bottom]],
        vec![0, 2, 1, 0, 3, 2],
    )
}

pub fn setup_walls(mut commands: Commands, mut library: Library, mut tiles: ResMut<Tiles>) {
    tiles.0.insert(WALL.into());
    let mesh = library.meshes.add(wall());
    let light = library.blended(WALL);
    let still = Transform::default();
    commands
        .spawn((Walls, Stepped::new(still), still, Visibility::Hidden))
        .with_children(|walls| {
            for turn in 0..4 {
                let turn = Quat::from_rotation_y((turn as f32 * 90.0).to_radians());
                walls.spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(light.clone()),
                    Transform::from_translation(turn * Vec3::Z * BOX).with_rotation(turn),
                ));
            }
        });
}

/// Put the walls where the box is.
pub fn show_walls(
    mayhem: Res<Mayhem>,
    began: Res<Began>,
    mut walls: Query<(&mut Stepped, &mut Visibility), With<Walls>>,
) {
    let Ok((mut stepped, mut visibility)) = walls.single_mut() else { return };
    let Some(fight) = mayhem.fight.as_ref().filter(|fight| fight.game == began.count) else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    let at = Transform::from_translation(gm_to_bevy([fight.zone.at.x, fight.zone.at.y, 0.5]));
    if visibility.set_if_neq(Visibility::Visible) {
        stepped.jump(at);
    } else {
        stepped.set(at);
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

    /// It gets everywhere on ground where people can walk along.
    #[test]
    fn the_blue_box_moves_from_place_to_place_and_back() {
        let world = town_collision();
        for arena in &ARENAS {
            let mut zone = Zone::new(arena);
            for moves in 1..=4 {
                for _ in 0..80 {
                    assert!(!zone.step(arena, &world, BOX_FIGHTS), "it stands still");
                }
                let from = zone.at;
                zone.go(arena, &world);
                assert!(zone.moving() && zone.way.len() > 3, "{}: no way to {moves}", arena.name);
                let (mut steps, mut walls) = (0, 0);
                loop {
                    let before = zone.at;
                    let there = zone.step(arena, &world, BOX_MOVES);
                    steps += 1;
                    assert!(zone.at.distance(before) <= BOX_MOVES + 0.01);
                    // It may cut a corner, but there is room beside it.
                    walls += usize::from(crate::player::solid_at(&world, zone.at.x, zone.at.y, 4.0));
                    if there {
                        break;
                    }
                    assert!(steps < 480, "{}: {moves} is too far away", arena.name);
                }
                assert!(walls * 5 < steps, "{}: {walls} of {steps} steps in walls", arena.name);
                assert_eq!(zone.at, arena.stop(moves));
                assert!(zone.at.distance(from) > 400.0);
                assert!(zone.holds(zone.at + BOX * 0.99) && !zone.holds(zone.at + Vec2::X * (BOX + 1.0)));
                // Room to fight.
                let spots = (-6..=6).flat_map(|x| (-6..=6).map(move |y| Vec2::new(x as f32, y as f32) * 40.0));
                let free = spots.filter(|off| !blocked_at(&world, (zone.at + *off).x, (zone.at + *off).y, 8.0)).count();
                assert!(free > 100, "{} {moves}: {free} of 169", arena.name);
            }
            assert_eq!(zone.at, arena.marker);
        }
    }

    #[test]
    fn it_moves_a_few_times_in_every_stage() {
        for (waves, _) in STAGES {
            let moves = (1..=waves).filter(|wave| moves_on(*wave, Some(waves))).count();
            assert!((4..=20).contains(&moves), "{waves}: {moves}");
            assert!(!moves_on(1, Some(waves)));
        }
        assert!((1..40).any(|wave| moves_on(wave, None)));
    }

    #[test]
    fn its_light_fades_upwards() {
        let file = crate::modelfmt::asset_root().join(format!("textures/{WALL}.png"));
        let picture = image::open(file).unwrap().to_rgba8();
        let row = |y: u32| (0..64).map(|x| picture.get_pixel(x, y).0[3] as u32).sum::<u32>() / 64;
        assert!(row(1) < 10 && row(32) > 30 && row(61) > 150);
        assert!((1..45).all(|y| row(y) <= row(y + 16)));
    }
}
