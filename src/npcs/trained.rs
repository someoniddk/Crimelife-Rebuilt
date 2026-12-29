//! People whom the trainer has put there, `trainer.rs`: ordinary ones,
//! companions who follow the player and fight for them, and some without a
//! mind of their own, who stand there whatever happens to them.

use super::*;
use crate::backup::{Backup, LESS_URGENT};
use crate::companions::{at_their_side, rhythm, turns_up};

/// Of companions, who have to bear more than others.
const HEALTH: f32 = 70.0;
/// They see whoever is after the player from here, shoot from this close, and
/// go no further away from the player.
const SEES: f32 = 330.0;
const RANGE: f32 = 170.0;
const LEASH: f32 = 300.0;
/// How far behind the player the first of them stays, and each one after.
const CLOSE: f32 = 46.0;
const NEXT_ONE: f32 = 11.0;
const FURTHEST: f32 = 130.0;
const SETS_OFF: f32 = 30.0;
/// Further from the player than this, or stuck for so many steps, they turn up
/// again nearby.
const LEFT_BEHIND: f32 = 620.0;
const STUCK: u32 = 75;
const NEARBY: [f32; 2] = [80.0, 210.0];
/// Change of speed in one step.
const PUSH_OFF: f32 = 1.8;
/// Of their fists.
const DAMAGE: f32 = 7.0;
/// Squares of the map looked at in a step, for the way to the player.
pub const PACE: usize = 700;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mind {
    /// Lives like everybody else.
    #[default]
    Own,
    /// Follows the player and fights whoever is after them.
    Companion,
    /// Stands there.
    Blank,
}

impl Mind {
    pub const ALL: [Self; 3] = [Self::Companion, Self::Own, Self::Blank];
}

/// Somebody whom the trainer has put there.
#[derive(Clone, Copy, Debug, Default)]
pub struct Trained {
    pub mind: Mind,
    /// Counts them in order, to tell the oldest.
    pub number: u64,
    /// Whom a companion fights.
    foe: Option<Entity>,
    /// Steps until the next shot, and shots left until a pause.
    trigger: u32,
    burst: u32,
    walks: bool,
    stuck: u32,
    nearest: f32,
}

/// Somebody companions fight.
#[derive(Clone, Copy)]
pub struct Foe {
    who: Entity,
    at: Vec2,
    /// Behind something.
    low: bool,
    /// Bullets are for those who are after the player for good.
    shoot: bool,
    /// Not after the player, but the player shoots at them, see `backup.rs`.
    pub chosen: bool,
}

impl Foe {
    pub fn of(who: Entity, ped: &Ped, wanted: u8) -> Option<Self> {
        let shoot = ped.attacks(wanted);
        let brawls = ped.alive() && ped.brawl > 0;
        (shoot || brawls).then_some(Self { who, at: ped.position, low: ped.lies_low(), shoot, chosen: false })
    }

    pub fn chosen(who: Entity, ped: &Ped) -> Self {
        Self { who, at: ped.position, low: ped.lies_low(), shoot: true, chosen: true }
    }
}

impl NewPed {
    /// Whom the trainer puts there.
    pub fn trained(kind: PedKind, position: Vec2, direction: f32, mind: Mind, number: u64) -> Self {
        let trained = Some(Trained { mind, number, nearest: f32::MAX, ..default() });
        let new = Self { trained, ..Self::indoors(kind, position, direction) };
        if mind == Mind::Companion { new.bearing(HEALTH) } else { new }
    }
}

impl Ped {
    pub fn trained(&self) -> Option<&Trained> {
        self.trained.as_ref()
    }

    pub fn mind(&self) -> Mind {
        self.trained.map_or(Mind::Own, |trained| trained.mind)
    }

    /// One of the player's, whom they neither hit nor bump into.
    pub fn is_companion(&self) -> bool {
        self.mind() == Mind::Companion
    }

    /// Of the law, and on duty.
    pub fn is_officer(&self) -> bool {
        self.kind.crew().is_some() && self.mind() == Mind::Own
    }

    /// A companion with a gun who has somebody in front of it.
    pub(super) fn covers_player(&self) -> bool {
        self.alive() && self.gun.is_some() && self.trained.is_some_and(|trained| trained.foe.is_some())
    }
}

/// Where the player is, for those who follow them.
pub struct Leader<'a> {
    pub at: Vec2,
    pub pace: f32,
    pub facing: f32,
    /// On foot, or in something that stands still: companions can turn up.
    pub calm: bool,
    pub ways: &'a Ways,
}

/// What a companion does in a step besides walking.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    Nothing,
    Shoots(Shot),
    Strikes(Entity, f32),
    /// Was left behind, and is there again.
    TurnsUp,
}

/// One step of a companion, the `place`th of them.
pub fn accompany(
    ped: &mut Ped,
    place: usize,
    leader: &Leader,
    foes: &[Foe],
    around: &Around,
    rng: &mut impl Rng,
) -> Deed {
    let here = ped.position;
    let Some(mut mine) = ped.trained else { return Deed::Nothing };
    let distance = here.distance(leader.at);
    let shoots = ped.gun.is_some();
    // Not somebody else in every step.
    let far = |foe: &Foe| {
        let keeps = if mine.foe == Some(foe.who) { 0.6 } else { 1.0 };
        foe.at.distance(here) * keeps * if foe.chosen { LESS_URGENT } else { 1.0 }
    };
    let foe = foes
        .iter()
        .filter(|foe| if foe.chosen { shoots && Backup::joins(place) } else { foe.shoot || !shoots })
        .filter(|foe| foe.at.distance(here) < SEES)
        .filter(|foe| distance < LEASH && around.world.sees(here, foe.at))
        .min_by(|one, other| far(one).total_cmp(&far(other)))
        .copied();
    if foe.is_some() && mine.foe.is_none() {
        // It takes a moment to draw.
        mine.trigger = 12;
    }
    mine.foe = foe.map(|foe| foe.who);
    let mut deed = Deed::Nothing;
    let mut wanted = Vec2::ZERO;
    let mut faces = None;
    let walk = |ped: &mut Ped, to: Vec2, speed: f32, ways: Option<&Ways>| {
        let way = ways.and_then(|ways| ped.waypoint.follow(ways, around.world, here, to));
        direction_vector(around.heading(here, way.unwrap_or(to), speed, way.is_some())) * speed
    };
    match foe {
        Some(foe) if shoots => {
            faces = Some(vector_direction(foe.at - here));
            if foe.at.distance(here) > RANGE {
                wanted = walk(ped, foe.at, HUNT_SPEED * 1.6, None);
            }
            mine.trigger = mine.trigger.saturating_sub(1);
            if foe.low && tactics::shielded(around.cars, here, foe.at) {
                mine.burst = 0;
            } else if mine.trigger == 0 {
                let gun = ped.gun.unwrap_or(WeaponKind::Pistol);
                let (pause, burst) = rhythm(gun);
                if mine.burst == 0 {
                    mine.burst = burst;
                }
                mine.burst -= 1;
                mine.trigger = if mine.burst > 0 { 4 } else { pause + rng.gen_range(4..18) };
                let way = (foe.at - here).normalize_or(Vec2::X);
                let miss = way.perp() * rng.gen_range(-9.0..9.0);
                let target = (foe.at + miss).extend(20.0);
                let shot = Shot::by_friend(around.me, gun, here + way * 17.0, target);
                deed = Deed::Shoots(shot.leaning_on(here, target, around.cars));
            }
        }
        Some(foe) => {
            // With their fists.
            faces = Some(vector_direction(foe.at - here));
            let near = foe.at.distance(here);
            if near > BODIES + 6.0 {
                wanted = walk(ped, foe.at, (BRAWL_SPEED * 1.5).min(near - BODIES), None);
            }
            let in_reach = near <= ped.blow.reach() && around.world.sees(here, foe.at);
            if melee::swing(ped, in_reach, false, rng).0 {
                deed = Deed::Strikes(foe.who, DAMAGE);
            }
        }
        None => {
            (ped.punch, mine.burst) = (0, 0);
            let close = (CLOSE + place as f32 * NEXT_ONE).min(FURTHEST);
            mine.walks = distance > if mine.walks { close } else { close + SETS_OFF };
            if mine.walks {
                let speed = match distance {
                    far if far > 380.0 => 10.0,
                    far if far > 220.0 => 8.2,
                    far if far > 130.0 => 6.5,
                    _ => (leader.pace + 0.4).clamp(2.2, 6.5),
                };
                wanted = walk(ped, leader.at, speed, Some(leader.ways));
            }
            let far = distance > close + SETS_OFF;
            if !far || distance < mine.nearest - 8.0 {
                (mine.nearest, mine.stuck) = (distance, 0);
            } else {
                mine.stuck += 1;
            }
            if leader.calm && (distance > LEFT_BEHIND || mine.stuck > STUCK) {
                let seen = mine.stuck > 2 * STUCK;
                let near = (leader.at, NEARBY);
                let at = turns_up(around.world, leader.ways, around.cars, near, leader.facing, seen, rng);
                let beside = || at_their_side(around.world, leader.at, leader.facing, around.people);
                if let Some(at) = at.or_else(|| seen.then(beside).flatten()) {
                    ped.position = at;
                    ped.velocity = Vec2::ZERO;
                    ped.direction = vector_direction(leader.at - at);
                    ped.waypoint = Waypoint::default();
                    (mine.stuck, mine.nearest) = (0, f32::MAX);
                    ped.trained = Some(mine);
                    return Deed::TurnsUp;
                }
            }
        }
    }
    // Nobody is at full speed from one step to the next.
    ped.velocity += (wanted - ped.velocity).clamp_length_max(PUSH_OFF);
    if wanted == Vec2::ZERO && ped.velocity.length() < 0.6 {
        ped.velocity = Vec2::ZERO;
    }
    // They make room for the player.
    if distance < BODIES + 4.0 {
        let aside = here + (here - leader.at).normalize_or(Vec2::X) * (BODIES + 4.0 - distance).min(2.5);
        if !blocked_at(around.world, aside.x, aside.y, WIDTH) {
            ped.position = aside;
        }
    }
    let goal = match faces {
        Some(way) => way,
        None if ped.velocity.length() > 0.8 => vector_direction(ped.velocity),
        None => ped.direction,
    };
    ped.direction += turn_between(ped.direction, goal).clamp(-24.0, 24.0);
    ped.trained = Some(mine);
    deed
}

/// Whoever stands without a mind of their own.
pub fn stand_there(ped: &mut Ped) {
    ped.velocity = Vec2::ZERO;
    (ped.punch, ped.brawl) = (0, 0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::tests::{fight, gangster, man, ped, punch, GROUND};

    fn trained(offset: Vec2, kind: PedKind, mind: Mind) -> Ped {
        let gun = kind.gun();
        let trained = Some(Trained { mind, nearest: f32::MAX, ..default() });
        Ped { gun, trained, health: 70.0, ..Ped::for_tests(kind, GROUND + offset) }
    }

    #[test]
    fn those_without_a_mind_stand_there_and_nobody_minds() {
        let cop = trained(Vec2::new(30.0, 0.0), PedKind::Law(Crew::Cop), Mind::Blank);
        let thug = trained(Vec2::new(0.0, 60.0), PedKind::Gang(1), Mind::Blank);
        let one = trained(Vec2::new(-60.0, 0.0), PedKind::Man(0), Mind::Blank);
        let mut brave = one;
        (brave.nerve, brave.health) = (BRAVE + 10, 20.0);
        let (mut app, who) = fight([cop, thug, brave]);
        let places: Vec<Vec2> = who.iter().map(|who| ped(&app, *who).position).collect();
        // Even with the police after the player.
        app.world_mut().resource_mut::<Crime>().set_wanted(3);
        for _ in 0..300 {
            app.update();
        }
        for (who, place) in who.iter().zip(&places) {
            assert!(ped(&app, *who).position.distance(*place) < 0.1);
            assert!(!ped(&app, *who).calm(), "they have nothing to say");
        }
        assert!(app.world().resource::<Messages<Shot>>().is_empty());
        app.world_mut().resource_mut::<Crime>().set_wanted(0);
        for who in &who {
            punch(&mut app, *who, 5.0);
        }
        for _ in 0..60 {
            app.update();
        }
        for (who, place) in who.iter().zip(&places) {
            let ped = ped(&app, *who);
            assert!(ped.position.distance(*place) < 12.0 && ped.velocity == Vec2::ZERO);
            assert!(!ped.grudge && ped.brawl == 0);
        }
        // They can be killed, and that is nobody's business.
        for who in &who {
            punch(&mut app, *who, 500.0);
            assert!(!ped(&app, *who).alive());
        }
        let crime = app.world().resource::<Crime>();
        assert_eq!((crime.wanted, crime.nerves()), (0, 0.0));
    }

    #[test]
    fn companions_follow_the_player() {
        let one = trained(Vec2::new(300.0, 0.0), PedKind::Gang(0), Mind::Companion);
        let (mut app, who) = fight([one]);
        let mut fastest = 0.0f32;
        for _ in 0..200 {
            let before = ped(&app, who[0]).position;
            app.update();
            fastest = fastest.max(ped(&app, who[0]).position.distance(before));
        }
        assert!(ped(&app, who[0]).position.distance(GROUND) < CLOSE + SETS_OFF);
        assert!(fastest < 10.5, "walked there: {fastest}");
        // Far away, the player soon has them back.
        app.world_mut().resource_mut::<PlayerState>().x += 1500.0;
        let player = app.world().resource::<PlayerState>().position();
        for _ in 0..400 {
            app.update();
        }
        assert!(app.world().get::<Ped>(who[0]).is_some(), "they never get lost");
        assert!(ped(&app, who[0]).position.distance(player) < 240.0);
    }

    #[test]
    fn companions_shoot_whoever_is_after_the_player_and_nobody_else() {
        let guard = trained(Vec2::new(20.0, 20.0), PedKind::Law(Crew::Army), Mind::Companion);
        let (mut app, _) = fight([guard, man(Vec2::new(90.0, 0.0), 90)]);
        for _ in 0..100 {
            app.update();
        }
        assert!(app.world().resource::<Messages<Shot>>().is_empty(), "at passers-by");
        let guard = trained(Vec2::new(20.0, 20.0), PedKind::Law(Crew::Army), Mind::Companion);
        let foe = Ped { health: 5000.0, ..gangster(GROUND + Vec2::new(150.0, 0.0), true) };
        let (mut app, who) = fight([guard, foe]);
        let mut mine = 0;
        for _ in 0..150 {
            app.update();
            let shots = app.world().resource::<Messages<Shot>>();
            mine += shots.iter_current_update_messages().filter(|shot| shot.shooter() == Some(who[0])).count();
        }
        assert!(mine > 3, "{mine} shots");
        assert!(ped(&app, who[0]).covers_player());
    }

    #[test]
    fn some_companions_shoot_at_whom_the_player_shoots() {
        let guard = |y| trained(Vec2::new(20.0, y), PedKind::Law(Crew::Army), Mind::Companion);
        let passer_by = |x| Ped { health: 9000.0, ..man(Vec2::new(x, 0.0), 1) };
        let (mut app, who) = fight([guard(20.0), guard(-20.0), passer_by(120.0), passer_by(150.0)]);
        let hit = |target| Harm { target, cause: Cause::Bullet, push: Vec2::ZERO, by_player: true, hit: None };
        app.world_mut().write_message(hit(who[2]));
        let mut shots = [0; 2];
        for _ in 0..140 {
            app.update();
            for shot in app.world().resource::<Messages<Shot>>().iter_current_update_messages() {
                for (guard, shots) in shots.iter_mut().enumerate() {
                    *shots += (shot.shooter() == Some(who[guard])) as u32;
                }
            }
        }
        assert!(shots[0] > 3 && shots[1] == 0, "{shots:?}");
        // They do not go on for ever.
        for _ in 0..60 {
            app.update();
        }
        assert!(!ped(&app, who[0]).covers_player());
    }

    #[test]
    fn companions_without_a_gun_use_their_fists() {
        let guard = trained(Vec2::new(20.0, 20.0), PedKind::Woman(0), Mind::Companion);
        let foe = Ped { gun: None, ..gangster(GROUND + Vec2::new(90.0, 0.0), true) };
        let (mut app, who) = fight([guard, foe]);
        for _ in 0..400 {
            app.world_mut().resource_mut::<Crime>().health = 100.0;
            app.update();
            if !ped(&app, who[1]).alive() {
                assert!(!ped(&app, who[1]).by_player, "nobody blames the player");
                return;
            }
        }
        panic!("she should have brought him down");
    }

    #[test]
    fn nothing_scares_a_companion() {
        let guard = trained(Vec2::new(40.0, 0.0), PedKind::Man(0), Mind::Companion);
        let (mut app, who) = fight([guard]);
        punch(&mut app, who[0], 5.0);
        for _ in 0..60 {
            app.update();
        }
        let guard = ped(&app, who[0]);
        assert!(guard.panic == 0 && guard.brawl == 0 && guard.alive());
        assert!(guard.position.distance(GROUND) < 90.0);
        let mut crime = Crime::default();
        crime.set_wanted(5);
        assert!(!guard.hunts(&crime) && !guard.attacks(5) && !guard.is_officer());
    }
}
