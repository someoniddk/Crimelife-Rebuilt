//! Ways to earn money besides the story: races, the taxi, the fire brigade,
//! the garage that pays for stolen cars and, in Torina City, the ambulance. All
//! of them can be left alone. Each town has its own streets for them; a saved
//! game is always in one town, so its races and thefts count for that one.

use bevy::prelude::*;
use rand::Rng;

use crate::achievements::Achievement;
use crate::actors::Role;
use crate::cities::City;
use crate::audio::{GameAudio, Sfx};
use crate::beacons::Glow;
use crate::controls::{Action, Doing};
use crate::dialog::Question;
use crate::effects::Effect;
use crate::interiors::Place;
use crate::library::Library;
use crate::missions::Story;
use crate::modelfmt::gm_to_bevy;
use crate::physics::direction_vector;
use crate::player::{CameraRig, PlayerState};
use crate::scene::Scene;
use crate::steps::Stepped;
use crate::thrown::Blaze;
use crate::vehicles::{DrivingState, Vehicle, AMBULANCE, FIRE_TRUCK, TAXI};
use crate::world::CollisionWorld;

struct Race {
    reward: u32,
    start: Vec2,
    direction: f32,
    time: f32,
    points: &'static [[f32; 2]],
}

/// What a town offers.
struct Work {
    race_marker: Vec2,
    races: &'static [Race],
    /// Where clients wait and fires break out.
    addresses: &'static [Vec2],
    garage: Vec2,
    garage_marker: Vec2,
    /// Name in the original, name of the vehicle here, reward.
    thefts: &'static [(&'static str, &'static str, u32)],
    /// Where the ambulance brings its patients; without it there is no
    /// ambulance job.
    hospital: Option<Vec2>,
}

const SEASIDE: Work = Work {
    race_marker: Vec2::new(4472.0, 2330.0),
    races: &RACES,
    addresses: &ADDRESSES,
    garage: Vec2::new(7040.0, 6944.0),
    garage_marker: Vec2::new(7110.0, 6994.0),
    thefts: &THEFTS,
    hospital: None,
};

/// Crimelife 2 has none of these: its streets are chosen from its map, with
/// Crimelife 3's rewards and times.
const TORINA: Work = Work {
    race_marker: Vec2::new(-34650.0, 1700.0),
    races: &TORINA_RACES,
    addresses: &TORINA_ADDRESSES,
    // A yard by the docks.
    garage: Vec2::new(-25440.0, 2980.0),
    garage_marker: Vec2::new(-25370.0, 3030.0),
    thefts: &TORINA_THEFTS,
    // On the street before the hospital.
    hospital: Some(Vec2::new(-33328.0, 4620.0)),
};

fn work_in(city: City) -> &'static Work {
    match city {
        City::Seaside => &SEASIDE,
        City::Torina => &TORINA,
    }
}

const RACES: [Race; 5] = [
    Race {
        reward: 200,
        start: Vec2::new(4337.0, 2193.0),
        direction: 0.0,
        time: 40.0,
        points: &[
            [5492.0, 2174.0],
            [7173.0, 2174.0],
            [7280.0, 3265.0],
            [7466.0, 5090.0],
            [7196.0, 6712.0],
            [5275.0, 6768.0],
            [3410.0, 7214.0],
            [3348.0, 8310.0],
        ],
    },
    Race {
        reward: 400,
        start: Vec2::new(4935.0, 1150.0),
        direction: 270.0,
        time: 40.0,
        points: &[
            [4933.0, 2082.0],
            [4933.0, 3270.0],
            [5162.0, 4950.0],
            [5162.0, 6215.0],
            [4930.0, 6900.0],
            [4952.0, 8300.0],
            [7200.0, 8330.0],
        ],
    },
    Race {
        reward: 600,
        start: Vec2::new(4580.0, 8340.0),
        direction: 180.0,
        time: 40.0,
        points: &[
            [3380.0, 8318.0],
            [3355.0, 6200.0],
            [3355.0, 3360.0],
            [4930.0, 3299.0],
            [6075.0, 3266.0],
            [6095.0, 1050.0],
        ],
    },
    Race {
        reward: 800,
        start: Vec2::new(2190.0, 2146.0),
        direction: 0.0,
        time: 50.0,
        points: &[
            [3310.0, 2146.0],
            [4832.0, 2190.0],
            [4957.0, 4092.0],
            [6368.0, 4236.0],
            [7460.0, 4859.0],
            [7257.0, 6128.0],
            [7222.0, 8305.0],
        ],
    },
    Race {
        reward: 1000,
        start: Vec2::new(4819.0, 7190.0),
        direction: 180.0,
        time: 50.0,
        points: &[
            [3585.0, 7187.0],
            [3363.0, 5826.0],
            [3386.0, 4326.0],
            [4954.0, 4222.0],
            [7133.0, 4210.0],
            [8294.0, 3602.0],
            [10160.0, 2910.0],
        ],
    },
];
/// Both run down by this much in a step.
const COUNTDOWN_STEP: f32 = 0.05;
const TIME_STEP: f32 = 0.03;
/// Half the width of the gate that marks a point of a race.
const GATE: f32 = 70.0;

const ADDRESSES: [Vec2; 11] = [
    Vec2::new(2400.0, 1600.0),
    Vec2::new(3472.0, 6944.0),
    Vec2::new(3232.0, 7632.0),
    Vec2::new(3856.0, 8482.0),
    Vec2::new(4192.0, 8240.0),
    Vec2::new(7104.0, 8432.0),
    Vec2::new(7328.0, 6432.0),
    Vec2::new(5872.0, 6144.0),
    Vec2::new(5824.0, 4336.0),
    Vec2::new(5408.0, 2032.0),
    Vec2::new(6288.0, 2256.0),
];
const TORINA_RACES: [Race; 5] = [
    Race {
        reward: 200,
        start: Vec2::new(-37000.0, 1144.0),
        direction: 0.0,
        time: 40.0,
        points: &[[-34814.0, 1144.0], [-34814.0, 2051.0], [-33538.0, 2051.0], [-33538.0, 3965.0], [-34814.0, 3965.0], [-36656.0, 3965.0]],
    },
    Race {
        reward: 400,
        start: Vec2::new(-34814.0, 2700.0),
        direction: 90.0,
        time: 40.0,
        points: &[[-34814.0, 1144.0], [-31866.0, 1144.0], [-28000.0, 1144.0], [-23616.0, 1144.0]],
    },
    Race {
        reward: 600,
        start: Vec2::new(-36656.0, 2400.0),
        direction: 270.0,
        time: 40.0,
        points: &[[-36656.0, 3965.0], [-36300.0, 4200.0], [-36387.0, 5000.0], [-36464.0, 6500.0], [-36398.0, 8000.0], [-36403.0, 9500.0], [-36370.0, 11000.0], [-36337.0, 12500.0]],
    },
    Race {
        reward: 800,
        start: Vec2::new(-22593.0, 2590.0),
        direction: 90.0,
        time: 50.0,
        points: &[[-22593.0, 764.0], [-28000.0, 764.0], [-34814.0, 764.0], [-34814.0, 2051.0], [-34814.0, 3965.0]],
    },
    Race {
        reward: 1000,
        start: Vec2::new(-36337.0, 12800.0),
        direction: 90.0,
        time: 50.0,
        points: &[[-36370.0, 11000.0], [-36403.0, 9500.0], [-36398.0, 8000.0], [-36464.0, 6500.0], [-36387.0, 5000.0], [-36300.0, 4200.0], [-36656.0, 3965.0], [-37360.0, 3965.0], [-37360.0, 764.0], [-33538.0, 764.0]],
    },
];
const TORINA_ADDRESSES: [Vec2; 11] = [
    Vec2::new(-36480.0, 592.0),
    Vec2::new(-37520.0, 1232.0),
    Vec2::new(-37528.0, 1776.0),
    Vec2::new(-33816.0, 608.0),
    Vec2::new(-32232.0, 616.0),
    Vec2::new(-32632.0, 2248.0),
    Vec2::new(-33696.0, 2832.0),
    Vec2::new(-34648.0, 3056.0),
    Vec2::new(-34400.0, 3808.0),
    Vec2::new(-37320.0, 4120.0),
    Vec2::new(-32608.0, 3888.0),
];
const LEVELS: u32 = 10;
const LEVEL_PAY: u32 = 50;
const BONUS: u32 = 1000;

/// Seconds of the fire brigade: the original counts a game minute as one.
const FIRE_TIME: f32 = 30.0;
const FIRE_EXTRA: f32 = 20.0;
const FIRE_CLOCK: f32 = 0.7 / 40.0;
const FIRE_STRENGTH: f32 = 300.0;
const WATER_STRENGTH: f32 = 2.5;
const WATER_REACH: f32 = 42.0;

/// Ambulance: like the fire brigade, against the clock.
const AMBULANCE_TIME: f32 = 40.0;
const AMBULANCE_EXTRA: f32 = 25.0;

const THEFTS: [(&str, &str, u32); 15] = [
    ("Mercury", "Mercury", 300),
    ("Probe", "Probe", 350),
    ("Dodge Ram", "Ram", 380),
    ("Impala", "Lowrider", 400),
    ("Mustang", "Mustang", 420),
    ("Vespa", "Vespa", 350),
    ("Taxi", "Taxi", 320),
    ("Van", "Van", 400),
    ("Golf GTI", "Golf", 420),
    ("MCB-250", "Cross bike", 500),
    ("Cop Car", "Police car", 550),
    ("R8", "R8", 750),
    ("Gallardo", "Gallardo", 800),
    ("FBI Truck", "FBI truck", 900),
    ("Tank", "Tank", 5000),
];
/// What can be found in Torina City: parked there or driving by. Those are
/// the cars of Crimelife 2, and Crimelife 3's fire engine.
const TORINA_THEFTS: [(&str, &str, u32); 12] = [
    ("Buick", "Buick", 300),
    ("Kia Rio", "Rio", 320),
    ("Pickup", "Pickup", 350),
    ("Box Truck", "Box truck", 400),
    ("Mustang", "Mustang", 420),
    ("Taxi", "Taxi", 420),
    ("BMW", "BMW", 450),
    ("Hummer H2", "H2", 500),
    ("Chopper", "Chopper", 550),
    ("Ambulance", "Ambulance", 600),
    ("Fire Truck", "Fire truck", 700),
    ("Cop Car", "Police car", 800),
];

enum Job {
    Race {
        number: usize,
        countdown: f32,
        time: f32,
        next: usize,
    },
    Taxi {
        taxi: Entity,
        level: u32,
        address: usize,
        client: Option<Entity>,
        age: u32,
    },
    Fire {
        truck: Entity,
        level: u32,
        time: f32,
        address: usize,
        fire: Entity,
        age: u32,
    },
    Ambulance {
        van: Entity,
        level: u32,
        time: f32,
        address: usize,
        /// Still waiting to be picked up.
        patient: Option<Entity>,
        age: u32,
    },
}

#[derive(Resource, Default)]
pub struct Jobs {
    job: Option<Job>,
    /// A lost race that may be tried again.
    lost: Option<usize>,
    /// The player is busy with Gang Mayhem, `mayhem.rs`.
    pub elsewhere: bool,
}

impl Jobs {
    pub fn busy(&self) -> bool {
        self.job.is_some() || self.lost.is_some() || self.elsewhere
    }
}

/// Where the races and the car thefts of Torina City begin, for its map.
pub fn torina_s_markers() -> [Vec2; 2] {
    [TORINA.race_marker, TORINA.garage_marker]
}

fn another_address(work: &Work, last: usize) -> usize {
    let mut rng = rand::thread_rng();
    let count = work.addresses.len();
    (last + rng.gen_range(1..count)) % count
}

pub fn work(mut jobs: ResMut<Jobs>, story: Res<Story>, place: Res<Place>, mut scene: Scene) {
    let asks = std::mem::take(&mut scene.presses.job);
    let jobs = &mut *jobs;
    let work = work_in(scene.progress.city);
    if place.indoors() || jobs.elsewhere {
        return;
    }
    if let Some(number) = jobs.lost {
        if let Some(again) = scene.dialogs.answer(Question::RetryRace) {
            jobs.lost = None;
            if again && scene.driving.active.is_some() && !story.busy() {
                jobs.job = Some(start_race(&mut scene, work, number));
            }
        }
        return;
    }
    let Some(job) = jobs.job.take() else {
        if !story.busy() {
            jobs.job = find_work(&mut scene, work, asks);
        }
        return;
    };
    if scene.dialogs.answer(Question::CancelJob) == Some(true) {
        stop(&mut scene, job);
        return;
    }
    jobs.job = match job {
        Job::Race {
            number,
            countdown,
            time,
            next,
        } => match race(&mut scene, work, number, countdown, time, next) {
            Ok(job) => job,
            Err(()) => {
                scene.dialogs.say("RACE LOST!");
                // Only somebody still at the wheel can go again.
                if scene.driving.active.is_some() {
                    scene.dialogs.ask(Question::RetryRace, "Try again this Race?");
                    jobs.lost = Some(number);
                }
                None
            }
        },
        Job::Taxi {
            taxi,
            level,
            address,
            client,
            age,
        } => drive_taxi(&mut scene, work, taxi, level, address, client, age + 1),
        Job::Fire {
            truck,
            level,
            time,
            address,
            fire,
            age,
        } => fight_fire(&mut scene, work, truck, level, time, address, fire, age + 1),
        Job::Ambulance {
            van,
            level,
            time,
            address,
            patient,
            age,
        } => drive_ambulance(&mut scene, work, van, level, time, address, patient, age + 1),
    };
    if asks && jobs.job.is_some() {
        scene.dialogs.ask(Question::CancelJob, "Stop this job?");
    }
}

fn stop(scene: &mut Scene, job: Job) {
    match job {
        Job::Race { .. } => release(scene),
        Job::Taxi { client: waiting, .. } | Job::Ambulance { patient: waiting, .. } => {
            if let Some(waiting) = waiting {
                scene.dismiss(waiting);
            }
        }
        Job::Fire { fire, .. } => scene.dismiss(fire),
    }
}

fn release(scene: &mut Scene) {
    for (_, mut vehicle, _) in &mut scene.vehicles {
        vehicle.held = false;
    }
}

/// Markers and offers while nothing else is going on.
fn find_work(scene: &mut Scene, work: &Work, asks: bool) -> Option<Job> {
    let number = scene.progress.races;
    if let Some(race) = work.races.get(number) {
        let offer = scene.dialogs.answer(Question::StartRace) == Some(true);
        if offer && scene.driving.active.is_some() {
            return Some(start_race(scene, work, number));
        }
        if scene.beacons.entered(work.race_marker, Glow::Race) && scene.crime.alive() {
            if scene.driving.active.is_some() {
                scene.dialogs.ask(
                    Question::StartRace,
                    format!("- RACE {} -\nReward {}$\nStart this Race?", number + 1, race.reward),
                );
            } else {
                scene.dialogs.say("You will need a vehicle to start the Race.");
            }
        }
    }

    if scene.progress.thefts < work.thefts.len() {
        steal_to_order(scene, work);
    }

    let active = scene.driving.active?;
    let name = scene.driving.active_name?;
    let title = if name == TAXI.name {
        "Taxi Driver"
    } else if name == FIRE_TRUCK.name {
        "Firefighter"
    } else if name == AMBULANCE.name && work.hospital.is_some() {
        "Paramedic"
    } else {
        return None;
    };
    scene.notices.offer = format!("{{job}}  Start '{title}'");
    if asks {
        scene.dialogs.ask(Question::StartJob, format!("Start '{title}'?"));
    }
    if scene.dialogs.answer(Question::StartJob) != Some(true) {
        return None;
    }
    let address = another_address(work, 0);
    Some(if name == TAXI.name {
        Job::Taxi {
            taxi: active,
            level: 1,
            address,
            client: Some(new_client(scene, work, address)),
            age: 0,
        }
    } else if name == FIRE_TRUCK.name {
        Job::Fire {
            truck: active,
            level: 1,
            time: FIRE_TIME,
            address,
            fire: new_fire(scene, work, address),
            age: 0,
        }
    } else {
        Job::Ambulance {
            van: active,
            level: 1,
            time: AMBULANCE_TIME,
            address,
            patient: Some(new_client(scene, work, address)),
            age: 0,
        }
    })
}

fn start_race(scene: &mut Scene, work: &Work, number: usize) -> Job {
    let race = &work.races[number];
    scene.save();
    scene.place_vehicle(race.start, race.direction);
    Job::Race {
        number,
        countdown: 5.0,
        time: race.time,
        next: 0,
    }
}

/// `Err` when the race is lost.
fn race(
    scene: &mut Scene,
    work: &Work,
    number: usize,
    mut countdown: f32,
    mut time: f32,
    mut next: usize,
) -> Result<Option<Job>, ()> {
    let race = &work.races[number];
    let Some(active) = scene.driving.active else {
        release(scene);
        return Err(());
    };
    if countdown > 0.0 {
        countdown -= COUNTDOWN_STEP;
    }
    if let Ok((_, mut vehicle, _)) = scene.vehicles.get_mut(active) {
        vehicle.held = countdown > 1.0;
    }
    if countdown > 0.0 {
        scene.notices.countdown = Some(countdown.ceil() as usize);
    }
    time -= TIME_STEP;
    scene.notices.status = format!("RACE {}   TIME: {:.0}", number + 1, time.max(0.0));
    if time <= 0.0 {
        release(scene);
        return Err(());
    }
    let point = Vec2::from_array(race.points[next]);
    for later in race.points.iter().skip(next).take(2) {
        scene.beacons.show(Vec2::from_array(*later), Glow::Aqua);
    }
    scene.beacons.target = Some(point);
    if point.distance(scene.here()) < GATE {
        scene.audio.play(Sfx::Money);
        next += 1;
        if next == race.points.len() {
            scene.progress.races += 1;
            scene.pass(race.reward);
            return Ok(None);
        }
    }
    Ok(Some(Job::Race {
        number,
        countdown,
        time,
        next,
    }))
}

fn new_client(scene: &mut Scene, work: &Work, address: usize) -> Entity {
    let look = rand::thread_rng().gen_range(0..5);
    scene.cast(Role::Guest(look), work.addresses[address], 270.0)
}

fn new_fire(scene: &mut Scene, work: &Work, address: usize) -> Entity {
    scene
        .commands
        .spawn(Blaze {
            at: work.addresses[address],
            strength: FIRE_STRENGTH,
            lasting: true,
        })
        .id()
}

fn level_line(title: &str, level: u32) -> String {
    format!("{title}   LEVEL: {level}   REWARD: {}", level * LEVEL_PAY)
}

/// The tenth level is the last one.
fn finish(scene: &mut Scene, achievement: Achievement) -> Option<Job> {
    scene.pass(BONUS);
    scene.achieved.write(achievement);
    None
}

#[allow(clippy::too_many_arguments)]
fn drive_taxi(
    scene: &mut Scene,
    work: &Work,
    taxi: Entity,
    level: u32,
    address: usize,
    client: Option<Entity>,
    age: u32,
) -> Option<Job> {
    let at = work.addresses[address];
    let mut now = (level, address, client, age);
    if !scene.drives(taxi) {
        if let Some(client) = client {
            scene.dismiss(client);
        }
        scene.dialogs.say("TAXI DRIVER\nMISSION FAILED!");
        return None;
    }
    scene.notices.status = level_line("TAXI DRIVER", level);
    if let Some(waiting) = client {
        scene.notices.hint = "Go to the next client".into();
        scene.beacons.target = Some(at);
        let (here, stopped) = (scene.here(), scene.stopped());
        match scene.actors.get_mut(waiting) {
            Ok(person) if !person.unharmed() => {
                scene.dialogs.say("TAXI DRIVER\nMISSION FAILED!");
                scene.commands.entity(waiting).despawn();
                return None;
            }
            Ok(mut person) => {
                let near = person.position.distance(here) < 130.0;
                person.goal = (near && stopped).then_some(here);
                let position = person.position;
                let aboard = stopped
                    && scene.vehicle(taxi).is_some_and(|taxi| taxi.covers(position, 12.0));
                if aboard {
                    scene.dismiss(waiting);
                    scene.audio.play(Sfx::Door);
                    now = (level, another_address(work, address), None, 0);
                } else {
                    scene.beacons.show(position, Glow::Yellow);
                }
            }
            // Not there yet in the first step.
            Err(_) if age < 3 => {}
            Err(_) => return None,
        }
    } else {
        scene.notices.hint = "Take the client to the\ndesired destination".into();
        if scene.beacons.reached(at, Glow::Yellow) && scene.stopped() {
            scene.crime.money += level * LEVEL_PAY;
            scene.audio.play(Sfx::Money);
            if level == LEVELS {
                return finish(scene, Achievement::TaxiDriver);
            }
            let next = another_address(work, address);
            now = (level + 1, next, Some(new_client(scene, work, next)), 0);
        }
    }
    let (level, address, client, age) = now;
    Some(Job::Taxi {
        taxi,
        level,
        address,
        client,
        age,
    })
}

#[allow(clippy::too_many_arguments)]
fn fight_fire(
    scene: &mut Scene,
    work: &Work,
    truck: Entity,
    mut level: u32,
    mut time: f32,
    mut address: usize,
    mut fire: Entity,
    mut age: u32,
) -> Option<Job> {
    if !scene.drives(truck) {
        scene.dismiss(fire);
        let gone = scene.vehicle(truck).is_none();
        scene.dialogs.say(if gone {
            "FIRETRUCK DESTROYED\nMISSION FAILED!"
        } else {
            "FIREFIGHTER\nMISSION FAILED!"
        });
        return None;
    }
    time -= FIRE_CLOCK;
    if time < 1.0 {
        scene.dismiss(fire);
        scene.dialogs.say("TIME'S UP!\nMISSION FAILED!");
        return None;
    }
    let at = work.addresses[address];
    let near = scene.here().distance(at) < 420.0;
    scene.notices.hint = if near {
        "Hold {fire} and\naim the water at the fire".into()
    } else {
        "Go to the next location".into()
    };
    scene.notices.status = format!("{}   TIME: {time:.0}", level_line("FIREFIGHTER", level));
    scene.beacons.target = Some(at);
    // The fire is gone as soon as it has been put out.
    if age > 3 && scene.commands.get_entity(fire).is_err() {
        scene.crime.money += level * LEVEL_PAY;
        scene.audio.play(Sfx::Money);
        if level == LEVELS {
            return finish(scene, Achievement::Firefighter);
        }
        level += 1;
        time += FIRE_EXTRA;
        address = another_address(work, address);
        fire = new_fire(scene, work, address);
        age = 0;
    }
    Some(Job::Fire {
        truck,
        level,
        time,
        address,
        fire,
        age,
    })
}

/// A patient waits at an address; the ambulance brings them to the hospital
/// before the time is up.
#[allow(clippy::too_many_arguments)]
fn drive_ambulance(
    scene: &mut Scene,
    work: &Work,
    van: Entity,
    level: u32,
    time: f32,
    address: usize,
    patient: Option<Entity>,
    age: u32,
) -> Option<Job> {
    let failed = |scene: &mut Scene, why: &str| {
        if let Some(patient) = patient {
            scene.dismiss(patient);
        }
        scene.dialogs.say(why);
        None
    };
    let hospital = work.hospital?;
    if !scene.drives(van) {
        return failed(scene, "PARAMEDIC\nMISSION FAILED!");
    }
    let time = time - FIRE_CLOCK;
    if time < 1.0 {
        return failed(scene, "TIME'S UP!\nMISSION FAILED!");
    }
    scene.notices.status = format!("{}   TIME: {time:.0}", level_line("PARAMEDIC", level));
    let mut now = (level, time, address, patient, age);
    if let Some(waiting) = patient {
        let at = work.addresses[address];
        scene.notices.hint = "Go to the patient".into();
        scene.beacons.target = Some(at);
        let (here, stopped) = (scene.here(), scene.stopped());
        match scene.actors.get_mut(waiting) {
            Ok(person) if !person.unharmed() => {
                scene.commands.entity(waiting).despawn();
                scene.dialogs.say("PARAMEDIC\nMISSION FAILED!");
                return None;
            }
            Ok(mut person) => {
                let near = person.position.distance(here) < 130.0;
                person.goal = (near && stopped).then_some(here);
                let position = person.position;
                let aboard = stopped
                    && scene.vehicle(van).is_some_and(|van| van.covers(position, 12.0));
                if aboard {
                    scene.dismiss(waiting);
                    scene.audio.play(Sfx::Door);
                    now.3 = None;
                } else {
                    scene.beacons.show(position, Glow::Yellow);
                }
            }
            Err(_) if age < 3 => {}
            Err(_) => return None,
        }
    } else {
        scene.notices.hint = "Take the patient to the hospital".into();
        scene.beacons.target = Some(hospital);
        if scene.beacons.reached(hospital, Glow::Yellow) && scene.stopped() {
            scene.crime.money += level * LEVEL_PAY;
            scene.audio.play(Sfx::Money);
            if level == LEVELS {
                scene.pass(BONUS);
                return None;
            }
            let next = another_address(work, address);
            now = (level + 1, time + AMBULANCE_EXTRA, next, Some(new_client(scene, work, next)), 0);
        }
    }
    let (level, time, address, patient, age) = now;
    Some(Job::Ambulance {
        van,
        level,
        time,
        address,
        patient,
        age,
    })
}

/// The garage buys one vehicle after the other.
fn steal_to_order(scene: &mut Scene, work: &Work) {
    let wanted = scene.progress.thefts;
    let (label, name, reward) = work.thefts[wanted];
    let garage = work.garage;
    if scene.on_foot() {
        if scene.beacons.entered(work.garage_marker, Glow::Red) {
            scene.dialogs.say(format!(
                "CAR THEFT {}\nFind a '{label}'\nReward: ${reward}",
                wanted + 1
            ));
        }
        return;
    }
    scene.beacons.show(work.garage_marker, Glow::Red);
    let Some(active) = scene.driving.active else { return };
    let close = scene.here().distance(garage) < 260.0;
    if close {
        scene.notices.offer = format!("GARAGE WANTS: {}", label.to_uppercase());
    }
    let fits = scene.vehicle(active).is_some_and(|vehicle| vehicle.spec.name == name);
    if !fits || scene.here().distance(garage) > 40.0 || scene.driving.speed >= 2.0 {
        return;
    }
    scene.place_player(garage + Vec2::new(96.0, 0.0), 0.0);
    scene.dismiss(active);
    scene.dialogs.say("Vehicle found!");
    scene.progress.thefts += 1;
    scene.pass(reward);
    if scene.progress.thefts == work.thefts.len() {
        scene.achieved.write(Achievement::CarTheft);
    }
}

/// Water from the cannon on top of the fire engine.
#[derive(Component)]
pub(crate) struct Water {
    at: Vec3,
    velocity: Vec2,
}

#[allow(clippy::too_many_arguments)]
pub fn spray_water(
    mut commands: Commands,
    mut library: Library,
    doing: Res<Doing>,
    audio: Res<GameAudio>,
    collision: Res<CollisionWorld>,
    camera: Res<CameraRig>,
    driving: Res<DrivingState>,
    player: Res<PlayerState>,
    mut effects: MessageWriter<Effect>,
    mut pause: Local<u32>,
    vehicles: Query<(Entity, &Vehicle)>,
    mut water: Query<(Entity, &mut Water, &mut Stepped)>,
    mut fires: Query<&mut Blaze>,
) {
    *pause = pause.saturating_sub(1);
    let at_cannon = driving.active_name == Some(FIRE_TRUCK.name);
    if at_cannon && doing.pressed(Action::Fire) {
        if *pause == 0 {
            audio.play(Sfx::WaterShot);
            *pause = 12;
        }
        let way = direction_vector(camera.yaw);
        let at = player.position().extend(57.0);
        let start = water_at(at, way);
        commands.spawn((
            Water {
                at,
                velocity: way * 24.0 + player.vel,
            },
            Mesh3d(library.block([44.0, 5.0, 5.0])),
            MeshMaterial3d(library.tinted("s_sprite2513_0", [205, 228, 255], 215)),
            Stepped::new(start),
            start,
        ));
    }
    for (entity, mut drop, mut stepped) in &mut water {
        let step = drop.velocity;
        drop.at += step.extend(-2.0);
        let flat = drop.at.truncate();
        let mut spent = drop.at.z < 1.0
            || collision.blocked(flat.x, flat.y) && drop.at.z < collision.height_at(flat)
            || vehicles.iter().any(|(entity, vehicle)| {
                driving.active != Some(entity)
                    && drop.at.z < vehicle.roof
                    && vehicle.covers(flat, 0.0)
            });
        for mut fire in &mut fires {
            // Between two steps the water crosses a good part of the fire.
            let passed = (flat - step / 2.0).distance(fire.at).min(flat.distance(fire.at));
            if passed < WATER_REACH {
                fire.strength -= WATER_STRENGTH;
                spent = true;
            }
        }
        if spent {
            effects.write(Effect::Smoke {
                at: flat,
                z: drop.at.z.max(2.0),
                size: 5.0,
            });
            commands.entity(entity).despawn();
            continue;
        }
        stepped.set(water_at(drop.at, step.normalize_or(Vec2::X)));
    }
}

fn water_at(at: Vec3, way: Vec2) -> Transform {
    Transform::from_translation(gm_to_bevy(at.to_array()))
        .with_rotation(Quat::from_rotation_y((-way.y).atan2(way.x)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::blocked_at;
    use crate::vehicles::{self, ALL_VEHICLES};
    use crate::world::town_collision;

    const TOWNS: [(City, &Work); 2] = [(City::Seaside, &SEASIDE), (City::Torina, &TORINA)];

    #[test]
    fn the_garage_only_asks_for_vehicles_that_exist() {
        for (city, work) in TOWNS {
            for (_, name, _) in work.thefts {
                assert!(ALL_VEHICLES.iter().any(|spec| spec.name == *name), "{city:?}: {name}");
            }
            assert_eq!(work_in(city).race_marker, work.race_marker);
        }
        assert_eq!(THEFTS[14].1, vehicles::TANK.name);
    }

    /// The vehicles the garage of Torina City wants can be found there: parked,
    /// or in the traffic that drives by.
    #[test]
    fn torina_has_what_its_garage_wants() {
        let parked = crate::torina::parked_names();
        let passing = vehicles::TORINA_TRAFFIC.map(|spec| spec.name);
        for (_, name, _) in TORINA_THEFTS {
            assert!(parked.contains(&name) || passing.contains(&name), "{name}");
        }
        for job in [TAXI.name, FIRE_TRUCK.name, AMBULANCE.name] {
            assert!(parked.contains(&job), "{job} to start a job with");
        }
    }

    #[test]
    fn every_place_of_work_is_outside() {
        for (city, work) in TOWNS {
            let world = match city {
                City::Seaside => town_collision(),
                City::Torina => crate::torina::collision(),
            };
            let mut spots: Vec<Vec2> = work.addresses.to_vec();
            spots.extend([work.race_marker, work.garage, work.garage_marker]);
            spots.push(work.garage + Vec2::new(96.0, 0.0));
            spots.extend(work.hospital);
            for race in work.races {
                spots.push(race.start);
                spots.extend(race.points.iter().map(|point| Vec2::from_array(*point)));
            }
            let stuck: Vec<Vec2> = spots
                .into_iter()
                .filter(|spot| blocked_at(&world, spot.x, spot.y, 5.0))
                .collect();
            assert!(stuck.is_empty(), "{city:?}: {stuck:?}");
        }
    }

    /// Each leg of a race in Torina City is a street with room for a car.
    #[test]
    fn torina_races_run_on_open_streets() {
        let world = crate::torina::collision();
        for (number, race) in TORINA.races.iter().enumerate() {
            let mut last = race.start;
            for point in race.points.iter().map(|point| Vec2::from_array(*point)) {
                let steps = (last.distance(point) / 8.0).ceil() as usize;
                for step in 0..=steps {
                    let at = last.lerp(point, step as f32 / steps as f32);
                    assert!(!blocked_at(&world, at.x, at.y, 20.0), "race {}: {at}", number + 1);
                }
                last = point;
            }
        }
    }

    #[test]
    fn races_can_be_won() {
        for (city, work) in TOWNS {
            for (number, race) in work.races.iter().enumerate() {
                let mut length = 0.0;
                let mut last = race.start;
                for point in race.points {
                    // Streets meet at right angles; nobody drives as the crow flies.
                    let way = (Vec2::from_array(*point) - last).abs();
                    length += way.x.max(way.y) + way.x.min(way.y) * 0.5;
                    last = Vec2::from_array(*point);
                }
                let steps = race.time / TIME_STEP - 4.0 / COUNTDOWN_STEP;
                let speed = length / steps;
                assert!(speed < 12.0, "{city:?} race {}: {speed:.1} a step", number + 1);
            }
            assert_eq!(work.races.len(), 5);
        }
    }

    /// From the taxi a car gets to every place of work in Torina City, and
    /// close enough to every address to pick somebody up.
    #[test]
    fn cars_get_to_all_work_in_torina() {
        let world = crate::torina::collision();
        let start = crate::torina::job_cars()[0].1;
        let mut goals: Vec<(Vec2, f32)> = vec![
            (TORINA.race_marker, 30.0),
            (TORINA.garage, 30.0),
            (TORINA.hospital.unwrap(), 30.0),
        ];
        goals.extend(crate::torina::job_cars().iter().map(|car| (car.1, 30.0)));
        goals.extend(TORINA.addresses.iter().map(|at| (*at, 110.0)));
        for race in TORINA.races {
            goals.push((race.start, 30.0));
            goals.extend(race.points.iter().map(|point| (Vec2::from_array(*point), GATE)));
        }
        // Flood fill in steps of 16 pixels, with room for a car.
        let (step, room) = (16.0, 18.0);
        let mut seen = std::collections::HashSet::from([IVec2::ZERO]);
        let mut open = vec![IVec2::ZERO];
        while let Some(cell) = open.pop() {
            let here = start + cell.as_vec2() * step;
            goals.retain(|(goal, near)| goal.distance(here) > *near);
            for way in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                let next = cell + way;
                let at = start + next.as_vec2() * step;
                if !blocked_at(&world, at.x, at.y, room) && seen.insert(next) {
                    open.push(next);
                }
            }
        }
        assert!(goals.is_empty(), "out of reach: {goals:?}");
    }

    #[test]
    fn only_torina_has_an_ambulance_job() {
        assert!(SEASIDE.hospital.is_none());
        let world = crate::torina::collision();
        let hospital = TORINA.hospital.unwrap();
        // In front of the hospital's door.
        let door = crate::cities::City::Torina.hospital_door().0;
        assert!(hospital.distance(door) < 250.0, "{hospital} {door}");
        assert!(!blocked_at(&world, hospital.x, hospital.y, 30.0));
    }
}
