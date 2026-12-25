//! What passers-by say: to pass the time, when somebody bumps into them, and
//! when guns go off. Only one of them speaks at a time.
//!
//! The recordings are made by the last part of `tools/convert_sounds.sh`.

use bevy::prelude::*;
use rand::seq::SliceRandom;
use rand::Rng;

use crate::audio::{GameAudio, HEARING};
use crate::crime::Crime;
use crate::dialog::Dialogs;
use crate::interiors::Place;
use crate::intro::Intro;
use crate::npcs::{Ped, PedKind};
use crate::physics::STEPS_PER_SECOND;
use crate::player::{PlayerState, BODIES};
use crate::vehicles::Vehicle;

/// Passers-by talk to a player on foot who is this close.
const COMPANY: f32 = 120.0;
/// A car that passes this close is worth a complaint.
const CLOSE_SHAVE: f32 = 16.0;
/// Steps until the same person makes small talk or complains again.
const SAID_ENOUGH: u32 = 45 * STEPS_PER_SECOND as u32;

/// Everything that can be heard on the street, one recording each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remark {
    Boogers,
    Spying,
    BurgersWorld,
    NewCard,
    GreatTime,
    NoTime,
    WatchIt,
    WatchItGruff,
    MoveAway,
    Stop,
    KillingMe,
    CrazyShooter,
    ShootingEveryone,
    HolyMove,
    RunAway,
    DontHurtMe,
    YouHaveAGun,
}

impl Remark {
    /// In declaration order: files in `audio/voices/peds`.
    pub const FILES: [&'static str; 17] = [
        "boogers",
        "spying",
        "burgers_world",
        "new_card",
        "great_time",
        "no_time",
        "watch_it",
        "watch_it_gruff",
        "move_away",
        "stop",
        "killing_me",
        "crazy_shooter",
        "shooting_everyone",
        "holy_move",
        "run_away",
        "dont_hurt_me",
        "you_have_a_gun",
    ];
}

/// Why somebody opens their mouth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Occasion {
    /// Nothing special.
    Company,
    /// The player walked into them, or nearly drove over them.
    Bumped,
    /// Thrown out of their car.
    Robbed,
    Gunfire { by_player: bool },
    /// Hit by a bullet, and still standing.
    Hurt,
}

impl Occasion {
    /// The more urgent interrupts the less urgent.
    fn urgency(self) -> usize {
        match self {
            Self::Company | Self::Bumped => 0,
            Self::Robbed | Self::Gunfire { .. } => 1,
            Self::Hurt => 2,
        }
    }

    /// Seconds without another remark as urgent as this one, once it is over.
    fn pause(self) -> std::ops::Range<f32> {
        match self {
            Self::Company | Self::Bumped => 5.0..12.0,
            Self::Robbed | Self::Gunfire { .. } => 1.5..4.0,
            Self::Hurt => 1.0..2.5,
        }
    }
}

/// What each of them has to say. Everybody keeps to one voice while calm.
fn remarks(kind: PedKind, occasion: Occasion) -> &'static [Remark] {
    use Remark::*;
    let woman = kind.is_woman();
    match (occasion, kind) {
        // The police say nothing, and the West Gang only wants its way free.
        (_, PedKind::Law(_)) => &[],
        (Occasion::Bumped, PedKind::Gang(_)) => &[MoveAway],
        (_, PedKind::Gang(_)) => &[],

        // The old man in the olive shirt, and nobody else.
        (Occasion::Company, PedKind::Man(4)) => &[Boogers],
        // The one in a suit.
        (Occasion::Company, PedKind::TallMan(2)) => &[Spying],
        (Occasion::Company, PedKind::Man(0 | 2 | 3)) => &[BurgersWorld, NewCard],
        (Occasion::Company, PedKind::Man(_) | PedKind::TallMan(_)) => &[GreatTime],

        (Occasion::Bumped, PedKind::Man(0 | 2 | 3)) => &[WatchIt],
        (Occasion::Bumped, PedKind::Man(4) | PedKind::TallMan(2)) => &[WatchItGruff],
        (Occasion::Bumped, PedKind::Man(_) | PedKind::TallMan(_)) => &[MoveAway],

        (Occasion::Company | Occasion::Bumped, _) => &[NoTime],
        (Occasion::Gunfire { by_player: true }, _) if woman => &[YouHaveAGun, DontHurtMe],
        (_, _) if woman => &[DontHurtMe],
        (Occasion::Robbed, _) => &[Stop],
        (Occasion::Gunfire { by_player: true }, _) => {
            &[CrazyShooter, ShootingEveryone, HolyMove, RunAway]
        }
        (Occasion::Gunfire { by_player: false }, _) => &[HolyMove, RunAway],
        (Occasion::Hurt, _) => &[KillingMe, Stop],
    }
}

/// Something happens to somebody that they may have a word to say about.
#[derive(Message, Clone, Copy)]
pub struct Provoked {
    pub who: Entity,
    pub occasion: Occasion,
}

/// Who is speaking, and how long everybody holds their tongue afterwards.
#[derive(Resource, Default)]
pub struct Chatter {
    speaking: Option<Speech>,
    /// Steps until the next remark of each urgency.
    rest: [u32; 3],
    last: Option<Remark>,
}

struct Speech {
    who: Entity,
    occasion: Occasion,
    steps: u32,
}

impl Chatter {
    fn step(&mut self) {
        for rest in &mut self.rest {
            *rest = rest.saturating_sub(1);
        }
        if let Some(speech) = &mut self.speaking {
            speech.steps = speech.steps.saturating_sub(1);
            if speech.steps == 0 {
                self.speaking = None;
            }
        }
    }

    fn may_speak(&self, occasion: Occasion) -> bool {
        let urgency = occasion.urgency();
        self.rest[urgency] == 0
            && self.speaking.as_ref().is_none_or(|speech| speech.occasion.urgency() < urgency)
    }

    /// Something to say, and not what was said last if there is a choice.
    fn choose(&self, kind: PedKind, occasion: Occasion, rng: &mut impl Rng) -> Option<Remark> {
        let all = remarks(kind, occasion);
        let new: Vec<Remark> =
            all.iter().copied().filter(|remark| Some(*remark) != self.last).collect();
        new.choose(rng).or(all.first()).copied()
    }

    fn break_off(&mut self, audio: &GameAudio) {
        if self.speaking.take().is_some() {
            audio.end_remark();
        }
    }
}

/// Decides who speaks up. Runs after people were hurt.
#[allow(clippy::too_many_arguments)]
pub fn speak(
    mut chatter: ResMut<Chatter>,
    mut provoked: MessageReader<Provoked>,
    audio: Res<GameAudio>,
    crime: Res<Crime>,
    intro: Res<Intro>,
    player: Res<PlayerState>,
    vehicles: Query<&Vehicle>,
    mut peds: Query<(Entity, &mut Ped)>,
) {
    let mut rng = rand::thread_rng();
    let here = player.position();
    let car = vehicles.iter().find(|vehicle| vehicle.driven_by_player());

    chatter.step();
    // The dead do not finish their sentence, and nobody chats under fire.
    let silenced = chatter.speaking.as_ref().is_some_and(|speech| {
        peds.get(speech.who).map_or(true, |(_, ped)| {
            !ped.alive() || speech.occasion.urgency() == 0 && !ped.calm()
        })
    });
    if silenced {
        chatter.break_off(&audio);
    }

    let mut wish: Vec<(Entity, Occasion)> = provoked
        .read()
        .filter(|call| {
            peds.get(call.who).is_ok_and(|(_, ped)| {
                ped.alive()
                    && ped.position.distance(here) < HEARING
                    && !remarks(ped.kind, call.occasion).is_empty()
            })
        })
        .map(|call| (call.who, call.occasion))
        .filter(|(_, occasion)| chatter.may_speak(*occasion))
        .collect();
    let most = wish.iter().map(|(_, occasion)| occasion.urgency()).max();
    wish.retain(|(_, occasion)| Some(occasion.urgency()) == most);

    if wish.is_empty() && crime.alive() && intro.is_over() && chatter.speaking.is_none() {
        let mut company = Vec::new();
        for (entity, ped) in &peds {
            if !ped.calm() || ped.has_said_enough() {
                continue;
            }
            let distance = ped.position.distance(here);
            let bumped = match car {
                Some(car) => {
                    car.motion.speed() > 2.0 && car.covers(ped.position, CLOSE_SHAVE)
                }
                None => distance < BODIES + 2.0 && player.vel.length() > 0.5,
            };
            if bumped && !remarks(ped.kind, Occasion::Bumped).is_empty() {
                wish.push((entity, Occasion::Bumped));
            } else if car.is_none()
                && crime.wanted == 0
                && distance < COMPANY
                && chatter.may_speak(Occasion::Company)
                && !remarks(ped.kind, Occasion::Company).is_empty()
            {
                company.push((entity, ped.kind));
            }
        }
        if wish.is_empty() {
            // Whoever wonders about boogers does not wait for his turn.
            let next = company
                .iter()
                .find(|(_, kind)| remarks(*kind, Occasion::Company) == [Remark::Boogers])
                .or_else(|| company.choose(&mut rng));
            wish.extend(next.map(|(entity, _)| (*entity, Occasion::Company)));
        }
    }

    let Some((who, occasion)) = wish.choose(&mut rng).copied() else {
        return;
    };
    let Ok((_, mut ped)) = peds.get_mut(who) else {
        return;
    };
    if occasion == Occasion::Company && ped.kind.is_woman() && rng.gen_bool(0.6) {
        // Half the town are women, and they have only this to say.
        ped.hold_tongue(SAID_ENOUGH);
        return;
    }
    let Some(remark) = chatter.choose(ped.kind, occasion, &mut rng) else {
        return;
    };
    let seconds = audio.remark(remark, ped.position.distance(here));
    let steps = (seconds * STEPS_PER_SECOND).ceil() as u32;
    if occasion.urgency() == 0 {
        ped.hold_tongue(steps + SAID_ENOUGH);
    }
    if occasion == Occasion::Company {
        ped.stop_and_face(here, steps);
    }
    debug!("{:?} says {remark:?} ({occasion:?})", ped.kind);
    let pause = rng.gen_range(occasion.pause()) * STEPS_PER_SECOND;
    chatter.rest[occasion.urgency()] = steps + pause as u32;
    chatter.last = Some(remark);
    chatter.speaking = Some(Speech { who, occasion, steps });
}

/// Words grow faint with the distance, and end behind a door or a dialog.
pub fn listen(
    mut chatter: ResMut<Chatter>,
    audio: Res<GameAudio>,
    dialogs: Res<Dialogs>,
    place: Res<Place>,
    player: Res<PlayerState>,
    peds: Query<&Ped>,
) {
    let Some(speech) = &chatter.speaking else {
        return;
    };
    let speaker = peds.get(speech.who).ok();
    match speaker.filter(|_| !dialogs.busy() && !place.indoors()) {
        Some(ped) => audio.remark_from(ped.position.distance(player.position())),
        None => chatter.break_off(&audio),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::npcs::Crew;

    const OCCASIONS: [Occasion; 6] = [
        Occasion::Company,
        Occasion::Bumped,
        Occasion::Robbed,
        Occasion::Gunfire { by_player: true },
        Occasion::Gunfire { by_player: false },
        Occasion::Hurt,
    ];

    fn everybody() -> Vec<PedKind> {
        (0..5)
            .map(PedKind::Man)
            .chain((0..3).map(PedKind::TallMan))
            .chain((0..4).flat_map(|look| [PedKind::Woman(look), PedKind::FatWoman(look)]))
            .chain((0..3).map(PedKind::Gang))
            .chain([Crew::Cop, Crew::Fbi, Crew::Army].map(PedKind::Law))
            .collect()
    }

    #[test]
    fn only_the_old_man_in_olive_talks_about_boogers() {
        for kind in everybody() {
            for occasion in OCCASIONS {
                let says = remarks(kind, occasion).contains(&Remark::Boogers);
                let him = kind == PedKind::Man(4) && occasion == Occasion::Company;
                assert_eq!(says, him, "{kind:?} {occasion:?}");
            }
        }
        assert_eq!(remarks(PedKind::Man(4), Occasion::Company), [Remark::Boogers]);
        assert_eq!(PedKind::Man(4).body_texture(), "s_tex_peds_4");
    }

    #[test]
    fn every_recording_is_used_with_the_right_voice() {
        use Remark::*;
        let mut used = Vec::new();
        for kind in everybody() {
            for occasion in OCCASIONS {
                for remark in remarks(kind, occasion) {
                    let womans = matches!(remark, NoTime | DontHurtMe | YouHaveAGun);
                    assert_eq!(womans, kind.is_woman(), "{kind:?} {remark:?}");
                    used.push(*remark as usize);
                }
                let civilian = !matches!(kind, PedKind::Law(_) | PedKind::Gang(_));
                assert!(!civilian || !remarks(kind, occasion).is_empty());
            }
        }
        used.sort();
        used.dedup();
        assert_eq!(used, (0..Remark::FILES.len()).collect::<Vec<_>>());
    }

    /// A street with these people on it, and the player at 0, 0.
    fn street(people: &[(PedKind, f32)]) -> (App, Vec<Entity>, crate::mixer::Mixer) {
        let (audio, mixer) = GameAudio::load();
        let mut intro = Intro::default();
        intro.cancel();
        assert!(intro.is_over());
        let mut player = PlayerState::default();
        (player.x, player.y, player.vel) = (0.0, 0.0, Vec2::ZERO);
        let mut app = App::new();
        app.add_message::<Provoked>()
            .init_resource::<Chatter>()
            .init_resource::<Crime>()
            .init_resource::<Dialogs>()
            .init_resource::<Place>()
            .insert_resource(player)
            .insert_resource(intro)
            .insert_resource(audio)
            .add_systems(Update, (speak, listen).chain());
        let people = people
            .iter()
            .map(|(kind, x)| app.world_mut().spawn(Ped::for_tests(*kind, Vec2::new(*x, 0.0))).id())
            .collect();
        (app, people, mixer)
    }

    fn said(app: &App) -> Option<(Entity, Remark)> {
        let chatter = app.world().resource::<Chatter>();
        chatter.speaking.as_ref().map(|speech| (speech.who, chatter.last.unwrap()))
    }

    fn loudest(mixer: &mut crate::mixer::Mixer, seconds: f32) -> f32 {
        let samples = (seconds * 2.0 * crate::mixer::RATE as f32) as usize;
        mixer.take(samples).fold(0.0, |most, value| value.abs().max(most))
    }

    #[test]
    fn he_talks_once_to_who_comes_near_and_stops_for_it() {
        let (mut app, people, mut mixer) = street(&[(PedKind::Man(4), 60.0), (PedKind::Man(1), 50.0)]);
        app.update();
        assert_eq!(said(&app), Some((people[0], Remark::Boogers)));
        assert!(loudest(&mut mixer, 1.0) > 0.1, "it can be heard");
        // Seven seconds later he is done, and does not start again at once.
        for _ in 0..(7.2 * STEPS_PER_SECOND) as u32 {
            app.update();
        }
        assert_eq!(said(&app), None);
        for _ in 0..(20.0 * STEPS_PER_SECOND) as u32 {
            app.update();
            assert!(said(&app).is_none_or(|(who, _)| who == people[1]));
        }
        assert_eq!(app.world().resource::<Chatter>().last, Some(Remark::GreatTime));
    }

    #[test]
    fn gunfire_cuts_small_talk_short_and_the_dead_fall_silent() {
        let (mut app, people, mut mixer) = street(&[(PedKind::Man(4), 60.0), (PedKind::Woman(0), 300.0)]);
        app.update();
        assert_eq!(said(&app), Some((people[0], Remark::Boogers)));
        let shot = Occasion::Gunfire { by_player: true };
        app.world_mut().write_message(Provoked { who: people[1], occasion: shot });
        app.update();
        let (who, remark) = said(&app).unwrap();
        assert_eq!(who, people[1]);
        assert!(matches!(remark, Remark::YouHaveAGun | Remark::DontHurtMe));
        // Another shot does not make her begin again.
        app.world_mut().write_message(Provoked { who: people[0], occasion: shot });
        app.update();
        assert_eq!(said(&app), Some((who, remark)));
        app.world_mut().despawn(people[1]);
        app.update();
        assert_eq!(said(&app), None);
        loudest(&mut mixer, 0.1);
        assert_eq!(loudest(&mut mixer, 0.5), 0.0, "nothing is left of either");
    }

    #[test]
    fn nobody_talks_from_afar_or_behind_a_dialog() {
        let (mut app, people, _mixer) = street(&[(PedKind::Man(4), 300.0), (PedKind::Law(Crew::Cop), 20.0)]);
        app.update();
        assert_eq!(said(&app), None);
        app.world_mut().get_mut::<Ped>(people[0]).unwrap().position.x = 60.0;
        app.update();
        assert!(said(&app).is_some());
        app.world_mut().resource_mut::<Dialogs>().say("A mission");
        app.update();
        assert_eq!(said(&app), None);
    }

    #[test]
    fn who_is_bumped_into_complains() {
        for (kind, remark) in [
            (PedKind::Man(0), Remark::WatchIt),
            (PedKind::Man(4), Remark::WatchItGruff),
            (PedKind::Gang(1), Remark::MoveAway),
            (PedKind::FatWoman(2), Remark::NoTime),
        ] {
            let (mut app, people, _mixer) = street(&[(kind, 15.0)]);
            app.world_mut().resource_mut::<PlayerState>().vel = Vec2::X * 2.0;
            app.update();
            assert_eq!(said(&app), Some((people[0], remark)));
        }
    }
}
