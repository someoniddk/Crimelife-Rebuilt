//! Several who fight the player with their fists do not all strike at once:
//! one or two attack, and the others go around the player with their guard up
//! until it is their turn. The user's wish.

use super::*;

/// Whoever is this close takes part.
pub const ENGAGED: f32 = 125.0;
/// This far from the player they wait for their turn.
const RING: f32 = 66.0;
/// How fast they go around, and get to their place from further away.
const CIRCLES: f32 = 1.7;
/// With so many of them, two attack at a time.
const CROWD: usize = 5;
/// A turn is over after so many steps even if they never got to strike.
const TURN_LASTS: u32 = 120;
/// Steps until the next one comes. It is quicker if the player has just hit
/// the one before.
const PAUSE: std::ops::Range<u32> = 8..20;
const AT_ONCE: std::ops::Range<u32> = 3..8;
/// Those who have waited longer may come from further away.
const PATIENCE: f32 = 0.7;
/// Degrees between two who wait, if there is room, and between them and
/// somebody who attacks, behind whom they pass.
const APART: f32 = 80.0;
const BEHIND: f32 = 24.0;
/// Degrees ahead of them that they go around to, and steps until they go the
/// other way.
const DRIFT: f32 = 14.0;
const TURNS_BACK: std::ops::Range<u32> = 90..240;

/// Steps in which the arm goes back before a blow, so that one can see it come.
const DRAWS_BACK: u32 = 6;
const DRAWS_BACK_FOOT: u32 = 9;
/// Steps from one blow to the next: of somebody alone, and during a turn.
const LONE_PAUSE: u32 = 28;
const TURN_PAUSE: u32 = 17;

#[derive(Clone, Copy, Debug)]
pub struct Fighter {
    pub who: Entity,
    pub at: Vec2,
    /// Staggers from a blow.
    pub helpless: bool,
}

#[derive(Debug)]
struct Turn {
    who: Entity,
    blows: u32,
    steps: u32,
}

/// Whose turn it is.
#[derive(Default)]
pub struct Melee {
    turns: Vec<Turn>,
    /// Steps until the next one attacks.
    pause: u32,
    /// How long each of them has been waiting.
    waiting: Vec<(Entity, u32)>,
    /// They go around to the left or not, for so many steps.
    left: bool,
    keeps: u32,
}

/// What somebody does in this step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    /// Nobody else is there.
    Alone,
    Attacks,
    /// Goes there with their guard up.
    Waits(Vec2),
}

impl Melee {
    /// Once in every step, before anybody asks for their part.
    pub fn plan(&mut self, fighters: &[Fighter], player: Vec2, rng: &mut impl Rng) {
        self.waiting.retain(|(who, _)| fighters.iter().any(|fighter| fighter.who == *who));
        for fighter in fighters {
            let attacks = self.turns.iter().any(|turn| turn.who == fighter.who);
            match self.waiting.iter_mut().find(|(who, _)| *who == fighter.who) {
                Some((_, steps)) => *steps = if attacks { 0 } else { *steps + 1 },
                None => self.waiting.push((fighter.who, 0)),
            }
        }
        if fighters.len() < 2 {
            self.turns.clear();
            self.pause = 0;
            return;
        }
        self.keeps = self.keeps.saturating_sub(1);
        if self.keeps == 0 {
            (self.left, self.keeps) = (!self.left, rng.gen_range(TURNS_BACK));
        }
        self.pause = self.pause.saturating_sub(1);
        let mut hit = false;
        let before = self.turns.len();
        self.turns.retain_mut(|turn| {
            turn.steps += 1;
            let fighter = fighters.iter().find(|fighter| fighter.who == turn.who);
            hit |= fighter.is_none_or(|fighter| fighter.helpless);
            fighter.is_some_and(|fighter| !fighter.helpless) && turn.blows > 0 && turn.steps < TURN_LASTS
        });
        if self.turns.len() < before {
            self.pause = rng.gen_range(if hit { AT_ONCE } else { PAUSE });
        }
        let most = if fighters.len() >= CROWD { 2 } else { 1 };
        if self.pause > 0 || self.turns.len() >= most {
            return;
        }
        let other = self.turns.first().and_then(|turn| fighters.iter().find(|one| one.who == turn.who));
        let cost = |fighter: &Fighter| {
            let waited = self.waiting.iter().find(|(who, _)| *who == fighter.who).map_or(0, |one| one.1);
            // Two come from different sides.
            let same_side = other.map_or(0.0, |other| {
                let ways = [other.at, fighter.at].map(|at| vector_direction(at - player));
                (90.0 - turn_between(ways[0], ways[1]).abs()).max(0.0)
            });
            fighter.at.distance(player) - waited as f32 * PATIENCE + same_side
        };
        let next = fighters
            .iter()
            .filter(|fighter| !fighter.helpless && self.turns.iter().all(|turn| turn.who != fighter.who))
            .min_by(|one, other| cost(one).total_cmp(&cost(other)))
            .map(|fighter| fighter.who);
        if let Some(who) = next {
            self.turns.push(Turn { who, blows: rng.gen_range(1..=3), steps: 0 });
            // The second one does not strike in the same moment.
            self.pause = rng.gen_range(PAUSE);
        }
    }

    pub fn part(&self, who: Entity, fighters: &[Fighter], player: Vec2) -> Part {
        let Some(me) = fighters.iter().find(|fighter| fighter.who == who).filter(|_| fighters.len() > 1) else {
            return Part::Alone;
        };
        let attacks = |who: Entity| self.turns.iter().any(|turn| turn.who == who);
        if attacks(who) {
            return Part::Attacks;
        }
        let angle = vector_direction(me.at - player);
        let wait = fighters.iter().filter(|fighter| !attacks(fighter.who)).count();
        // All of them slowly go around, away from those beside them.
        let mut aside = 0.0;
        for other in fighters.iter().filter(|other| other.who != who) {
            let to = turn_between(vector_direction(other.at - player), angle);
            // Two in the same direction have to agree on who goes where.
            let side = if to.abs() > 0.5 { to.signum() } else if other.who < who { 1.0 } else { -1.0 };
            let room = if attacks(other.who) { BEHIND } else { APART.min(360.0 / wait as f32) };
            aside += side * (room - to.abs()).max(0.0);
        }
        let around = aside.clamp(-30.0, 30.0) + if self.left { DRIFT } else { -DRIFT };
        Part::Waits(player + direction_vector(angle + around) * RING)
    }

    /// Somebody has done with a blow, whether it met anybody or not.
    pub fn has_struck(&mut self, who: Entity) {
        if let Some(turn) = self.turns.iter_mut().find(|turn| turn.who == who) {
            turn.blows = turn.blows.saturating_sub(1);
        }
    }
}

/// The blow somebody is about to land, and where they are in it: at first the
/// arm only goes back.
pub fn shown(blow: Blow, punch: u32) -> u32 {
    punch.saturating_sub(draws_back(blow))
}

fn draws_back(blow: Blow) -> u32 {
    if blow == Blow::Kick { DRAWS_BACK_FOOT } else { DRAWS_BACK }
}

/// What the player loses by it.
pub fn damage(blow: Blow) -> f32 {
    if blow == Blow::Kick { BRAWL_DAMAGE * 1.5 } else { BRAWL_DAMAGE }
}

fn next_blow(before: Blow, rng: &mut impl Rng) -> Blow {
    match before {
        _ if rng.gen_ratio(1, 4) => Blow::Kick,
        Blow::Right => Blow::Left,
        _ => Blow::Right,
    }
}

/// One step on the way through a blow against somebody who is `in_reach` or
/// not. Tells whether it lands, and whether it is over.
pub fn swing(ped: &mut Ped, in_reach: bool, lone: bool, rng: &mut impl Rng) -> (bool, bool) {
    if ped.punch == 0 && !in_reach {
        return (false, false);
    }
    ped.punch += 1;
    let lands = in_reach && ped.punch == draws_back(ped.blow) + ped.blow.lands();
    let pause = if lone { LONE_PAUSE } else { TURN_PAUSE };
    let over = ped.punch >= pause.max(draws_back(ped.blow) + ped.blow.steps() + 1);
    if over {
        ped.punch = 0;
        ped.blow = next_blow(ped.blow, rng);
    }
    (lands, over)
}

/// One step of whoever waits for their turn.
pub fn wait(ped: &mut Ped, to: Vec2, player: Vec2, around: &Around) {
    let here = ped.position;
    ped.punch = 0;
    // Where there is a wall they look for another place, or come closer.
    let free = |to: &Vec2| !around.walled(here, *to) && around.world.sees(player, *to);
    let places = [0.0, 30.0, -30.0, 60.0, -60.0, 95.0, -95.0, 135.0, -135.0];
    let to = [1.0, 0.7]
        .into_iter()
        .flat_map(|near| places.map(|turn: f32| player + Vec2::from_angle(turn.to_radians()).rotate(to - player) * near))
        .find(free)
        .unwrap_or(here);
    let way = to - here;
    let speed = if here.distance(player) > RING + 24.0 { BRAWL_SPEED } else { CIRCLES };
    ped.velocity = if way.length() < 2.0 {
        Vec2::ZERO
    } else {
        direction_vector(around.heading(here, to, speed, false)) * speed.min(way.length())
    };
    ped.direction = vector_direction(player - here);
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::tests::{fight, gangster, ped, GROUND};

    fn thugs(count: usize) -> Vec<Ped> {
        (0..count)
            .map(|number| {
                let at = GROUND + direction_vector(number as f32 * 25.0) * (60.0 + number as f32 * 9.0);
                Ped { gun: None, health: 500.0, ..gangster(at, true) }
            })
            .collect()
    }

    /// Who strikes, out of how many, for so many steps.
    fn watch(count: usize, steps: usize) -> (App, Vec<Entity>, Vec<usize>, usize) {
        let (mut app, who) = fight(thugs(count));
        let mut struck = vec![0; count];
        let mut most = 0;
        for _ in 0..steps {
            app.world_mut().resource_mut::<Crime>().health = 100.0;
            app.update();
            let swings: Vec<bool> = who.iter().map(|who| ped(&app, *who).punch > 0).collect();
            most = most.max(swings.iter().filter(|swings| **swings).count());
            for (one, who) in who.iter().enumerate() {
                struck[one] += usize::from(ped(&app, *who).punch == 1);
            }
        }
        (app, who, struck, most)
    }

    #[test]
    fn a_few_attack_one_at_a_time_and_a_crowd_in_pairs() {
        for (count, together) in [(3, 1), (4, 1), (7, 2)] {
            let (mut app, who, struck, most) = watch(count, 1500);
            assert_eq!(most, together, "{count} of them");
            assert!(struck.iter().all(|blows| *blows > 0), "everybody has a turn: {struck:?}");
            // In a single moment two may still be on their way back from the
            // player, so the whole fight counts.
            let (mut waited, mut far, mut sides, mut moments) = (0, 0, 0, 0);
            for _ in 0..600 {
                app.world_mut().resource_mut::<Crime>().health = 100.0;
                app.update();
                // Those who wait stand around the player, not in a heap.
                let waits: Vec<&Ped> =
                    who.iter().map(|who| ped(&app, *who)).filter(|ped| ped.waits).collect();
                assert!(waits.len() >= count - together, "{}", waits.len());
                waited += waits.len();
                far += waits.iter().filter(|ped| ped.position.distance(GROUND) > 45.0).count();
                let mut ways: Vec<f32> =
                    waits.iter().map(|ped| vector_direction(ped.position - GROUND)).collect();
                ways.sort_by(f32::total_cmp);
                let widest = (0..ways.len())
                    .map(|one| (ways[(one + 1) % ways.len()] - ways[one]).rem_euclid(360.0))
                    .fold(0.0, f32::max);
                moments += 1;
                sides += usize::from(waits.len() < 4 || widest < 200.0);
            }
            assert!(far * 10 >= waited * 7, "{count}: only {far} of {waited} keep away");
            assert!(sides * 10 >= moments * 7, "{count}: on all sides in {sides} of {moments}");
        }
    }

    #[test]
    fn nobody_waits_in_the_player_with_a_wall_behind() {
        let world = crate::world::town_collision();
        let wall = (1..400)
            .map(|step| GROUND + Vec2::X * step as f32 * 10.0)
            .find(|at| world.solid(at.x, at.y))
            .unwrap();
        let here = wall - Vec2::X * 26.0;
        let (mut app, who) = fight(thugs(4).into_iter().enumerate().map(|(number, ped)| {
            Ped { position: here + Vec2::new(-20.0 * number as f32, 30.0), ..ped }
        }));
        app.world_mut().resource_mut::<PlayerState>().place(here, 0.0);
        let mut close = [0; 4];
        for step in 0..900 {
            app.world_mut().resource_mut::<Crime>().health = 100.0;
            app.update();
            for (one, who) in who.iter().enumerate() {
                let ped = ped(&app, *who);
                let near = step > 100 && ped.waits && ped.position.distance(here) < 34.0;
                close[one] = if near { close[one] + 1 } else { 0 };
                assert!(close[one] < 60, "stuck at {}", ped.position - here);
            }
        }
    }

    #[test]
    fn whoever_is_hit_loses_the_turn_to_another() {
        let (mut app, who, ..) = watch(3, 60);
        let attacks = |app: &App| who.iter().position(|who| ped(app, *who).punch > 0);
        let mut first = None;
        for _ in 0..200 {
            app.update();
            first = attacks(&app);
            if first.is_some() {
                break;
            }
        }
        let first = first.expect("somebody strikes");
        super::super::tests::punch(&mut app, who[first], 5.0);
        assert_eq!(ped(&app, who[first]).punch, 0);
        for _ in 0..90 {
            app.update();
            if let Some(next) = attacks(&app) {
                assert_ne!(next, first);
                return;
            }
        }
        panic!("nobody took over");
    }

    #[test]
    fn a_blow_can_be_seen_coming() {
        let mut rng = rand::thread_rng();
        for blow in [Blow::Left, Blow::Right, Blow::Kick] {
            let mut ped = Ped { blow, ..gangster(GROUND, true) };
            let landed = (1..60).find(|_| swing(&mut ped, true, true, &mut rng).0).unwrap();
            assert!(landed >= 9, "{blow:?} after {landed}");
            assert!(shown(blow, 1) + 1 < blow.lands(), "the arm goes back first");
            // Whoever steps back in time is not hit.
            let mut ped = Ped { blow, punch: 5, ..gangster(GROUND, true) };
            assert!((0..60).all(|_| !swing(&mut ped, false, false, &mut rng).0));
        }
    }
}
