//! With six stars nobody in a building trusts the player any more. Not in the
//! original.
//!
//! The people in the rooms are `actors.rs`' as long as there is peace. When the
//! player is in a room with six stars, people like those in the streets take
//! their places, who run, fight and die, `npcs.rs`. The dealer of Weapon-Nation
//! turns on the player, and all his weapons are free once he is dead; Burgers
//! World and @NLINEspot hand over their cash. The bowling alley lets the player
//! play for nothing until the police have had enough of it. Whoever dies stays
//! dead until the six stars are gone.
//!
//! The dealer of Weapon-Nation hates the friends of the player, too,
//! `companions.rs`. If they come in together, he tells them what he thinks of
//! them and shoots, whether there are stars or not.

use bevy::prelude::*;
use rand::Rng;

use crate::actors::{Actor, Role};
use crate::audio::{GameAudio, Line, Sfx};
use crate::beacons::{Beacons, Glow};
use crate::bowling::Bowling;
use crate::companions::{retort, Companions, Friend};
use crate::crime::{Crime, MAYHEM};
use crate::hud::Notices;
use crate::interiors::{corner, Place, BURGERS, COUNTER, GUN_SHOP, ONLINE, TORINA_ROOMS};
use crate::npcs::{Clerk, NewPed, Ped, PedKind, StandsFor, DEALERS_HEALTH};
use crate::player::PlayerState;

/// The bowling hall among the rooms.
pub const ALLEY: usize = TORINA_ROOMS + 3;
/// So often one plays before the police come.
pub const MOST_GAMES: u32 = 3;
/// The door is closed again, and they can be heard.
const WELCOME_STEPS: u32 = 10;
/// The dealer has said all he has to say, and shoots.
const BETRAYAL_STEPS: u32 = 300;
/// So long after a friend began to answer him he shoots, and the longest answer
/// is over.
const ANSWER_STEPS: u32 = 60;
const LAST_WORD_STEPS: u32 = 200;
/// For each of the friends he bears so many times as much more.
const STUBBORN: f32 = 0.6;
/// From one of his curses to the next.
const CURSE_STEPS: u32 = 190;
/// The man of @NLINEspot gives in.
const GIVES_IN_STEPS: u32 = 100;
/// In front of him.
const DESK: [f32; 2] = [392.0, 64.0];
/// Steps in which the music in Weapon-Nation sinks before it is cut off, and
/// how low.
const SINKING_STEPS: u32 = 100;
const LOWEST_PITCH: f32 = 0.35;

#[derive(Resource, Default)]
pub struct Holdup {
    /// The room where people of the streets stand in for its own.
    room: Option<usize>,
    /// Steps since the player came in, the first words then, and steps since
    /// the dealer cursed.
    steps: u32,
    welcome: Option<Line>,
    curse: u32,
    /// When he shoots, and when he curses for the first time.
    shoots: [u32; 2],
    /// Those the player has killed, or who died otherwise.
    fallen: Vec<Entity>,
    /// Steps since the dealer of Weapon-Nation died.
    silence: Option<u32>,
    /// Which of the two have handed over their cash.
    robbed: [bool; 2],
    /// Games of bowling for nothing.
    games: u32,
}

impl Holdup {
    /// Everything in Weapon-Nation is free.
    pub fn dealer_dead(&self) -> bool {
        self.silence.is_some()
    }

    /// The music in Weapon-Nation: its pitch, and how loud.
    pub fn music(&self) -> (f32, f32) {
        match self.silence {
            None => (1.0, 1.0),
            Some(steps) if steps < SINKING_STEPS => {
                (1.0 - (1.0 - LOWEST_PITCH) * steps as f32 / SINKING_STEPS as f32, 1.0)
            }
            Some(_) => (LOWEST_PITCH, 0.0),
        }
    }

    /// The police do not let the player bowl any more.
    pub fn alley_closed(&self) -> bool {
        self.games >= MOST_GAMES
    }

    /// One more game for nothing is over. `true` if it was the last.
    pub fn game_played(&mut self) -> bool {
        self.games += 1;
        self.alley_closed()
    }
}

/// What the dealer says to these friends of the player, and how many steps it
/// takes him.
fn rant(guests: &[Friend]) -> Option<(Line, u32)> {
    Some(match guests {
        [] => return None,
        [Friend::Eric] => (Line::WeaponsEric, 232),
        [Friend::Franky] => (Line::WeaponsFranky, 178),
        [_] => (Line::WeaponsCatboy, 207),
        [_, _] => (Line::WeaponsThree, 150),
        _ => (Line::WeaponsFour, 187),
    })
}

/// Run condition: where the player can fight. In a building only with six
/// stars or friends whom nobody there likes, and not in the middle of a game.
pub fn open_season(place: Res<Place>, crime: Res<Crime>, bowling: Res<Bowling>) -> bool {
    fighting(&place, &crime, &bowling)
}

pub fn fighting(place: &Place, crime: &Crime, bowling: &Bowling) -> bool {
    !place.indoors() || (crime.wanted >= MAYHEM || place.feud()) && !bowling.playing()
}

/// Who a person in a room is once the peace is over.
fn stand_in(role: Role) -> PedKind {
    match role {
        Role::GunDealer => PedKind::Clerk(Clerk::GunDealer),
        Role::Waitress => PedKind::Clerk(Clerk::Waitress),
        Role::WebDealer => PedKind::Clerk(Clerk::WebDealer),
        Role::Guest(look) => PedKind::Man(look % 5),
        Role::Lady(look) => PedKind::Woman(look % 4),
        Role::Friend(_) => PedKind::Man(0),
    }
}

/// The three police who end the bowling, by the door.
pub fn call_police(start: Vec2, arrivals: &mut MessageWriter<NewPed>) {
    for aside in [-22.0, 0.0, 22.0] {
        let kind = PedKind::Law(crate::npcs::Crew::Cop);
        arrivals.write(NewPed::indoors(kind, start + Vec2::new(aside, 0.0), 270.0));
    }
}

#[allow(clippy::too_many_arguments)]
pub fn hold_up(
    mut commands: Commands,
    place: Res<Place>,
    player: Res<PlayerState>,
    audio: Res<GameAudio>,
    mut crime: ResMut<Crime>,
    mut holdup: ResMut<Holdup>,
    mut beacons: ResMut<Beacons>,
    mut notices: ResMut<Notices>,
    mut companions: ResMut<Companions>,
    mut arrivals: MessageWriter<NewPed>,
    mut actors: Query<(Entity, &mut Actor, &mut Visibility)>,
    mut peds: Query<(Entity, &mut Ped, Option<&StandsFor>)>,
) {
    let holdup = &mut *holdup;
    if let Some(steps) = &mut holdup.silence {
        *steps = steps.saturating_add(1);
    }
    let war = crime.wanted >= MAYHEM || place.feud();
    let room = place.inside().filter(|_| war);
    if holdup.room != room {
        if let Some(left) = holdup.room {
            for (entity, ped, _) in &peds {
                if ped.indoors() {
                    commands.entity(entity).despawn();
                }
            }
            if war && crime.alive() {
                say_goodbye(left, holdup, &audio, &peds);
            }
        }
        holdup.room = room;
        (holdup.steps, holdup.curse) = (0, 0);
        if let Some(room) = room {
            holdup.welcome = move_in(&place, room, holdup, &mut notices, &mut arrivals, &mut actors);
            holdup.shoots = [BETRAYAL_STEPS; 2];
            let guests = place.guests();
            if let Some((line, steps)) = rant(&guests).filter(|_| room == GUN_SHOP) {
                holdup.welcome = Some(line);
                let said = WELCOME_STEPS + steps;
                holdup.shoots = [said; 2];
                if let Some((friend, line)) = retort(&guests) {
                    companions.answer_in(said, friend, line);
                    holdup.shoots = [said + ANSWER_STEPS, said + LAST_WORD_STEPS];
                }
            }
        }
    }
    if !war {
        // Peace: everybody is back, and has forgotten.
        if holdup.silence.is_some() || holdup.games > 0 || actors.iter().any(|(_, actor, _)| actor.away) {
            for (_, mut actor, mut visibility) in &mut actors {
                if std::mem::take(&mut actor.away) {
                    *visibility = Visibility::Inherited;
                }
            }
        }
        *holdup = Holdup::default();
        return;
    }
    let Some(room) = room else { return };
    holdup.steps += 1;

    let mut rng = rand::thread_rng();
    let mut clerk = None;
    for (entity, ped, stands_for) in &mut peds {
        let Some(StandsFor(actor)) = stands_for else { continue };
        if !ped.alive() {
            if !holdup.fallen.contains(actor) {
                holdup.fallen.push(*actor);
                if let PedKind::Clerk(who) = ped.kind {
                    mourn(who, holdup, &mut crime, &audio, &mut notices, &mut rng);
                }
            }
        } else if let PedKind::Clerk(who) = ped.kind {
            clerk = Some((who, entity));
        }
    }
    let Some((who, entity)) = clerk.filter(|_| crime.alive()) else { return };
    if holdup.steps == WELCOME_STEPS {
        if let Some(line) = holdup.welcome.take() {
            audio.say(line);
        }
    }
    let at = |spot: [f32; 2]| corner(room) + Vec2::from_array(spot);
    match who {
        Clerk::GunDealer => {
            let Ok((_, mut ped, _)) = peds.get_mut(entity) else { return };
            if holdup.steps >= holdup.shoots[0] && !ped.has_grudge() {
                ped.turn_on_player();
            }
            if ped.has_grudge() && holdup.steps >= holdup.shoots[1] {
                if holdup.curse == 0 {
                    audio.say(Line::WeaponsFight);
                }
                holdup.curse = (holdup.curse + 1) % CURSE_STEPS;
            }
        }
        Clerk::Waitress => {
            if !holdup.robbed[0] && beacons.entered(at(COUNTER), Glow::Indoors) {
                holdup.robbed[0] = true;
                hand_over(rng.gen_range(250..=500), &mut crime, &audio, &mut notices);
                audio.say(Line::BurgersMercy);
            } else if !holdup.robbed[0] && player.position().distance(at(COUNTER)) < 60.0 {
                notices.offer = "TAKE THE CASH".into();
            }
        }
        Clerk::WebDealer => {
            if holdup.steps == GIVES_IN_STEPS && !holdup.robbed[1] {
                audio.say(Line::OnlineGivesIn);
            }
            if holdup.steps < GIVES_IN_STEPS {
                return;
            }
            if !holdup.robbed[1] && player.position().distance(at(DESK)) < 60.0 {
                notices.offer = "TAKE THE CASH".into();
            }
            if beacons.entered(at(DESK), Glow::Indoors) {
                if std::mem::replace(&mut holdup.robbed[1], true) {
                    audio.say(Line::OnlineBroke);
                } else {
                    hand_over(rng.gen_range(250..=500), &mut crime, &audio, &mut notices);
                    audio.say(Line::OnlineMercy);
                }
            }
        }
    }
}

/// The people of the room become people who can run and die.
fn move_in(
    place: &Place,
    room: usize,
    holdup: &Holdup,
    notices: &mut Notices,
    arrivals: &mut MessageWriter<NewPed>,
    actors: &mut Query<(Entity, &mut Actor, &mut Visibility)>,
) -> Option<Line> {
    let corner = corner(room);
    let mut met = Vec::new();
    for (entity, mut actor, mut visibility) in actors {
        let at = actor.position - corner;
        if !(at.cmpge(Vec2::ZERO).all() && at.x < 4000.0) {
            continue;
        }
        actor.away = true;
        *visibility = Visibility::Hidden;
        if !holdup.fallen.contains(&entity) {
            met.push(actor.role);
            let person = NewPed::indoors(stand_in(actor.role), actor.position, actor.direction);
            let guests = place.guests().len() as f32;
            let person = if actor.role == Role::GunDealer && guests > 0.0 {
                person.bearing(DEALERS_HEALTH * (1.0 + STUBBORN * guests))
            } else {
                person
            };
            arrivals.write(person.standing_for(entity));
        }
    }
    match room {
        GUN_SHOP if met.contains(&Role::GunDealer) => Some(Line::WeaponsBetrayal),
        BURGERS if met.contains(&Role::Waitress) && !holdup.robbed[0] => Some(Line::BurgersRobbed),
        ONLINE if met.contains(&Role::WebDealer) && !holdup.robbed[1] => Some(Line::OnlineRobbed),
        ALLEY if !holdup.alley_closed() => {
            notices.answer("PLEASE DO NOT SHOOT! YOU BOWL FOR FREE".into());
            None
        }
        _ => None,
    }
}

fn say_goodbye(
    room: usize,
    holdup: &Holdup,
    audio: &GameAudio,
    peds: &Query<(Entity, &mut Ped, Option<&StandsFor>)>,
) {
    let lives = |clerk| peds.iter().any(|(_, ped, _)| ped.alive() && ped.kind == PedKind::Clerk(clerk));
    if room == ONLINE && !holdup.robbed[1] && lives(Clerk::WebDealer) {
        audio.say(Line::OnlineMercy);
    }
}

fn hand_over(cash: u32, crime: &mut Crime, audio: &GameAudio, notices: &mut Notices) {
    crime.money += cash;
    audio.play(Sfx::Money);
    notices.answer(format!("THEY GAVE YOU ${cash}"));
}

/// What the player gets out of the death of somebody behind a counter.
fn mourn(
    who: Clerk,
    holdup: &mut Holdup,
    crime: &mut Crime,
    audio: &GameAudio,
    notices: &mut Notices,
    rng: &mut impl Rng,
) {
    if who == Clerk::GunDealer {
        holdup.silence = Some(0);
        notices.answer("THE DEALER IS DEAD. ALL WEAPONS ARE FREE".into());
    } else if rng.gen_bool(0.5) {
        let cash = rng.gen_range(200..=600);
        crime.money += cash;
        audio.play(Sfx::Money);
        notices.answer(format!("EXTRA CASH FROM THE REGISTER: ${cash}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(room: usize, people: &[(Role, [f32; 2])]) -> App {
        let mut app = App::new();
        let mut place = Place::default();
        place.enter(room, Vec2::ZERO, 0.0);
        let mut player = PlayerState::default();
        player.place(corner(room) + Vec2::new(320.0, 60.0), 270.0);
        app.insert_resource(place)
            .insert_resource(player)
            .insert_resource(GameAudio::silent())
            .init_resource::<Crime>()
            .init_resource::<Holdup>()
            .init_resource::<Companions>()
            .init_resource::<Beacons>()
            .init_resource::<Notices>()
            .add_message::<NewPed>()
            .add_systems(Update, hold_up);
        for (role, at) in people {
            let mut actor = Actor::for_tests(corner(room) + Vec2::from_array(*at));
            actor.role = *role;
            app.world_mut().spawn((actor, Visibility::Inherited));
        }
        app
    }

    fn arrivals(app: &App) -> usize {
        app.world().resource::<Messages<NewPed>>().len()
    }

    fn away(app: &mut App) -> usize {
        app.world_mut().query::<&Actor>().iter(app.world()).filter(|actor| actor.away).count()
    }

    #[test]
    fn people_of_a_room_can_die_only_with_six_stars() {
        let mut app = app(BURGERS, &[(Role::Waitress, [320.0, 248.0]), (Role::Guest(3), [352.0, 200.0])]);
        app.update();
        assert_eq!((arrivals(&app), away(&mut app)), (0, 0));
        app.world_mut().resource_mut::<Crime>().set_wanted(MAYHEM);
        app.update();
        assert_eq!((arrivals(&app), away(&mut app)), (2, 2));
        // They are back once the player is forgiven.
        app.world_mut().resource_mut::<Crime>().forget();
        app.update();
        assert_eq!(away(&mut app), 0);
    }

    #[test]
    fn the_dealer_turns_on_the_player_and_his_music_dies_with_him() {
        let mut app = app(GUN_SHOP, &[(Role::GunDealer, [292.0, 212.0])]);
        app.world_mut().resource_mut::<Crime>().set_wanted(MAYHEM);
        app.update();
        let actor = app.world_mut().query_filtered::<Entity, With<Actor>>().single(app.world()).unwrap();
        let at = corner(GUN_SHOP) + Vec2::new(292.0, 212.0);
        let dealer = Ped::for_tests(PedKind::Clerk(Clerk::GunDealer), at);
        let dealer = app.world_mut().spawn((dealer, StandsFor(actor))).id();
        app.update();
        assert!(!app.world().get::<Ped>(dealer).unwrap().has_grudge());
        for _ in 0..BETRAYAL_STEPS {
            app.update();
        }
        assert!(app.world().get::<Ped>(dealer).unwrap().has_grudge());
        assert!(!app.world().resource::<Holdup>().dealer_dead());
        app.world_mut().get_mut::<Ped>(dealer).unwrap().die_for_tests();
        let mut heard = Vec::new();
        for _ in 0..SINKING_STEPS + 5 {
            app.update();
            heard.push(app.world().resource::<Holdup>().music());
        }
        assert!(app.world().resource::<Holdup>().dealer_dead());
        assert!(heard.windows(2).all(|two| two[1].0 <= two[0].0), "the pitch only falls");
        assert!(heard[50].0 < 0.75 && heard[50].1 == 1.0);
        assert_eq!(heard.last().unwrap().1, 0.0, "and then there is silence");
        // He is still dead when the player comes back.
        *app.world_mut().resource_mut::<Place>() = Place::default();
        app.update();
        app.world_mut().resource_mut::<Messages<NewPed>>().clear();
        app.world_mut().resource_mut::<Place>().enter(GUN_SHOP, Vec2::ZERO, 0.0);
        app.update();
        assert_eq!(arrivals(&app), 0);
    }

    #[test]
    fn the_dealer_fights_whoever_the_player_brings_along() {
        use crate::companions::Says;
        for guests in [&[Friend::Gomez][..], &[Friend::Binnibon, Friend::Eric]] {
            let mut app = app(GUN_SHOP, &[(Role::GunDealer, [292.0, 212.0])]);
            app.world_mut().resource_mut::<Place>().start_feud(guests);
            app.update();
            assert_eq!(arrivals(&app), 1, "without any star");
            let actor = app.world_mut().query_filtered::<Entity, With<Actor>>().single(app.world()).unwrap();
            let at = corner(GUN_SHOP) + Vec2::new(292.0, 212.0);
            let dealer = Ped::for_tests(PedKind::Clerk(Clerk::GunDealer), at);
            let dealer = app.world_mut().spawn((dealer, StandsFor(actor))).id();
            let [shoots, _] = app.world().resource::<Holdup>().shoots;
            for step in 2..=shoots {
                assert!(!app.world().get::<Ped>(dealer).unwrap().has_grudge(), "{step}");
                app.update();
            }
            assert!(app.world().get::<Ped>(dealer).unwrap().has_grudge());
            app.world_mut().get_mut::<Ped>(dealer).unwrap().die_for_tests();
            app.update();
            assert!(app.world().resource::<Holdup>().dealer_dead());
            // Next time he has forgotten.
            app.world_mut().resource_mut::<Place>().leave();
            app.update();
            assert!(!app.world().resource::<Holdup>().dealer_dead());
            assert_eq!(away(&mut app), 0);
        }
        // He knows the two heroes, and everybody has something to say.
        let line = |guests: &[Friend]| rant(guests).unwrap().0;
        assert_eq!(line(&[Friend::Eric]), Line::WeaponsEric);
        assert_eq!(line(&[Friend::Franky]), Line::WeaponsFranky);
        assert_eq!(line(&[Friend::Binnibon]), Line::WeaponsCatboy);
        assert_eq!(line(&Friend::ALL[..2]), Line::WeaponsThree);
        assert_eq!(line(&Friend::ALL[..3]), Line::WeaponsFour);
        assert_eq!(rant(&[]), None);
        assert_eq!(retort(&Friend::ALL[..2]), Some((Friend::Binnibon, Says::BinnibonDontHurtHim)));
    }

    #[test]
    fn both_shops_hand_over_their_cash_once() {
        for (room, role, clerk, spot) in [
            (BURGERS, Role::Waitress, Clerk::Waitress, COUNTER),
            (ONLINE, Role::WebDealer, Clerk::WebDealer, DESK),
        ] {
            let mut app = app(room, &[(role, [320.0, 248.0])]);
            app.world_mut().resource_mut::<Crime>().set_wanted(MAYHEM);
            app.add_systems(PreUpdate, crate::beacons::begin_beacons).init_resource::<crate::vehicles::DrivingState>();
            app.update();
            let actor = app.world_mut().query_filtered::<Entity, With<Actor>>().single(app.world()).unwrap();
            let ped = Ped::for_tests(PedKind::Clerk(clerk), corner(room) + Vec2::new(320.0, 248.0));
            app.world_mut().spawn((ped, StandsFor(actor)));
            for _ in 0..GIVES_IN_STEPS + 2 {
                app.update();
            }
            let money = |app: &App| app.world().resource::<Crime>().money;
            let before = money(&app);
            let visit = |app: &mut App| {
                for at in [corner(room) + Vec2::from_array(spot), corner(room) + Vec2::new(320.0, 60.0)] {
                    app.world_mut().resource_mut::<PlayerState>().place(at, 0.0);
                    app.update();
                    app.update();
                }
            };
            visit(&mut app);
            let after = money(&app);
            assert!((250..=500).contains(&(after - before)), "{clerk:?} {before} {after}");
            visit(&mut app);
            assert_eq!(money(&app), after, "{clerk:?}");
        }
    }

    #[test]
    fn the_police_end_the_third_game() {
        let mut holdup = Holdup::default();
        assert_eq!([(); 3].map(|()| holdup.game_played()), [false, false, true]);
        assert!(holdup.alley_closed());
    }

    #[test]
    fn one_fights_indoors_only_with_six_stars() {
        let (mut place, mut crime, bowling) = (Place::default(), Crime::default(), Bowling::default());
        assert!(fighting(&place, &crime, &bowling));
        place.enter(GUN_SHOP, Vec2::ZERO, 0.0);
        assert!(!fighting(&place, &crime, &bowling));
        crime.set_wanted(5);
        assert!(!fighting(&place, &crime, &bowling));
        crime.set_wanted(6);
        assert!(fighting(&place, &crime, &bowling));
        crime.forget();
        place.start_feud(&[]);
        assert!(!fighting(&place, &crime, &bowling));
        place.start_feud(&[Friend::Gomez]);
        assert!(fighting(&place, &crime, &bowling));
    }

    #[test]
    fn the_desk_can_be_reached() {
        let world = {
            let mut world = crate::world::town_collision();
            world.add_room(crate::interiors::read_plan(ONLINE).unwrap());
            world
        };
        let desk = corner(ONLINE) + Vec2::from_array(DESK);
        assert!(world.sees(crate::interiors::entrance(ONLINE), desk));
        assert!(!crate::player::blocked_at(&world, desk.x, desk.y, 7.0));
    }
}
