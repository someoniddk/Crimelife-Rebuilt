//! What people on the street say: to pass the time, when somebody bumps into
//! them, when guns go off or are pointed at them, and what the police and the
//! West Gang shout at the player. Only one of them speaks at a time.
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
use crate::escape::Escape;
use crate::npcs::{Crew, Ped, PedKind};
use crate::physics::STEPS_PER_SECOND;
use crate::player::{PlayerState, BODIES};
use crate::vehicles::Vehicle;

/// Passers-by talk to a player on foot who is this close.
const COMPANY: f32 = 120.0;
/// Whoever is after the player shouts from here, and shoots from there.
const SHOUTING: f32 = 420.0;
const SHOOTING: f32 = 200.0;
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
    BoogersYummy,
    BoogersSpeak,
    HotDogs,
    OutOfMyFace,
    RobbedAStore,
    MoveIt,
    CarShop,
    NewWig,
    DrugMoney,
    WeaponNation,
    BurgersEmployee,
    StandingAround,
    MyCar,
    WomanStop,
    WomanShit,
    DontKillMe,
    HitAndRun,
    WatchYourStep,
    TheLights,
    CardGame,
    WhatTheHell,
    WomanRun,
    CopFreeze,
    CopOpenFire,
    CopTheLaw,
    CopDead,
    CopArrest,
    CopRunning,
    CopResistingArrest,
    CopResisting,
    GangHomie,
    GangBro,
    GangSup,
    GangDontMess,
    GangDie,
    GangDieToo,
    GangWestGang,
    GangBones,
    GangInsult,
    GangShoot,
    GangForMoney,
    GangCurse,
    GangCrimeLife,
}

impl Remark {
    /// In declaration order: files in `audio/voices/peds`.
    pub const FILES: [&'static str; 60] = [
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
        "boogers_yummy",
        "boogers_speak",
        "hot_dogs",
        "out_of_my_face",
        "robbed_a_store",
        "move_it",
        "car_shop",
        "new_wig",
        "drug_money",
        "weapon_nation",
        "burgers_employee",
        "standing_around",
        "my_car",
        "woman_stop",
        "woman_shit",
        "dont_kill_me",
        "hit_and_run",
        "watch_your_step",
        "the_lights",
        "card_game",
        "what_the_hell",
        "woman_run",
        "cop_freeze",
        "cop_open_fire",
        "cop_the_law",
        "cop_dead",
        "cop_arrest",
        "cop_running",
        "cop_resisting_arrest",
        "cop_resisting",
        "gang_whats_up_homie",
        "gang_whats_up_bro",
        "gang_sup",
        "gang_dont_mess",
        "gang_die",
        "gang_die_too",
        "gang_west_gang_now",
        "gang_break_bones",
        "gang_insult",
        "gang_shoot_him",
        "gang_for_money",
        "gang_curse",
        "gang_crime_life",
    ];
}

/// Why somebody opens their mouth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Occasion {
    /// Nothing special.
    Company,
    /// The player walked into them, or nearly drove over them.
    Bumped,
    /// The player points a gun at them.
    Aimed,
    /// The player has knocked over one lamp post too many.
    LightsOut,
    /// The player has run somebody over.
    HitAndRun,
    /// They have stared into the barrel for long enough, and run.
    Threatened,
    /// The one who has had enough of the player, and draws a gun.
    FightsBack,
    /// Thrown out of their car.
    Robbed,
    Gunfire { by_player: bool },
    /// Hit by a bullet, and still standing.
    Hurt,
    /// After the player, and out of range.
    Pursuit,
    /// After the player, and close enough to shoot.
    Firefight,
}

impl Occasion {
    /// The more urgent interrupts the less urgent.
    fn urgency(self) -> usize {
        match self {
            Self::Company | Self::Bumped => 0,
            Self::Aimed | Self::LightsOut | Self::HitAndRun | Self::Pursuit | Self::Firefight => 1,
            Self::Robbed | Self::Threatened | Self::FightsBack | Self::Gunfire { .. } => 2,
            Self::Hurt => 3,
        }
    }

    /// Seconds without another remark as urgent as this one, once it is over.
    fn pause(self) -> std::ops::Range<f32> {
        match self {
            Self::Company | Self::Bumped => 5.0..12.0,
            Self::Aimed | Self::LightsOut | Self::HitAndRun => 1.0..3.0,
            Self::Pursuit | Self::Firefight => 2.0..5.0,
            Self::Robbed | Self::Threatened | Self::FightsBack | Self::Gunfire { .. } => 1.5..4.0,
            Self::Hurt => 1.0..2.5,
        }
    }
}

/// The old man in the olive shirt. Nobody else talks about boogers.
const BOOGER_MAN: PedKind = PedKind::Man(4);

/// What each of them has to say, if anything. Small talk is always in the same
/// voice for the same looks.
fn remarks(kind: PedKind, occasion: Occasion) -> &'static [Remark] {
    match kind {
        PedKind::Law(crew) => laws_remarks(crew, occasion),
        PedKind::Gang(_) => gangs_remarks(occasion),
        // What they have to say is recorded for them alone, see `holdup.rs`.
        PedKind::Clerk(_) => &[],
        PedKind::Woman(look) | PedKind::FatWoman(look) => womans_remarks(look, occasion),
        PedKind::Man(_) | PedKind::TallMan(_) => mans_remarks(kind, occasion),
    }
}

fn laws_remarks(crew: Crew, occasion: Occasion) -> &'static [Remark] {
    use Remark::*;
    match occasion {
        Occasion::Bumped => &[CopTheLaw],
        Occasion::Hurt => &[CopDead, CopOpenFire],
        // The army is not there to arrest anybody.
        Occasion::Pursuit if crew == Crew::Army => &[CopFreeze, CopRunning],
        Occasion::Pursuit => {
            &[CopFreeze, CopRunning, CopArrest, CopTheLaw, CopResistingArrest, CopResisting]
        }
        Occasion::Firefight if crew == Crew::Army => &[CopOpenFire, CopDead],
        Occasion::Firefight => &[CopOpenFire, CopDead, CopResisting, CopResistingArrest, CopFreeze],
        _ => &[],
    }
}

fn gangs_remarks(occasion: Occasion) -> &'static [Remark] {
    use Remark::*;
    match occasion {
        Occasion::Company => &[GangHomie, GangBro, GangSup],
        Occasion::Bumped | Occasion::Aimed => {
            &[GangDontMess, GangBones, GangForMoney, GangCrimeLife]
        }
        Occasion::Hurt => &[GangCurse, GangInsult, GangDieToo],
        Occasion::Pursuit => &[GangWestGang, GangShoot, GangCrimeLife, GangBones],
        Occasion::Firefight => {
            &[GangDie, GangDieToo, GangShoot, GangWestGang, GangInsult, GangCurse]
        }
        _ => &[],
    }
}

fn womans_remarks(look: usize, occasion: Occasion) -> &'static [Remark] {
    use Remark::*;
    match occasion {
        Occasion::Company => match look {
            0 => &[CarShop, NewWig, DrugMoney],
            2 => &[NoTime, CardGame],
            _ => &[WeaponNation, BurgersEmployee, StandingAround],
        },
        Occasion::Bumped => &[NoTime, WatchYourStep],
        Occasion::Aimed => &[WhatTheHell],
        Occasion::LightsOut => &[TheLights],
        Occasion::HitAndRun => &[HitAndRun],
        Occasion::Threatened => &[YouHaveAGun, DontHurtMe, DontKillMe, WomanShit, WomanRun],
        Occasion::FightsBack => &[WomanStop],
        Occasion::Robbed => &[MyCar, WomanStop],
        Occasion::Gunfire { by_player: true } => &[YouHaveAGun, DontHurtMe, WomanShit, WomanRun],
        Occasion::Gunfire { by_player: false } => &[DontHurtMe, WomanShit, WomanRun],
        Occasion::Hurt => &[DontHurtMe, DontKillMe, WomanStop],
        // Not one of them is ever after the player.
        Occasion::Pursuit | Occasion::Firefight => &[],
    }
}

fn mans_remarks(kind: PedKind, occasion: Occasion) -> &'static [Remark] {
    use Remark::*;
    let suit = kind == PedKind::TallMan(2);
    let young = matches!(kind, PedKind::Man(0 | 2 | 3));
    match occasion {
        Occasion::Company if kind == BOOGER_MAN => &[Boogers, BoogersYummy, BoogersSpeak],
        Occasion::Company if suit => &[Spying, HotDogs, RobbedAStore],
        Occasion::Company if young => &[BurgersWorld, NewCard],
        Occasion::Company => &[GreatTime],
        Occasion::Bumped if kind == BOOGER_MAN => &[WatchItGruff],
        Occasion::Bumped if suit => &[WatchItGruff, OutOfMyFace],
        Occasion::Bumped if young => &[WatchIt],
        Occasion::Bumped => &[MoveAway],
        // They only stare.
        Occasion::Aimed | Occasion::LightsOut | Occasion::HitAndRun => &[],
        Occasion::Threatened => &[HolyMove, RunAway, MoveIt, Stop],
        Occasion::FightsBack | Occasion::Pursuit | Occasion::Firefight => &[Stop, MoveIt],
        Occasion::Robbed => &[Stop],
        Occasion::Gunfire { by_player: true } => {
            &[CrazyShooter, ShootingEveryone, HolyMove, RunAway, MoveIt]
        }
        Occasion::Gunfire { by_player: false } => &[HolyMove, RunAway, MoveIt],
        Occasion::Hurt => &[KillingMe, Stop],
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
    rest: [u32; 4],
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
        // Who loses their nerve always lets the player know.
        (self.rest[urgency] == 0 || occasion == Occasion::Threatened)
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
    (crime, escape): (Res<Crime>, Res<Escape>),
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

    // Whoever has lost the player does not shout at them.
    if wish.is_empty() && crime.alive() && !escape.lost() && chatter.may_speak(Occasion::Pursuit) {
        let nearest = peds
            .iter()
            .filter(|(_, ped)| ped.attacks(crime.wanted))
            .map(|(entity, ped)| (entity, ped.position.distance(here)))
            .min_by(|one, other| one.1.total_cmp(&other.1));
        wish.extend(nearest.filter(|(_, distance)| *distance < SHOUTING).map(|(entity, distance)| {
            (entity, if distance < SHOOTING { Occasion::Firefight } else { Occasion::Pursuit })
        }));
    }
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
                .find(|(_, kind)| *kind == BOOGER_MAN)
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
    match speaker.filter(|ped| !dialogs.busy() && ped.indoors() == place.indoors()) {
        Some(ped) => audio.remark_from(ped.position.distance(player.position())),
        None => chatter.break_off(&audio),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OCCASIONS: [Occasion; 13] = [
        Occasion::Pursuit,
        Occasion::Firefight,
        Occasion::FightsBack,
        Occasion::Aimed,
        Occasion::LightsOut,
        Occasion::HitAndRun,
        Occasion::Threatened,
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
                let boogers = |remark: &Remark| Remark::FILES[*remark as usize].starts_with("boogers");
                let all = remarks(kind, occasion);
                let him = kind == PedKind::Man(4) && occasion == Occasion::Company;
                assert_eq!(all.iter().any(boogers), him, "{kind:?} {occasion:?}");
                assert_eq!(all.iter().all(boogers) && !all.is_empty(), him, "{kind:?} {occasion:?}");
            }
        }
        assert_eq!(remarks(PedKind::Man(4), Occasion::Company).len(), 3);
        assert_eq!(PedKind::Man(4).body_texture(), "s_tex_peds_4");
    }

    #[test]
    fn every_recording_is_used_with_the_right_voice() {
        use Remark::*;
        let mut used = Vec::new();
        for kind in everybody() {
            for occasion in OCCASIONS {
                for remark in remarks(kind, occasion) {
                    let womans = matches!(
                        remark,
                        NoTime | DontHurtMe | YouHaveAGun | CarShop | NewWig | DrugMoney
                            | WeaponNation | BurgersEmployee | StandingAround | MyCar | WomanStop
                            | WomanShit | DontKillMe | HitAndRun | WatchYourStep | TheLights
                            | CardGame | WhatTheHell | WomanRun
                    );
                    assert_eq!(womans, kind.is_woman(), "{kind:?} {remark:?}");
                    let file = Remark::FILES[*remark as usize];
                    let whose = (file.starts_with("cop_"), file.starts_with("gang_"));
                    let who = (matches!(kind, PedKind::Law(_)), matches!(kind, PedKind::Gang(_)));
                    assert_eq!(whose, who, "{kind:?} {remark:?}");
                    used.push(*remark as usize);
                }
                let civilian = !matches!(kind, PedKind::Law(_) | PedKind::Gang(_));
                let stares = !kind.is_woman() && occasion.urgency() == 1
                    || matches!(occasion, Occasion::Pursuit | Occasion::Firefight);
                assert!(!civilian || stares || !remarks(kind, occasion).is_empty());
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
            .init_resource::<Escape>()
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

    fn about_boogers(app: &App, who: Entity) -> bool {
        said(app).is_some_and(|(speaker, remark)| {
            speaker == who && remarks(BOOGER_MAN, Occasion::Company).contains(&remark)
        })
    }

    fn loudest(mixer: &mut crate::mixer::Mixer, seconds: f32) -> f32 {
        let samples = (seconds * 2.0 * crate::mixer::RATE as f32) as usize;
        mixer.take(samples).fold(0.0, |most, value| value.abs().max(most))
    }

    #[test]
    fn he_talks_once_to_who_comes_near_and_stops_for_it() {
        let (mut app, people, mut mixer) = street(&[(PedKind::Man(4), 60.0), (PedKind::Man(1), 50.0)]);
        app.update();
        assert!(about_boogers(&app, people[0]));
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
        assert!(about_boogers(&app, people[0]));
        let shot = Occasion::Gunfire { by_player: true };
        app.world_mut().write_message(Provoked { who: people[1], occasion: shot });
        app.update();
        let (who, remark) = said(&app).unwrap();
        assert_eq!(who, people[1]);
        assert!(remarks(PedKind::Woman(0), shot).contains(&remark));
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
    fn who_loses_their_nerve_does_not_wait_for_a_pause() {
        let (mut app, people, _mixer) = street(&[(PedKind::Man(0), 200.0), (PedKind::Woman(1), 200.0)]);
        for who in people {
            app.world_mut().write_message(Provoked { who, occasion: Occasion::Threatened });
            app.update();
            assert_eq!(said(&app).unwrap().0, who);
            while said(&app).is_some() {
                app.update();
            }
            assert!(app.world().resource::<Chatter>().rest[2] > 0);
        }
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
    fn the_police_shout_only_at_who_is_wanted() {
        let (mut app, people, _mixer) = street(&[(PedKind::Law(Crew::Cop), 150.0)]);
        app.update();
        assert_eq!(said(&app), None);
        app.world_mut().resource_mut::<Crime>().wanted = 2;
        app.update();
        let (who, remark) = said(&app).unwrap();
        assert_eq!(who, people[0]);
        let cop = PedKind::Law(Crew::Cop);
        assert!(remarks(cop, Occasion::Firefight).contains(&remark));
        while said(&app).is_some() {
            app.update();
        }
        // He takes a breath, runs after the player and goes on.
        app.world_mut().get_mut::<Ped>(people[0]).unwrap().position.x = 400.0;
        let mut quiet = 0;
        while said(&app).is_none() {
            app.update();
            quiet += 1;
            assert!(quiet < 6 * STEPS_PER_SECOND as u32);
        }
        assert!(quiet > STEPS_PER_SECOND as u32);
        assert!(remarks(cop, Occasion::Pursuit).contains(&said(&app).unwrap().1));
    }

    #[test]
    fn the_west_gang_greets_who_leaves_it_alone() {
        let (mut app, people, _mixer) = street(&[(PedKind::Gang(1), 60.0)]);
        app.update();
        let (who, remark) = said(&app).unwrap();
        assert_eq!(who, people[0]);
        assert!(remarks(PedKind::Gang(1), Occasion::Company).contains(&remark));
    }

    #[test]
    fn who_is_bumped_into_complains() {
        for kind in [PedKind::Man(0), PedKind::Man(4), PedKind::Gang(1), PedKind::FatWoman(2)] {
            let (mut app, people, _mixer) = street(&[(kind, 15.0)]);
            app.world_mut().resource_mut::<PlayerState>().vel = Vec2::X * 2.0;
            app.update();
            let (who, remark) = said(&app).unwrap();
            assert_eq!(who, people[0]);
            assert!(remarks(kind, Occasion::Bumped).contains(&remark));
        }
    }
}
