//! The story: eight missions, each started by walking into its marker and
//! otherwise left alone for as long as the player likes.
//!
//! Places, texts, rewards and rules are the original's. Its eighth mission was
//! never finished; the ending here is new. All of it is written for Eric: for
//! Franky, the two change places.

use bevy::prelude::*;

use crate::beacons::{Glow, Letter};
use crate::crime::Crime;
use crate::dialog::{Dialogs, Question};
use crate::heroes::Hero;
use crate::interiors::Place;
use crate::jobs::Jobs;
use crate::library::Library;
use crate::modelfmt::gm_to_bevy;
use crate::paint::Paint;
use crate::roads::Lane;
use crate::scene::Scene;
use crate::vehicles::{self, Autopilot, Driver};

pub const MISSIONS: usize = 8;

const ERIC_MARKER: Vec2 = Vec2::new(3960.0, 6400.0);
const BRUNO_MARKER: Vec2 = Vec2::new(5774.0, 7050.0);
const FATHERS_PLACE: Vec2 = vehicles::FATHERS_PLACE.0;
const HOSPITAL: Vec2 = Vec2::new(7568.0, 5136.0);
const FRANKYS_HOUSE: Vec2 = Vec2::new(5248.0, 4964.0);
const BURGERS_WORLD: Vec2 = Vec2::new(7345.0, 6190.0);
const BURGERS_DOOR: Vec2 = Vec2::new(7376.0, 6240.0);

const FIRST_GANG: [[f32; 2]; 3] = [[4800.0, 4776.0], [4790.0, 4730.0], [4816.0, 4736.0]];
const SECOND_GANG: [[f32; 2]; 3] = [[5100.0, 4480.0], [5136.0, 4528.0], [5100.0, 4610.0]];
const CLIENTS: [Vec2; 5] = [
    Vec2::new(3450.0, 7715.0),
    Vec2::new(5504.0, 4329.0),
    Vec2::new(3660.0, 3396.0),
    Vec2::new(6963.0, 3409.0),
    Vec2::new(4828.0, 7628.0),
];
const BRIEFCASES: [Vec2; 3] = [
    Vec2::new(3660.0, 6925.0),
    Vec2::new(9523.0, 9339.0),
    Vec2::new(6736.0, 3705.0),
];
const GUARDS: [[f32; 2]; 9] = [
    [3604.0, 6976.0],
    [3586.0, 6908.0],
    [3635.0, 6838.0],
    [9520.0, 9279.0],
    [9600.0, 9300.0],
    [9587.0, 9416.0],
    [6686.0, 3615.0],
    [6827.0, 3660.0],
    [6980.0, 3675.0],
];
const GOODS: [Vec2; 4] = [
    Vec2::new(5408.0, 2032.0),
    Vec2::new(4512.0, 3925.0),
    Vec2::new(4844.0, 2889.0),
    Vec2::new(911.0, 1848.0),
];
const VAN_RETURN: Vec2 = Vec2::new(5734.0, 7160.0);
const LOUIS_START: Vec2 = Vec2::new(3328.0, 7088.0);
/// Louis is on his way to the north-east of the town.
const LOUIS_GOAL: Vec2 = Vec2::new(7177.0, 2174.0);

/// Units of time a delivery may take, and how much one step uses up.
const DELIVERY_TIME: f32 = 100.0;
const TIME_STEP: f32 = 0.03;

const PHONE_HINT: &str = "Press {phone} to\nanswer your phone.";
const GANG_HINT: &str = "Find the 'West Gang' members and\neliminate them!";
const RAM_HINT: &str = "Get into your father's old car.";
const RETRY: &str = "MISSION FAILED.\nTRY THIS MISSION AGAIN?";

const FRANKY_THANKS: [&str; 3] = [
    "Thanks for the ride bro. Now listen. I was going home last night on my bike and I heard a gunshot. The only thing I remember was the face of a member of the 'West Gang' pointing at me with a pistol. Then I fell of my bike and I woke up at the hospital.",
    "I didn't do anything wrong to them bro I swear!",
    "- Relax bro. Go to your house and rest a little. I'll see what I can do with them later. Just leave it to me...",
];
const FIRST_CALL: [&str; 4] = [
    "Dude do you understand what have you done? Don't mess with those guys, you have no idea what they can do.",
    "- Relax man, I know what I'm doing.",
    "- Anyway, can you come pick me up. I need you to meet someone that can help you get some easy money.",
    "- Easy money sounds like a nice idea. I'm on my way.",
];
const EASY_MONEY: [&str; 6] = [
    "Hey bro. Are you curious about the 'easy money' job?",
    "- Let me guess... I have to kill somebody?",
    "- No bro. We talk about clean stuff here trust me. It's a delivery job for this 'Burgers World' here. How fast are you on two wheels?",
    "- On a Vespa? Are you kidding me? This sucks bro.",
    "- Come on dude. It's very easy money. You get paid 60$ for every succesfull delivery. Do 5 deliveries and you will get 300$.",
    "- Ok I'll do it. I just need the money.",
];
const SECOND_CALL: [&str; 4] = [
    "How was your first job bro?",
    "- That was easy, but I need more money bro. I can't drive around with my fathers old car. I will need a new one but I don't have the money.",
    "- I see... You will need something more from just a job with a Vespa. I know someone who can help you. Take your car and come to my place to pick me up.",
    "- I hope it's something good this time.",
];
const LOST_CAR: [&str; 3] = [
    "Eric what happened to your car?",
    "- Those b*stards are going to pay for this! They have destroyed my car bro.",
    "I can see that you will need some help and a lot of money for a new car. I know just the guy. Get some rest and come to see me later.",
];
const ABOUT_BRUNO: [&str; 6] = [
    "Eric what's up bro! I want you to meet someone and I'm pretty sure you may already know him....",
    "- That ''already know him'' didn't sound well to me. Who is he?",
    "- His name is Bruno Rastelli and he can realy help you.",
    "- Bruno Rastelli..! The head of the mafia? You must be kidding me!",
    "- Relax bro I know him well. He is a nice guy and he has helped me a lot. Take my car and go to meet him. I've already told him and he knows about you.",
    "- I hope you know what you're doing...",
];
const BRUNOS_ADVANCE: [&str; 3] = [
    "1 hour later.",
    "You have received 500$ from Bruno Rastelli in advance for your cooperation.",
    "You can now do missions with Bruno.",
];
const GOODS_TALK: [&str; 3] = [
    "I have some stuff I need you to deliver. Don't ask anything, just do your job and you will get your money. Am I clear?",
    "- Yes boss, don't worry about that.",
    "- Good... Now drive the van and go to these locations and be carefull with the merchandise.",
];

/// What is left of the mission that is being played.
#[derive(Default)]
struct Play {
    number: usize,
    stage: usize,
    /// Steps since the stage began.
    age: u32,
    /// Deliveries made, and the like.
    count: usize,
    time: f32,
    vehicle: Option<Entity>,
    friend: Option<Entity>,
    things: Vec<(Entity, Vec2)>,
    places: Vec<Vec2>,
}

impl Play {
    fn go(&mut self, stage: usize) {
        self.stage = stage;
        self.age = 0;
    }
}

/// What the player had when the mission began; a second try starts from there.
struct Checkpoint {
    money: u32,
    health: f32,
    armor: f32,
    ammo: Vec<u16>,
}

#[derive(Resource, Default)]
pub struct Story {
    play: Option<Play>,
    checkpoint: Option<Checkpoint>,
    /// This one failed, and the player has not been asked yet.
    failed: Option<usize>,
    pub ringing: bool,
}

impl Story {
    pub fn busy(&self) -> bool {
        self.play.is_some() || self.failed.is_some()
    }
}

/// Pictures that only missions use.
#[derive(Resource)]
pub struct Props {
    case: Handle<Mesh>,
    leather: Handle<Paint>,
}

pub fn setup_missions(mut commands: Commands, mut library: Library) {
    let props = Props {
        case: library.block([13.0, 8.0, 3.5]),
        leather: library.solid("b_background1988"),
    };
    commands.insert_resource(props);
}

fn marker(mission: usize) -> Vec2 {
    if mission < 5 {
        ERIC_MARKER
    } else {
        BRUNO_MARKER
    }
}

/// The friend calls for the first five missions, Bruno Rastelli for the others.
fn letter(mission: usize, hero: Hero) -> Letter {
    if mission < 5 {
        Letter::Friend(hero.friend())
    } else {
        Letter::Bruno
    }
}

pub fn play_story(
    mut story: ResMut<Story>,
    props: Res<Props>,
    place: Res<Place>,
    jobs: Res<Jobs>,
    mut scene: Scene,
) {
    let story = &mut *story;
    story.ringing = false;

    if let Some(number) = story.failed {
        if scene.dialogs.answer(Question::RetryMission).is_some_and(|again| {
            story.failed = None;
            again
        }) {
            if let Some(point) = story.checkpoint.take() {
                scene.crime.money = point.money;
                scene.crime.health = point.health;
                scene.crime.armor = point.armor;
                scene.weapons.restore(&point.ammo);
            }
            scene.crime.forget();
            scene.place_player(marker(number), 270.0);
            begin(story, &mut scene, number);
        }
        return;
    }

    let Some(mut play) = story.play.take() else {
        let next = scene.progress.missions;
        if next >= MISSIONS || jobs.busy() || place.indoors() {
            return;
        }
        let at = marker(next);
        let glow = Glow::Purple(letter(next, scene.progress.hero));
        if !scene.on_foot() {
            scene.beacons.show(at, glow);
        } else if scene.beacons.entered(at, glow) {
            scene.save();
            begin(story, &mut scene, next);
        }
        return;
    };

    play.age += 1;
    // The town stands still behind a door, and so does the mission.
    if place.indoors() {
        story.play = Some(play);
        return;
    }
    let outcome = if scene.crime.alive() || scene.crime.is_down() {
        step(&mut play, &mut scene, &props, &mut story.ringing)
    } else {
        Outcome::Failed
    };
    let hint = scene.progress.hero.tell(&scene.notices.hint);
    scene.notices.hint = hint;
    match outcome {
        Outcome::Goes => story.play = Some(play),
        Outcome::Passed(reward) => {
            clean_up(&mut play, &mut scene);
            story.checkpoint = None;
            scene.progress.missions = play.number + 1;
            if scene.progress.missions == MISSIONS {
                scene.notices.message("TRAINER UNLOCKED: IT IS ON YOUR PHONE".into());
            }
            scene.pass(reward);
        }
        Outcome::Failed => {
            clean_up(&mut play, &mut scene);
            story.failed = Some(play.number);
        }
    }
}

/// Steps to get back on one's feet before the question comes up.
const PAUSE: u32 = 25;

/// Ask once the player is up again.
pub fn offer_retry(
    story: Res<Story>,
    crime: Res<Crime>,
    mut waited: Local<u32>,
    mut dialogs: ResMut<Dialogs>,
) {
    if story.failed.is_none() || !crime.alive() {
        *waited = 0;
        return;
    }
    *waited = (*waited + 1).min(PAUSE + 1);
    if *waited == PAUSE {
        dialogs.ask(Question::RetryMission, RETRY);
    }
}

enum Outcome {
    Goes,
    Passed(u32),
    Failed,
}
use Outcome::{Failed, Goes, Passed};

fn begin(story: &mut Story, scene: &mut Scene, number: usize) {
    story.checkpoint = Some(Checkpoint {
        money: scene.crime.money,
        health: scene.crime.health,
        armor: scene.crime.armor,
        ammo: scene.weapons.ammo().to_vec(),
    });
    let mut play = Play {
        number,
        ..default()
    };
    match number {
        0 => {
            scene.tell(
                "Franky is waiting at the hospital. Get into your father's old car and go pick him up.",
            );
            play.vehicle = Some(fathers_car(scene));
            play.friend = Some(scene.cast_friend(HOSPITAL, 270.0));
        }
        1 => {
            scene.tell("Find those 'West Gang' members and teach them a lesson for Franky. You may need a weapon first.");
            scene.gangsters(&FIRST_GANG);
        }
        2 => scene.tell("Press {phone} to answer your phone."),
        3 => {
            scene.tell("Press {phone} to answer your phone.");
            let car = fathers_car(scene);
            if let Ok((_, mut vehicle, mut stepped)) = scene.vehicles.get_mut(car) {
                // It waits where the gang found it.
                vehicle.position = FATHERS_PLACE;
                vehicle.motion.heading = vehicles::FATHERS_PLACE.1;
                vehicle.motion.velocity = Vec2::ZERO;
                vehicle.locked = true;
                stepped.jump(vehicle.root());
            } else {
                play.count = 1;
            }
            play.vehicle = Some(car);
        }
        4 => {
            scene.tell("Meet Franky at his house.");
            play.friend = Some(scene.cast_friend(FRANKYS_HOUSE, 270.0));
            let spot = FRANKYS_HOUSE - Vec2::new(0.0, 200.0);
            play.vehicle = Some(scene.new_vehicle(&vehicles::MUSTANG, spot, 0.0, 1));
        }
        5 => {
            scene.tell("Eric, those 'West Gang' members owe me money. A lot of money. Take my money back and don't let anyone stand in your way.");
            scene.gangsters(&GUARDS);
        }
        6 => {
            for text in GOODS_TALK {
                scene.tell(text);
            }
            let spot = BRUNO_MARKER + Vec2::new(-40.0, 110.0);
            play.vehicle = Some(scene.new_vehicle(&vehicles::VAN, spot, 180.0, 0));
            play.places = GOODS.to_vec();
            play.time = DELIVERY_TIME;
        }
        _ => {
            scene.tell("Eric, I don't trust Louis anymore. Get in a car, follow him and find out where he goes. Don't let him see you.");
            let lane = Lane::nearest(LOUIS_START, 0.0);
            let start = lane.point(lane.progress(LOUIS_START).clamp(0.0, lane.length()));
            let car = scene.new_vehicle(&vehicles::H2, start, lane.direction(), 0);
            scene.commands.entity(car).entry::<vehicles::Vehicle>().and_modify(|mut vehicle| {
                vehicle.locked = true;
            });
            play.vehicle = Some(car);
        }
    }
    story.play = Some(play);
}

/// Father's old Ram, wherever the player left it.
fn fathers_car(scene: &mut Scene) -> Entity {
    let name = vehicles::FATHER_RAM.name;
    for (entity, mut vehicle, _) in &mut scene.vehicles {
        if vehicle.spec.name == name {
            vehicle.health = vehicle.health.max(60.0);
            return entity;
        }
    }
    scene.new_vehicle(&vehicles::FATHER_RAM, FATHERS_PLACE, vehicles::FATHERS_PLACE.1, 2)
}

fn clean_up(play: &mut Play, scene: &mut Scene) {
    if let Some(friend) = play.friend.take() {
        scene.dismiss(friend);
    }
    for (thing, _) in std::mem::take(&mut play.things) {
        scene.dismiss(thing);
    }
    scene.send_gang_away();
    let Some(vehicle) = play.vehicle else { return };
    if let Ok((_, mut vehicle, _)) = scene.vehicles.get_mut(vehicle) {
        vehicle.locked = false;
        vehicle.destination = None;
        // Everything but father's car goes the way of ordinary traffic.
        vehicle.passing |= vehicle.spec.name != vehicles::FATHER_RAM.name;
    }
}

/// Stay in the vehicle of the mission, or be sent back to it.
fn keep_driving(play: &Play, scene: &mut Scene, hint: &str) -> bool {
    let Some(vehicle) = play.vehicle else { return false };
    if scene.drives(vehicle) {
        return true;
    }
    if let Some(at) = scene.vehicle(vehicle).map(|vehicle| vehicle.position) {
        scene.beacons.show(at, Glow::Yellow);
        scene.beacons.target = Some(at);
    }
    scene.notices.hint = hint.into();
    false
}

const BACK_HINT: &str = "Get back to your car!";

fn step(play: &mut Play, scene: &mut Scene, props: &Props, ringing: &mut bool) -> Outcome {
    // New cars and people exist from the second step on.
    let settled = play.age > 2 || play.stage > 0;
    if settled {
        let lost = play.vehicle.is_some_and(|vehicle| scene.vehicle(vehicle).is_none());
        let expected = play.number == 3;
        if lost && !expected {
            return Failed;
        }
        if play
            .friend
            .is_some_and(|friend| !scene.actors.get(friend).is_ok_and(|friend| friend.unharmed()))
        {
            return Failed;
        }
    }
    match play.number {
        0 => fetch_franky(play, scene),
        1 => fight(play, scene),
        2 => deliver_burgers(play, scene, ringing),
        3 => lose_the_car(play, scene, ringing),
        4 => meet_bruno(play, scene),
        5 => get_the_money(play, scene, props),
        6 => drive_the_van(play, scene),
        _ => follow_louis(play, scene),
    }
}

fn say_all(scene: &mut Scene, texts: &[&str]) {
    for text in texts {
        scene.tell(*text);
    }
}

fn fetch_franky(play: &mut Play, scene: &mut Scene) -> Outcome {
    let car = play.vehicle.expect("father's car");
    match play.stage {
        0 => {
            if keep_driving(play, scene, RAM_HINT) {
                play.go(1);
            }
        }
        1 => {
            if !keep_driving(play, scene, BACK_HINT) {
                return Goes;
            }
            scene.notices.hint = "Go to the hospital and pick up Franky".into();
            scene.beacons.target = Some(HOSPITAL);
            let (position, stopped) = (scene.here(), scene.driving.speed <= 4.0);
            let friend = play.friend.expect("Franky");
            let Ok(mut franky) = scene.actors.get_mut(friend) else {
                return Goes;
            };
            let near = franky.position.distance(position) < 110.0;
            franky.goal = (near && stopped).then_some(position);
            let covered = scene
                .vehicle(car)
                .is_some_and(|car| car.covers(scene.actors.get(friend).unwrap().position, 14.0));
            if covered && stopped {
                scene.dismiss(friend);
                play.friend = None;
                scene.tell("FRIEND PICKED UP");
                scene.tell("Eric, long time no see bro! Must have been three years since you left. Welcome back dude. Take me home and I will tell you what hapened.");
                play.go(2);
            }
        }
        _ => {
            if !keep_driving(play, scene, BACK_HINT) {
                return Goes;
            }
            scene.notices.hint = "Take Franky back to his house".into();
            if scene.beacons.reached(FRANKYS_HOUSE, Glow::Yellow) && scene.stopped() {
                say_all(scene, &FRANKY_THANKS);
                return Passed(0);
            }
        }
    }
    Goes
}

/// True when nobody of the West Gang is left.
fn gang_beaten(play: &Play, scene: &mut Scene) -> bool {
    scene.notices.hint = GANG_HINT.into();
    let gang = scene.gang();
    scene.notices.enemies = gang.clone();
    scene.beacons.target = scene.nearest(gang.iter().copied());
    gang.is_empty() && play.age > 5
}

fn fight(play: &mut Play, scene: &mut Scene) -> Outcome {
    if gang_beaten(play, scene) {
        scene.crime.health = crate::crime::FULL_HEALTH;
        return Passed(0);
    }
    Goes
}

/// Let the phone ring; true once it is answered.
fn answer_phone(scene: &mut Scene, ringing: &mut bool) -> bool {
    scene.notices.hint = PHONE_HINT.into();
    let answered = std::mem::take(&mut scene.presses.phone);
    *ringing = !answered;
    answered
}

fn deliver_burgers(play: &mut Play, scene: &mut Scene, ringing: &mut bool) -> Outcome {
    match play.stage {
        0 => {
            if answer_phone(scene, ringing) {
                say_all(scene, &FIRST_CALL);
                play.friend = Some(scene.cast_friend(BURGERS_WORLD, 270.0));
                play.go(1);
                play.age = 0;
            }
            return Goes;
        }
        1 => {
            scene.notices.hint = "Meet Franky at 'Burgers World'".into();
            if scene.beacons.reached(BURGERS_WORLD, Glow::Yellow) && scene.on_foot() {
                say_all(scene, &EASY_MONEY);
                let spot = Vec2::new(7490.0, 6375.0);
                play.vehicle =
                    Some(scene.new_vehicle(&vehicles::DELIVERY_VESPA, spot, 270.0, 0));
                play.go(2);
            }
            return Goes;
        }
        2 if play.age < 4 => return Goes,
        2 => {
            // Franky goes inside and leaves the pavement to the Vespa.
            if let Some(friend) = play.friend {
                let gone = match scene.actors.get_mut(friend) {
                    Ok(mut franky) => {
                        franky.goal = Some(BURGERS_DOOR);
                        franky.position.distance(BURGERS_DOOR) < 6.0
                    }
                    Err(_) => true,
                };
                if gone {
                    scene.dismiss(friend);
                    play.friend = None;
                }
            }
            let hint = "Drive the 'Delivery Vespa' to start\nthe delivery job";
            if keep_driving(play, scene, hint) && play.friend.is_none() {
                play.go(3);
            }
            return Goes;
        }
        _ => {}
    }
    if !keep_driving(play, scene, "Get back on the 'Delivery Vespa'!") {
        return Goes;
    }
    if play.stage == 3 {
        scene.notices.hint = format!(
            "DELIVERY {}\nPick up the order from the\n'Burgers World'",
            play.count + 1
        );
        if scene.beacons.reached(BURGERS_WORLD, Glow::Yellow) && scene.stopped() {
            scene.audio.play(crate::audio::Sfx::Money);
            play.go(4);
        }
    } else {
        scene.notices.hint = "Deliver the order to the next client".into();
        if scene.beacons.reached(CLIENTS[play.count], Glow::Yellow) && scene.stopped() {
            scene.audio.play(crate::audio::Sfx::Money);
            play.count += 1;
            if play.count == CLIENTS.len() {
                return Passed(300);
            }
            play.go(3);
        }
    }
    Goes
}

fn lose_the_car(play: &mut Play, scene: &mut Scene, ringing: &mut bool) -> Outcome {
    let car = play.vehicle;
    match play.stage {
        0 => {
            // A car that was only just made is locked one step later.
            if let Some(Ok((_, mut vehicle, _))) = car.map(|car| scene.vehicles.get_mut(car)) {
                vehicle.locked = true;
            }
            if answer_phone(scene, ringing) {
                say_all(scene, &SECOND_CALL);
                play.go(1);
            }
        }
        1 => {
            scene.notices.hint = RAM_HINT.into();
            scene.beacons.target = Some(FATHERS_PLACE);
            scene.beacons.show(FATHERS_PLACE, Glow::Yellow);
            if scene.here().distance(FATHERS_PLACE) < 200.0 {
                if let Some(Ok((_, mut vehicle, _))) = car.map(|car| scene.vehicles.get_mut(car)) {
                    vehicle.health = 0.0;
                    vehicle.hit_by_player = false;
                }
                play.vehicle = None;
                play.go(2);
            }
        }
        2 => {
            if play.age == 80 {
                scene.tell("Sh*t, that was my car!");
                scene.gangsters(&SECOND_GANG);
                play.go(3);
            }
        }
        3 => {
            if gang_beaten(play, scene) {
                play.friend = Some(scene.cast_friend(FRANKYS_HOUSE, 270.0));
                play.go(4);
            }
        }
        _ => {
            if play.age < 3 {
                return Goes;
            }
            scene.notices.hint = "Talk to Franky".into();
            if scene.beacons.reached(FRANKYS_HOUSE, Glow::Yellow) && scene.on_foot() {
                say_all(scene, &LOST_CAR);
                return Passed(0);
            }
        }
    }
    Goes
}

fn meet_bruno(play: &mut Play, scene: &mut Scene) -> Outcome {
    match play.stage {
        0 => {
            scene.notices.hint = "Meet Franky at his house.".into();
            if scene.beacons.reached(FRANKYS_HOUSE, Glow::Yellow) && scene.on_foot() {
                say_all(scene, &ABOUT_BRUNO);
                play.go(1);
            }
        }
        _ => {
            if !keep_driving(play, scene, "Take Franky's car.") {
                return Goes;
            }
            scene.notices.hint = "Drive to Bruno Rastelli".into();
            if scene.beacons.reached(BRUNO_MARKER, Glow::Yellow) && scene.stopped() {
                scene.clock.skip_hours(1);
                say_all(scene, &BRUNOS_ADVANCE);
                return Passed(500);
            }
        }
    }
    Goes
}

fn get_the_money(play: &mut Play, scene: &mut Scene, props: &Props) -> Outcome {
    if play.stage == 0 {
        for at in BRIEFCASES {
            let case = scene.commands.spawn((
                Mesh3d(props.case.clone()),
                MeshMaterial3d(props.leather.clone()),
                Transform::from_translation(gm_to_bevy([at.x, at.y, 5.0])),
            ));
            play.things.push((case.id(), at));
        }
        play.go(1);
    }
    if play.stage == 1 {
        scene.notices.hint = format!(
            "Take the money back from the\n'West Gang' members. ({}/3)",
            BRIEFCASES.len() - play.things.len()
        );
        scene.notices.enemies = scene.gang();
        let nearest = scene.nearest(play.things.iter().map(|thing| thing.1));
        scene.beacons.target = nearest;
        for (_, at) in &play.things {
            scene.beacons.show(*at, Glow::Yellow);
        }
        let here = scene.here();
        if scene.on_foot() {
            if let Some(found) = play.things.iter().position(|thing| thing.1.distance(here) < 20.0)
            {
                let (case, _) = play.things.remove(found);
                scene.dismiss(case);
                scene.audio.play(crate::audio::Sfx::Money);
            }
        }
        if play.things.is_empty() {
            play.go(2);
        }
        return Goes;
    }
    scene.notices.hint = "Go back to Bruno".into();
    if scene.beacons.reached(BRUNO_MARKER, Glow::Yellow) && scene.stopped() {
        scene.tell("You are really good. Here is your reward.");
        return Passed(700);
    }
    Goes
}

fn drive_the_van(play: &mut Play, scene: &mut Scene) -> Outcome {
    let hint = if play.stage == 0 { "Get into the van." } else { BACK_HINT };
    let driving = keep_driving(play, scene, hint);
    if play.stage == 0 {
        if driving {
            play.go(1);
        }
        return Goes;
    }
    play.time -= TIME_STEP;
    scene.notices.status = format!("TIME: {:.0}", play.time.max(0.0));
    if play.time <= 0.0 {
        return Failed;
    }
    if !driving {
        return Goes;
    }
    scene.notices.hint = "Deliver the 'merchandise'".into();
    if play.places.is_empty() {
        scene.notices.hint = "Go back to Bruno".into();
        if scene.beacons.reached(VAN_RETURN, Glow::Yellow) && scene.stopped() {
            return Passed(800);
        }
        return Goes;
    }
    let stopped = scene.stopped();
    let mut places = std::mem::take(&mut play.places);
    places.retain(|place| !(scene.beacons.reached(*place, Glow::Yellow) && stopped));
    if places.len() < GOODS.len() - play.count {
        play.count = GOODS.len() - places.len();
        scene.audio.play(crate::audio::Sfx::Money);
    }
    let nearest = scene.nearest(places.iter().copied());
    scene.beacons.target = nearest;
    play.places = places;
    Goes
}

/// Too close below the first, too far above the second; steps of mercy.
const CLOSENESS: [f32; 2] = [225.0, 410.0];
const MERCY: usize = 45;

/// `closedist`
fn closeness(distance: f32) -> f32 {
    50.0 + distance / 4.0
}

fn follow_louis(play: &mut Play, scene: &mut Scene) -> Outcome {
    let car = play.vehicle.expect("Louis' car");
    let Some(louis) = scene.vehicle(car).map(|vehicle| vehicle.position) else {
        return Goes;
    };
    let distance = louis.distance(scene.here());
    scene.beacons.target = Some(louis);
    scene.notices.enemies = vec![louis];
    if play.stage == 0 {
        scene.notices.hint = "Get in to a car and follow Louis.\nDon't let him see you.".into();
        if distance < 1200.0 && scene.driving.active.is_some() {
            if let Ok((_, mut vehicle, _)) = scene.vehicles.get_mut(car) {
                let lane = Lane::nearest(vehicle.position, vehicle.motion.heading);
                vehicle.destination = Some(LOUIS_GOAL);
                vehicle.driver = Driver::Autopilot(Autopilot {
                    lane,
                    speed: 2.0,
                    wait: 0,
                    patience: 0,
                    back: 0,
                });
            }
            play.go(1);
        }
        return Goes;
    }
    if louis.distance(LOUIS_GOAL) < 260.0 {
        scene.tell("- So this is where you go, Louis... The 'West Gang' is waiting for him.");
        scene.tell("Good work Eric. Louis will not bother us again. Take this, you have earned it.");
        scene.tell("CONGRATULATIONS!\nYou have succesfully completed all the Missions of Crimelife: Rebuilt.");
        return Passed(900);
    }
    let close = closeness(distance);
    scene.notices.hint = "Follow Louis.\nDon't let him see you.".into();
    scene.notices.closeness = Some(close);
    scene.notices.status = match close {
        close if close < 260.0 => "Stay back!".into(),
        close if close > 370.0 => "You are losing him!".into(),
        _ => String::new(),
    };
    // The original gives up at once; a moment to react is fairer.
    play.count = if (CLOSENESS[0]..=CLOSENESS[1]).contains(&close) {
        play.count.saturating_sub(1)
    } else {
        play.count + 1
    };
    if play.count > MERCY {
        return Failed;
    }
    Goes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::blocked_at;
    use crate::world::town_collision;

    #[test]
    fn nobody_and_nothing_stands_inside_a_wall() {
        let world = town_collision();
        let gangs = FIRST_GANG.iter().chain(&SECOND_GANG).chain(&GUARDS);
        let mut spots: Vec<Vec2> = gangs.map(|spot| Vec2::from_array(*spot)).collect();
        spots.extend(BRIEFCASES);
        spots.extend(CLIENTS);
        spots.extend(GOODS);
        spots.extend([
            ERIC_MARKER,
            BRUNO_MARKER,
            FATHERS_PLACE,
            HOSPITAL,
            FRANKYS_HOUSE,
            BURGERS_WORLD,
            BURGERS_DOOR,
            VAN_RETURN,
            FRANKYS_HOUSE - Vec2::new(0.0, 200.0),
            BRUNO_MARKER + Vec2::new(-40.0, 110.0),
            Vec2::new(7490.0, 6375.0),
        ]);
        let stuck: Vec<Vec2> = spots
            .into_iter()
            .filter(|spot| blocked_at(&world, spot.x, spot.y, 5.0))
            .collect();
        assert!(stuck.is_empty(), "{stuck:?}");
    }

    #[test]
    fn louis_notices_what_the_original_lets_him_notice() {
        assert!(closeness(690.0) < CLOSENESS[0]);
        assert!((CLOSENESS[0]..CLOSENESS[1]).contains(&closeness(1000.0)));
        assert!(closeness(1450.0) > CLOSENESS[1]);
    }

    #[test]
    fn louis_finds_his_way() {
        let mut lane = Lane::nearest(LOUIS_START, 0.0);
        for turns in 0.. {
            if lane.point(lane.length()).distance(LOUIS_GOAL) < 200.0 {
                break;
            }
            assert!(turns < 40, "still under way at {}", lane.point(0.0));
            lane = lane.next_towards(LOUIS_GOAL);
        }
    }
}
