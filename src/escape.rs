//! Getting away from the law. Not in the original, the user's wish.
//!
//! Up to five stars the player hides out of everybody's sight until they give
//! up, or puts on other clothes at home, if no officer sees them go in or come
//! out. With six stars neither helps: they know where the player is, except in
//! a very dark place at night.

use bevy::prelude::*;

use crate::clock::Clock;
use crate::crime::{Crime, MAYHEM};
use crate::flames::Spray;
use crate::hud::Notices;
use crate::interiors::Place;
use crate::npcs::Ped;
use crate::player::PlayerState;
use crate::progress::Progress;
use crate::roads::distance_to_street;
use crate::thrown::Throw;
use crate::traffic::chasing;
use crate::vehicles::{Driver, DrivingState, Vehicle};
use crate::weapons::Shot;
use crate::world::CollisionWorld;

/// How far officers see, and how far in a very dark place.
pub const SIGHT: f32 = 450.0;
const DARK_SIGHT: f32 = 100.0;
/// Out of sight for this long, the player is lost.
const GRACE: u32 = 30;
/// So long after a crime more of them are still sent to where it was, and
/// hiding does not count yet.
const ALARM_STEPS: u32 = 450;
/// Hidden for this long, one star goes.
const STAR_STEPS: u32 = 300;
/// And this long in the dark until all six go.
const DARK_STEPS: u32 = 600;
/// Whoever sees the player this soon after they left the house knows them, in
/// whatever clothes.
const DISGUISE_STEPS: u32 = 90;
/// Of `Clock::darkness`: from about nine in the evening to three at night.
const VERY_DARK: f32 = 0.3;
/// As far as the light of a street and of a lamp reaches.
const STREET_LIGHT: f32 = 350.0;
const LAMP_LIGHT: f32 = 300.0;

/// The player is in a building.
#[derive(Clone, Copy)]
struct Visit {
    clothes: [usize; 3],
    /// An officer has seen them go in.
    seen: bool,
    told: bool,
}

#[derive(Resource, Default)]
pub struct Escape {
    /// Steps since anybody who is after the player has seen them.
    unseen: u32,
    /// Steps of hiding that count.
    hidden: u32,
    alarm: u32,
    /// Where that was.
    last: Vec2,
    nerves: f32,
    visit: Option<Visit>,
    /// Steps in new clothes in which they may still be recognized.
    disguise: u32,
}

impl Escape {
    /// Nobody knows where the player is.
    pub fn lost(&self) -> bool {
        self.unseen > GRACE
    }

    /// And nobody knows any more where to send others.
    pub fn cold(&self) -> bool {
        self.lost() && self.alarm == 0
    }

    /// Where those who are after the player believe them to be.
    pub fn trail(&self, player: Vec2) -> Vec2 {
        if self.lost() { self.last } else { player }
    }

    /// The stars blink while the player is lost.
    pub fn blinks(&self) -> bool {
        self.lost() && self.unseen % 20 < 8
    }

    /// One step indoors.
    fn inside(&mut self, wanted: u8, clothes: [usize; 3]) -> Option<&'static str> {
        let seen = !self.lost();
        let visit = self.visit.get_or_insert(Visit { clothes, seen, told: false });
        if visit.told || visit.clothes == clothes {
            return None;
        }
        visit.told = true;
        Some(if wanted >= MAYHEM {
            "NEW CLOTHES DO NOT HELP WITH SIX STARS"
        } else if visit.seen {
            "THE POLICE SAW YOU GO IN. NEW CLOTHES WILL NOT HELP"
        } else {
            "NEW CLOTHES! NOW LET NO COP SEE YOU COME OUT"
        })
    }

    /// The first step outdoors again.
    fn come_out(&mut self, wanted: u8, clothes: [usize; 3]) {
        if let Some(visit) = self.visit.take() {
            if visit.clothes != clothes && !visit.seen && wanted < MAYHEM {
                self.disguise = DISGUISE_STEPS;
            }
        }
    }

    /// One step in town.
    fn step(&mut self, crime: &mut Crime, here: Vec2, spotted: bool) -> Option<&'static str> {
        self.alarm = self.alarm.saturating_sub(1);
        if spotted {
            (self.unseen, self.hidden) = (0, 0);
            self.last = here;
            let known = std::mem::take(&mut self.disguise) > 0;
            return known.then_some("A COP RECOGNIZED YOU!");
        }
        self.unseen += 1;
        if !self.lost() {
            self.last = here;
        }
        if self.cold() {
            self.hidden += 1;
        }
        if self.disguise > 0 {
            self.disguise -= 1;
            if self.disguise > 0 {
                return None;
            }
            crime.forget();
            return Some("NOBODY RECOGNIZES YOU IN YOUR NEW CLOTHES");
        }
        if crime.rampage() {
            if self.hidden < DARK_STEPS {
                return None;
            }
            crime.forget();
            return Some("THE NIGHT HAS HIDDEN YOU. THEY GAVE UP");
        }
        if self.hidden < STAR_STEPS {
            return None;
        }
        self.hidden = 0;
        crime.lose_star();
        (crime.wanted == 0).then_some("YOU GOT AWAY")
    }

    /// Seconds until the next star goes, or all six.
    fn seconds_left(&self, crime: &Crime) -> u32 {
        let steps = if self.disguise > 0 {
            self.disguise
        } else {
            let needed = if crime.rampage() { DARK_STEPS } else { STAR_STEPS };
            self.alarm + needed.saturating_sub(self.hidden)
        };
        steps.div_ceil(30)
    }
}

/// Far from the streets and from every lamp that still stands.
pub fn unlit(world: &CollisionWorld, at: Vec2) -> bool {
    distance_to_street(at) > STREET_LIGHT
        && world
            .posts
            .iter()
            .filter(|post| post.standing && post.is_light())
            .all(|post| post.at.distance(at) > LAMP_LIGHT)
}

/// Who sees the player, and what comes of it if nobody does.
#[allow(clippy::too_many_arguments)]
pub fn watch(
    mut escape: ResMut<Escape>,
    mut crime: ResMut<Crime>,
    mut notices: ResMut<Notices>,
    (world, clock, place): (Res<CollisionWorld>, Res<Clock>, Res<Place>),
    (player, driving, progress): (Res<PlayerState>, Res<DrivingState>, Res<Progress>),
    (mut shots, mut throws, mut sprays): (
        MessageReader<Shot>,
        MessageReader<Throw>,
        MessageReader<Spray>,
    ),
    peds: Query<&Ped>,
    vehicles: Query<&Vehicle>,
) {
    // A shot, a grenade, or whatever else upsets the police gives them away.
    let mut loud = shots.read().filter(|shot| shot.by_player()).count() > 0;
    loud |= throws.read().count() + sprays.read().count() > 0;
    loud |= crime.nerves() > escape.nerves;
    escape.nerves = crime.nerves();
    if loud {
        escape.alarm = ALARM_STEPS;
    }
    let here = player.position();
    if crime.wanted == 0 || !crime.alive() {
        // The crime that makes the first star is a step ahead of the star.
        *escape =
            Escape { last: here, nerves: crime.nerves(), alarm: ALARM_STEPS, ..default() };
        return;
    }
    let say = |notices: &mut Notices, text: Option<&str>| {
        if let Some(text) = text {
            notices.message(text.into());
        }
    };
    if place.indoors() {
        let text = escape.inside(crime.wanted, progress.clothes);
        say(&mut notices, text);
        return;
    }
    escape.come_out(crime.wanted, progress.clothes);

    // In a vehicle the headlights are on, and at sea there is only the sky.
    let dark = clock.darkness() >= VERY_DARK
        && driving.active.is_none()
        && !player.swimming()
        && unlit(&world, here);
    let sight = if dark { DARK_SIGHT } else { SIGHT };
    let sees = |from: Vec2| from.distance(here) < sight && world.sees(from, here);
    let spotted = loud
        || crime.rampage() && !dark
        || peds.iter().any(|ped| ped.hunts(&crime) && sees(ped.position))
        || vehicles.iter().any(|vehicle| {
            matches!(vehicle.driver, Driver::Autopilot(_))
                && chasing(vehicle.spec, &crime)
                && sees(vehicle.position)
        });
    let text = escape.step(&mut crime, here, spotted);
    say(&mut notices, text);
    escape.nerves = crime.nerves();
    if escape.lost() && crime.wanted > 0 && notices.offer.is_empty() {
        let left = escape.seconds_left(&crime);
        notices.offer = if escape.disguise > 0 {
            format!("NEW CLOTHES. LET NO COP SEE YOU  {left}")
        } else if crime.rampage() {
            format!("VERY DARK HERE. STAY HIDDEN  {left}")
        } else {
            format!("THEY LOST YOU. STAY HIDDEN  {left}")
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::npcs::{Crew, PedKind};

    const HERE: Vec2 = Vec2::new(3881.0, 6352.0);

    fn wanted(stars: u8) -> Crime {
        let mut crime = Crime::default();
        crime.set_wanted(stars);
        crime
    }

    /// Steps without being seen until there are fewer stars.
    fn hide(escape: &mut Escape, crime: &mut Crime) -> u32 {
        let before = crime.wanted;
        (1..5000).find(|_| {
            escape.step(crime, HERE, false);
            crime.wanted < before
        }).expect("it ends")
    }

    #[test]
    fn who_stays_out_of_sight_loses_star_after_star() {
        let (mut escape, mut crime) = (Escape::default(), wanted(5));
        for stars in (0..5).rev() {
            let steps = hide(&mut escape, &mut crime);
            assert!((STAR_STEPS..=STAR_STEPS + GRACE).contains(&steps), "{steps}");
            assert_eq!(crime.wanted, stars);
        }
        // Seen once, it begins anew.
        let (mut escape, mut crime) = (Escape::default(), wanted(3));
        for _ in 0..10 {
            for _ in 0..STAR_STEPS {
                escape.step(&mut crime, HERE, false);
            }
            assert!(escape.lost());
            escape.step(&mut crime, HERE, true);
            assert!(!escape.lost());
        }
        assert_eq!(crime.wanted, 3);
    }

    #[test]
    fn they_look_where_they_lost_the_player() {
        let (mut escape, mut crime) = (Escape::default(), wanted(2));
        escape.step(&mut crime, HERE, true);
        for step in 1..=100 {
            escape.step(&mut crime, HERE + Vec2::X * step as f32, false);
        }
        let now = HERE + Vec2::X * 100.0;
        assert_eq!(escape.trail(now), HERE + Vec2::X * GRACE as f32);
        escape.step(&mut crime, now, true);
        assert_eq!(escape.trail(now), now);
    }

    #[test]
    fn new_clothes_help_whom_nobody_saw() {
        let (old, new) = ([0; 3], [1, 0, 0]);
        // Stars, seen going in, changed, seen coming out: what is left.
        for (stars, seen_in, clothes, seen_out, left) in [
            (5, false, new, false, 0),
            (1, false, new, false, 0),
            (5, true, new, false, 5),
            (5, false, new, true, 5),
            (5, false, old, false, 5),
            (6, false, new, false, 6),
        ] {
            let (mut escape, mut crime) = (Escape::default(), wanted(stars));
            for _ in 0..GRACE + 5 {
                escape.step(&mut crime, HERE, false);
            }
            if seen_in {
                escape.step(&mut crime, HERE, true);
            }
            assert_eq!(escape.inside(stars, old), None);
            assert_eq!(escape.inside(stars, clothes).is_some(), clothes == new);
            assert_eq!(escape.inside(stars, clothes), None, "told once");
            escape.come_out(stars, clothes);
            for step in 0..DISGUISE_STEPS {
                escape.step(&mut crime, HERE, seen_out && step == 40);
            }
            assert_eq!(crime.wanted, left, "{stars} {seen_in} {clothes:?} {seen_out}");
        }
    }

    fn town(stars: u8, hour: u32, here: Vec2) -> App {
        let mut app = App::new();
        app.add_message::<Shot>()
            .add_message::<Throw>()
            .add_message::<Spray>()
            .insert_resource(wanted(stars))
            .insert_resource(crate::world::town_collision())
            .init_resource::<Escape>()
            .init_resource::<Notices>()
            .init_resource::<Clock>()
            .init_resource::<Place>()
            .init_resource::<PlayerState>()
            .init_resource::<DrivingState>()
            .init_resource::<Progress>()
            .add_systems(Update, watch);
        app.world_mut().resource_mut::<Clock>().set(hour, 0);
        app.world_mut().resource_mut::<PlayerState>().place(here, 0.0);
        app
    }

    fn stars_after(app: &mut App, steps: u32) -> u8 {
        for _ in 0..steps {
            app.update();
        }
        app.world().resource::<Crime>().wanted
    }

    /// Out in the woods, by the rocket launcher.
    const WOODS: Vec2 = Vec2::new(8240.0, 6912.0);
    const LONG: u32 = 4 * (GRACE + DARK_STEPS);
    const IN_TIME: u32 = ALARM_STEPS + DARK_STEPS;

    #[test]
    fn only_a_very_dark_place_at_night_ends_six_stars() {
        assert_eq!(stars_after(&mut town(6, 23, WOODS), IN_TIME - 5), 6);
        assert_eq!(stars_after(&mut town(6, 23, WOODS), IN_TIME + 5), 0);
        assert_eq!(stars_after(&mut town(6, 12, WOODS), LONG), 6, "by day");
        assert_eq!(stars_after(&mut town(6, 23, HERE), LONG), 6, "in the street");
        let mut app = town(6, 23, WOODS);
        app.world_mut().resource_mut::<DrivingState>().active = Some(Entity::PLACEHOLDER);
        assert_eq!(stars_after(&mut app, LONG), 6, "with the headlights on");
    }

    /// A crime far from any officer still brings them.
    #[test]
    fn more_of_them_come_until_the_trail_is_cold() {
        let mut app = town(3, 12, WOODS);
        assert_eq!(stars_after(&mut app, ALARM_STEPS - 5), 3);
        assert!(app.world().resource::<Escape>().lost());
        assert!(!app.world().resource::<Escape>().cold());
        assert_eq!(stars_after(&mut app, 10), 3);
        assert!(app.world().resource::<Escape>().cold());
        // The next crime is another alarm, and hiding begins anew.
        app.world_mut().resource_mut::<Crime>().upset(20.0);
        app.update();
        assert!(!app.world().resource::<Escape>().cold());
        assert_eq!(stars_after(&mut app, ALARM_STEPS + STAR_STEPS - 5), 3);
        assert_eq!(stars_after(&mut app, 10), 2);
    }

    #[test]
    fn officers_see_far_by_day_and_not_in_the_dark() {
        let cop = |app: &mut App, away: f32| {
            let at = WOODS + Vec2::X * away;
            app.world_mut().spawn(Ped::for_tests(PedKind::Law(Crew::Cop), at));
        };
        for (stars, hour, away, left) in
            [(2, 12, 300.0, 2), (2, 12, 600.0, 0), (6, 23, 60.0, 6), (6, 23, 200.0, 0)]
        {
            let mut app = town(stars, hour, WOODS);
            cop(&mut app, away);
            assert_eq!(stars_after(&mut app, LONG), left, "{stars} {hour} {away}");
        }
    }

    /// There is somewhere to hide in both towns, and most of the town is not.
    #[test]
    fn both_towns_have_dark_places_within_reach() {
        let worlds = [
            (crate::world::town_collision(), HERE),
            (crate::torina::collision(), crate::arrival::home().0),
        ];
        for (world, home) in worlds {
            const GRID: f32 = 24.0;
            let mut reached = std::collections::HashSet::from([IVec2::ZERO]);
            let mut next = vec![IVec2::ZERO];
            let (mut dark, mut nearest) = (0, f32::INFINITY);
            while let Some(cell) = next.pop() {
                let at = home + cell.as_vec2() * GRID;
                if unlit(&world, at) && !world.in_sea(at) {
                    dark += 1;
                    nearest = nearest.min(at.distance(home));
                }
                for way in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                    let to = cell + way;
                    let spot = home + to.as_vec2() * GRID;
                    if to.abs().max_element() < 400
                        && !crate::player::blocked_at(&world, spot.x, spot.y, 8.0)
                        && reached.insert(to)
                    {
                        next.push(to);
                    }
                }
            }
            let share = dark as f32 / reached.len() as f32;
            assert!(share > 0.03 && nearest < 2500.0, "{share} {nearest}");
        }
    }
}
