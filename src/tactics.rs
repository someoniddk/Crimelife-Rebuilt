//! How those with guns fight: they take cover behind cars and corners, go
//! around the player's side, and throw themselves out of the way of rockets
//! and grenades. The user's wish: in the original they walk up and shoot.
//!
//! `npcs.rs` carries out what is decided here.

use bevy::prelude::*;
use rand::Rng;

use crate::aim::{self, Marksman};
use crate::npcs::Crew;
use crate::paths::Around;
use crate::physics::{direction_vector, turn_between, vector_direction};
use crate::player::Roll;
use crate::vehicles::Vehicle;
use crate::world::CollisionWorld;

/// How far they go to get behind something.
const REACH: f32 = 230.0;
/// Between their middle and the bodywork they crouch behind.
const GAP: f32 = 9.0;
/// Something this high hides somebody who keeps their head down.
const HIDES: f32 = 20.5;
/// Over a car up to this high they can shoot on their feet.
const SHOOTS_OVER: f32 = 30.0;
/// Whoever is this close to what they are after needs no cover.
const TOO_CLOSE: f32 = 70.0;
/// Between two who hide.
const ELBOW_ROOM: f32 = 22.0;
/// A car this badly damaged will soon blow up.
const SMOKING: f32 = 30.0;
/// They stand up for so many steps at most, if they get no shot.
const LOOKS: u32 = 50;
/// They give up on a way after so many steps.
const PATIENCE: u32 = 150;
/// Steps until somebody rolls again.
const WINDED: u32 = 45;
/// Lying low, bullets above this go over them.
pub const LOW: f32 = 22.0;

/// Whom somebody is after right now.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub at: Vec2,
    pub chest: Vec3,
    /// Crouches, and is harder to hit.
    pub low: bool,
}

/// A place to hide from somebody, and the one to shoot from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub at: Vec2,
    pub peek: Vec2,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Act {
    /// Straight at them, as in the original.
    #[default]
    Advance,
    /// To a place to hide, and there.
    Cover { spot: Spot, path: Vec<Vec2>, up: bool, steps: u32, rounds: u32 },
    /// Around their side.
    Flank { path: Vec<Vec2>, steps: u32 },
}

/// What sends them to the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Danger {
    /// Somebody points a rocket launcher at them. To hide is better than to
    /// roll.
    Aimed,
    /// A rocket or a shell comes their way.
    Rocket,
    /// A grenade or a petrol bomb lies there or comes down.
    Grenade,
}

#[derive(Clone, Copy, Debug)]
struct Alarm {
    danger: Danger,
    /// Steps until they have understood.
    after: u32,
    /// The way it comes, or away from it.
    way: Vec2,
    /// Which side of that they are on.
    off: Vec2,
}

#[derive(Default)]
pub struct Tactics {
    pub act: Act,
    /// Steps until they think again.
    think: u32,
    roll: Option<Roll>,
    winded: u32,
    alarm: Option<Alarm>,
    /// Steps in which they still get up or down.
    pub shifting: u32,
    /// The friend of the player they are after, and until when that holds.
    pub foe: Option<Entity>,
    look: u32,
    /// A friend of the player has shot at them.
    irked: bool,
}

/// What others of theirs do, so that not all do the same.
#[derive(Default)]
pub struct Comrades {
    /// Places taken or about to be taken.
    pub spots: Vec<Vec2>,
    pub flanking: usize,
    pub fighting: usize,
}

/// What to do in this step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    /// As it was before there were tactics.
    CloseIn,
    /// Go there; the gun has to wait.
    Run(Vec2),
    /// Stay down.
    Duck,
    /// Up, and to this place, to fire.
    Shoot(Vec2),
    Roll(Vec2),
}

impl Tactics {
    pub fn rolling(&self) -> Option<Roll> {
        self.roll
    }

    /// Behind something with the head down.
    pub fn ducking(&self) -> bool {
        matches!(&self.act, Act::Cover { path, up: false, .. } if path.is_empty())
    }

    pub fn flanking(&self) -> bool {
        matches!(self.act, Act::Flank { .. })
    }

    /// On the way somewhere, not fighting.
    pub fn runs(&self) -> bool {
        match &self.act {
            Act::Cover { path, .. } | Act::Flank { path, .. } => !path.is_empty(),
            Act::Advance => false,
        }
    }

    pub fn low(&self) -> bool {
        self.roll.is_some() || self.ducking()
    }

    /// The place they hide at or run to.
    pub fn spot(&self) -> Option<Vec2> {
        match &self.act {
            Act::Cover { spot, .. } => Some(spot.at),
            _ => None,
        }
    }

    /// The fight is over, or somebody lost sight of them.
    pub fn stand_down(&mut self) {
        (self.act, self.alarm, self.roll) = (Act::Advance, None, None);
        (self.foe, self.irked) = (None, false);
    }

    /// Something flies at them, or lies there about to go off. They do not
    /// always notice in time.
    pub fn warn(&mut self, danger: Danger, way: Vec2, off: Vec2, who: Marksman, rng: &mut impl Rng) {
        let aimed = danger == Danger::Aimed;
        if self.alarm.is_some() || self.winded > 0 || self.roll.is_some() {
            return;
        }
        if aimed && self.act != Act::Advance {
            return;
        }
        if rng.gen_bool(alertness(who)) {
            let after = if aimed { rng.gen_range(6..16) } else { rng.gen_range(1..4) };
            self.alarm = Some(Alarm { danger, after, way, off });
        } else {
            // Missed it; not another chance in every step.
            self.winded = WINDED;
        }
    }

    pub fn shot_at_by_friend(&mut self) {
        (self.irked, self.look) = (true, 0);
    }

    /// Whom to go for: the player, or a friend of theirs who is in sight.
    pub fn choose_foe(
        &mut self,
        here: Vec2,
        player: Vec2,
        friends: &[(Entity, Vec2)],
        world: &CollisionWorld,
        rng: &mut impl Rng,
    ) {
        let near = |at: Vec2| at.distance(here) < aim::RANGE && world.sees(here, at);
        self.foe = self.foe.filter(|foe| friends.iter().any(|(who, at)| who == foe && near(*at)));
        self.look = self.look.saturating_sub(1);
        if self.look > 0 || friends.is_empty() {
            return;
        }
        self.look = rng.gen_range(60..130);
        let closest = friends
            .iter()
            .filter(|(_, at)| near(*at))
            .min_by(|one, other| one.1.distance(here).total_cmp(&other.1.distance(here)));
        let chance = match closest {
            None => 0.0,
            _ if std::mem::take(&mut self.irked) => 0.8,
            Some((_, at)) if at.distance(here) < player.distance(here) => 0.55,
            Some(_) => 0.25,
        };
        let foe = closest.filter(|_| rng.gen_bool(chance)).map(|foe| foe.0);
        if foe != self.foe {
            self.foe = foe;
            // Whoever they hid from is not the one that matters now.
            self.act = Act::Advance;
        }
    }

    /// One step. `heavy`: the target has something that blows up.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        here: Vec2,
        target: Target,
        who: Marksman,
        heavy: bool,
        around: &Around,
        comrades: &mut Comrades,
        rng: &mut impl Rng,
    ) -> Move {
        self.winded = self.winded.saturating_sub(1);
        self.think = self.think.saturating_sub(1);
        if let Some(roll) = &mut self.roll {
            if !roll.go_on() {
                self.roll = None;
                self.think = 0;
            }
        }
        if let Some(alarm) = &mut self.alarm {
            if alarm.after > 0 {
                alarm.after -= 1;
            } else {
                let alarm = self.alarm.take().unwrap();
                if alarm.danger == Danger::Aimed && self.hide(here, target, around, comrades) {
                    self.winded = WINDED;
                } else if let Some(way) = way_out(here, &alarm, around) {
                    self.roll = Some(Roll::new(way));
                    self.winded = WINDED;
                    self.act = Act::Advance;
                }
            }
        }
        if let Some(roll) = self.roll {
            return Move::Roll(roll.velocity());
        }
        let distance = here.distance(target.at);
        if self.act == Act::Advance {
            self.decide(here, target, distance, who, heavy, around, comrades, rng);
        }
        let act = self.carry_on(here, target, distance, around, rng);
        if self.act == Act::Advance && act != Move::CloseIn {
            return Move::CloseIn;
        }
        act
    }

    fn hide(&mut self, here: Vec2, target: Target, around: &Around, comrades: &mut Comrades) -> bool {
        let Some((spot, path)) = find_cover(here, target.at, around, &comrades.spots) else {
            return false;
        };
        comrades.spots.push(spot.at);
        self.act = Act::Cover { spot, path, up: false, steps: PATIENCE, rounds: 0 };
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn decide(
        &mut self,
        here: Vec2,
        target: Target,
        distance: f32,
        who: Marksman,
        heavy: bool,
        around: &Around,
        comrades: &mut Comrades,
        rng: &mut impl Rng,
    ) {
        if self.think > 0 {
            return;
        }
        self.think = rng.gen_range(30..80);
        if distance < TOO_CLOSE || distance > aim::RANGE || !around.world.sees(here, target.at) {
            return;
        }
        let (mut hides, mut goes_around) = habits(who);
        let few = comrades.flanking * 3 < comrades.fighting.max(1);
        if shielded(around.cars, here, target.at) {
            // From here there is nothing to hit.
            goes_around += 0.4;
        }
        if heavy {
            (hides, goes_around) = (0.95, goes_around * 0.3);
        }
        if few && rng.gen_bool(f64::min(goes_around, 0.95)) {
            if let Some(path) = way_around(here, target.at, around, rng) {
                comrades.flanking += 1;
                self.act = Act::Flank { path, steps: PATIENCE };
                return;
            }
        }
        if rng.gen_bool(hides) {
            self.hide(here, target, around, comrades);
        }
    }

    fn carry_on(
        &mut self,
        here: Vec2,
        target: Target,
        distance: f32,
        around: &Around,
        rng: &mut impl Rng,
    ) -> Move {
        match &mut self.act {
            Act::Advance => Move::CloseIn,
            Act::Flank { path, steps } => {
                *steps = steps.saturating_sub(1);
                follow(path, here);
                match path.first() {
                    Some(next) if *steps > 0 => Move::Run(*next),
                    _ => {
                        // There; now for something to hide behind.
                        (self.act, self.think) = (Act::Advance, rng.gen_range(10..35));
                        Move::CloseIn
                    }
                }
            }
            Act::Cover { spot, path, up, steps, rounds } => {
                *steps = steps.saturating_sub(1);
                if !path.is_empty() {
                    follow(path, here);
                    if path.is_empty() {
                        (*up, *steps, self.shifting) = (false, rng.gen_range(15..45), 14);
                        return Move::Duck;
                    }
                    if *steps > 0 {
                        return Move::Run(path[0]);
                    }
                    (self.act, self.think) = (Act::Advance, 30);
                    return Move::CloseIn;
                }
                let useless = distance < TOO_CLOSE
                    || distance > aim::RANGE + 40.0
                    || here.distance(spot.at) > 80.0
                    || !still_hides(*spot, target.at, around);
                if useless || *rounds == 0 && *steps == 0 && *up {
                    self.shifting = 14;
                    (self.act, self.think) = (Act::Advance, rng.gen_range(10..30));
                    return Move::CloseIn;
                }
                if *steps == 0 {
                    *up = !*up;
                    self.shifting = 14;
                    *steps = if *up { LOOKS } else { rng.gen_range(25..65) };
                    if !*up {
                        *rounds += 1;
                        if *rounds >= 3 && rng.gen_bool(0.4) {
                            // Long enough in one place.
                            (self.act, self.think) = (Act::Advance, 0);
                            return Move::CloseIn;
                        }
                    }
                }
                if *up { Move::Shoot(spot.peek) } else { Move::Duck }
            }
        }
    }

    /// Has fired what there was to fire, and goes down again soon.
    pub fn fired(&mut self) {
        if let Act::Cover { up: true, steps, rounds, .. } = &mut self.act {
            *steps = (*steps).min(8);
            *rounds = (*rounds).max(1);
        }
    }

    /// Just got up to shoot.
    pub fn just_up(&self) -> bool {
        matches!(self.act, Act::Cover { up: true, steps: LOOKS, .. })
    }
}

/// How likely somebody sees a rocket or grenade in time.
fn alertness(who: Marksman) -> f64 {
    match who {
        Marksman::Law(Crew::Army) => 0.8,
        Marksman::Law(Crew::Fbi) => 0.7,
        Marksman::Law(Crew::Cop) => 0.6,
        Marksman::Gang => 0.5,
        Marksman::Townsman => 0.35,
    }
}

/// How much they like to hide, and to go around.
fn habits(who: Marksman) -> (f64, f64) {
    match who {
        Marksman::Law(Crew::Army) => (0.65, 0.45),
        Marksman::Law(Crew::Fbi) => (0.7, 0.35),
        Marksman::Law(Crew::Cop) => (0.7, 0.3),
        Marksman::Gang => (0.6, 0.35),
        Marksman::Townsman => (0.5, 0.15),
    }
}

/// Leaves out the pieces of the way that are done.
fn follow(path: &mut Vec<Vec2>, here: Vec2) {
    let close = if path.len() > 1 { 9.0 } else { 3.0 };
    if path.first().is_some_and(|next| next.distance(here) < close) {
        path.remove(0);
    }
}

/// Bodywork between two people, as high as a chest.
pub fn shielded(cars: &[&Vehicle], from: Vec2, to: Vec2) -> bool {
    let long = from.distance(to);
    let way = (to - from).normalize_or(Vec2::X);
    cars.iter()
        .filter(|car| !car.airborne() && near_line(car, from, way, long))
        .any(|car| (1..(long / 5.0) as u32).any(|step| car.blocks(from + way * step as f32 * 5.0, HIDES)))
}

/// Whether a vehicle can touch a line at all.
fn near_line(car: &Vehicle, from: Vec2, way: Vec2, long: f32) -> bool {
    let offset = car.position - from;
    let reach = car.half.length();
    offset.perp_dot(way).abs() < reach && (-reach..long + reach).contains(&offset.dot(way))
}

/// How high the bodywork is that stands right in front of somebody at `at`
/// who hides from `threat`.
fn in_front(car: &Vehicle, at: Vec2, threat: Vec2) -> f32 {
    let way = (threat - at).normalize_or(Vec2::X);
    (1..16)
        .map(|step| at + way * step as f32 * 4.0)
        .filter(|point| car.covers(*point, 0.0))
        .map(|point| car.top(point))
        .fold(0.0, f32::max)
}

/// Stands still, will not blow up soon, and is no bike.
fn solid(car: &Vehicle) -> bool {
    car.motion.speed() < 0.5
        && car.has_deck()
        && !car.airborne()
        && !car.driven_by_player()
        && car.health > SMOKING
}

fn still_hides(spot: Spot, threat: Vec2, around: &Around) -> bool {
    !around.world.sees(spot.at, threat)
        || around
            .cars
            .iter()
            .any(|car| car.covers(spot.at, GAP + 5.0) && solid(car) && in_front(car, spot.at, threat) > HIDES)
}

/// Whether one can walk straight from one place to another.
fn clear(from: Vec2, to: Vec2, around: &Around) -> bool {
    let steps = (from.distance(to) / 6.0).ceil().max(1.0) as u32;
    (1..=steps).all(|step| {
        let at = from.lerp(to, step as f32 / steps as f32);
        !around.walled(from, at)
    })
}

/// Straight there, or around the corners of whatever car is in between.
fn route(from: Vec2, to: Vec2, around: &Around) -> Option<Vec<Vec2>> {
    if clear(from, to, around) {
        return Some(vec![to]);
    }
    let long = from.distance(to);
    let way = (to - from).normalize_or(Vec2::X);
    let car = around
        .cars
        .iter()
        .filter(|car| !car.airborne() && near_line(car, from, way, long))
        .find(|car| (1..=(long / 5.0) as u32).any(|step| car.covers(from + way * step as f32 * 5.0, 6.5)))?;
    let ahead = direction_vector(car.motion.heading) * (car.half.x + GAP + 3.0);
    let side = direction_vector(car.motion.heading - 90.0) * (car.half.y + GAP + 3.0);
    let corners = [ahead + side, side - ahead, -ahead - side, ahead - side].map(|to| car.position + to);
    let mut best: Option<(f32, Vec<Vec2>)> = None;
    let mut offer = |path: Vec<Vec2>| {
        let long = path.iter().fold((0.0, from), |(sum, last), at| (sum + last.distance(*at), *at)).0;
        if best.as_ref().is_none_or(|best| long < best.0) {
            best = Some((long, path));
        }
    };
    for number in 0..4 {
        let first = corners[number];
        if !clear(from, first, around) {
            continue;
        }
        if clear(first, to, around) {
            offer(vec![first, to]);
        }
        for next in [corners[(number + 1) % 4], corners[(number + 3) % 4]] {
            if clear(first, next, around) && clear(next, to, around) {
                offer(vec![first, next, to]);
            }
        }
    }
    best.map(|best| best.1)
}

/// The best place to hide from `threat`, and the way there.
fn find_cover(here: Vec2, threat: Vec2, around: &Around, taken: &[Vec2]) -> Option<(Spot, Vec<Vec2>)> {
    let mut spots = behind_cars(here, threat, around);
    spots.extend(behind_corners(here, threat, around));
    let free = |at: Vec2| {
        taken.iter().all(|other| other.distance(at) > ELBOW_ROOM)
            && (TOO_CLOSE + 15.0..aim::RANGE).contains(&at.distance(threat))
            && !around.walled(at, at)
            && !around.cars.iter().any(|car| car.covers(at, 6.5))
            && !around.people.iter().any(|(who, other)| *who != around.me && other.distance(at) < 14.0)
    };
    spots.retain(|(_, spot)| free(spot.at));
    spots.sort_by(|one, other| one.0.total_cmp(&other.0));
    spots.into_iter().take(6).find_map(|(_, spot)| Some((spot, route(here, spot.at, around)?)))
}

/// Each with how far it is to go.
fn behind_cars(here: Vec2, threat: Vec2, around: &Around) -> Vec<(f32, Spot)> {
    let mut spots = Vec::new();
    for car in around.cars.iter().filter(|car| solid(car) && car.position.distance(here) < REACH) {
        let ahead = direction_vector(car.motion.heading);
        let side = direction_vector(car.motion.heading - 90.0);
        let (long, wide) = (car.half.x, car.half.y);
        let along = [-0.65, -0.35, -0.1, 0.15, 0.4, 0.65].map(|part| part * long);
        let sides = along.into_iter().flat_map(|x| [(x, wide + GAP), (x, -wide - GAP)]);
        let ends = [(long + GAP, 0.0), (-long - GAP, 0.0)];
        for (x, y) in sides.chain(ends) {
            let at = car.position + ahead * x + side * y;
            let top = in_front(car, at, threat);
            if top <= HIDES {
                continue;
            }
            let peek = if top <= SHOOTS_OVER {
                Some(at)
            } else {
                sidestep(at, threat, 64.0, |peek| {
                    !car.covers(peek, 6.5)
                        && !around.walled(at, peek)
                        && around.world.sees(peek, threat)
                        && in_front(car, peek, threat) == 0.0
                })
            };
            if let Some(peek) = peek {
                spots.push((at.distance(here), Spot { at, peek }));
            }
        }
    }
    spots
}

/// To the left or the right of the line to `threat`, wherever it is closer.
fn sidestep(at: Vec2, threat: Vec2, most: f32, fits: impl Fn(Vec2) -> bool) -> Option<Vec2> {
    let side = (threat - at).normalize_or(Vec2::X).perp();
    (1..=(most / 7.0) as u32)
        .flat_map(|step| [1.0, -1.0].map(|way| at + side * way * step as f32 * 7.0))
        .find(|peek| fits(*peek))
}

fn behind_corners(here: Vec2, threat: Vec2, around: &Around) -> Vec<(f32, Spot)> {
    let world = around.world;
    let mut spots = Vec::new();
    for ring in [20.0, 45.0, 75.0, 110.0, 150.0] {
        for turn in 0..16 {
            let at = here + Vec2::from_angle(turn as f32 * std::f32::consts::TAU / 16.0) * ring;
            if around.walled(here, at) || world.sees(at, threat) {
                continue;
            }
            let peek = sidestep(at, threat, 30.0, |peek| {
                !around.walled(at, peek) && world.sees(at, peek) && world.sees(peek, threat)
            });
            if let Some(peek) = peek {
                // Rather a car, if there is one about as close.
                spots.push((ring + 25.0, Spot { at, peek }));
            }
        }
    }
    spots
}

/// In a bow around `threat` to where their side is open.
fn way_around(here: Vec2, threat: Vec2, around: &Around, rng: &mut impl Rng) -> Option<Vec<Vec2>> {
    let from = vector_direction(here - threat);
    let distance = here.distance(threat).clamp(120.0, 230.0);
    let first = if rng.gen_bool(0.5) { 1.0 } else { -1.0 };
    for far in [distance, distance + 45.0] {
        for side in [first, -first] {
            for turns in [4, 3, 2] {
                let bow: Vec<Vec2> = (1..=turns)
                    .map(|turn| threat + direction_vector(from + side * turn as f32 * 28.0) * far)
                    .collect();
                let mut last = here;
                let free = bow.iter().all(|next| {
                    let free = clear(last, *next, around);
                    last = *next;
                    free
                });
                if free && around.world.sees(last, threat) {
                    return Some(bow);
                }
            }
        }
    }
    None
}

/// Where to roll: across the way of a rocket, or away from a grenade.
fn way_out(here: Vec2, alarm: &Alarm, around: &Around) -> Option<Vec2> {
    let ahead = vector_direction(alarm.way);
    let to_side = |turn: f32| direction_vector(ahead + turn);
    let side = if to_side(90.0).dot(alarm.off) >= 0.0 { 1.0 } else { -1.0 };
    let turns = if alarm.danger != Danger::Grenade { [90.0, -90.0, 115.0, -115.0, 180.0] } else { [0.0, 40.0, -40.0, 80.0, -80.0] };
    turns
        .into_iter()
        .map(|turn| to_side(side * turn))
        .find(|way| clear(here, here + *way * 85.0, around))
}

/// Whether somebody at `here` looks at `there`, give or take some degrees.
pub fn points_at(here: Vec2, looks: f32, there: Vec2, within: f32) -> bool {
    turn_between(looks, vector_direction(there - here)).abs() < within
}
