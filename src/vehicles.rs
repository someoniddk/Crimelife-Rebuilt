//! Cars, bikes and everything else that can be driven.
//!
//! `physics.rs` moves them the way the original does; this module knows the
//! individual vehicles, what they bump into and what is left of them.

use bevy::prelude::*;
use rand::Rng;

use crate::audio::{GameAudio, Sfx};
use crate::controls::{Action, Doing};
use crate::crime::Crime;
use crate::effects::Effect;
use crate::cities::City;
use crate::flight::{self, Flight, FlightKeys};
use crate::heroes::{Hero, Look, LEGS, SHOES};
use crate::island;
use crate::library::Library;
use crate::modelfmt::{gm_to_bevy, ModelCache};
use crate::npcs::{Crew, NewPed, PedKind};
use crate::pad::Pad;
use crate::paint::Paint;
use crate::physics::{self, direction_vector, CarMotion, Controls, Handling};
use crate::player::{
    blocked_at, solid_at, CameraRig, Player, PlayerState, Swim, HATS, SPAWN_X, SPAWN_Y,
};
use crate::progress::Progress;
use crate::roads::Lane;
use crate::steps::{Presses, Stepped};
use crate::street::{Post, Struck, FAST};
use crate::tanks::{crushes, Gun};
use crate::traffic::chasing;
use crate::water::Splash;
use crate::world::{room_objects, CollisionWorld};

/// How far from the side of a vehicle the player can still get in.
pub(crate) const REACH: f32 = 34.0;
/// The model of the headlights is a thin sheet this far ahead.
const BEAM_REACH: f32 = 12.4;
/// Slower bumps leave no dent.
const DENT_SPEED: f32 = 3.0;
/// A bike that hits something faster than this throws its rider off.
const SPILL_SPEED: f32 = 7.0;
/// What the thrown rider gets over: fences and low walls, not houses.
const OVER: f32 = 40.0;
/// Furthest a rider flies.
const FLIGHT: f32 = 96.0;
pub const FULL_HEALTH: f32 = 100.0;

// Wheel anchor points are the original GameMaker room-space offsets
// (`w1_x = x+17`, etc.).  They are expressed in a frame rotated by
// `lDirection + 90` by the original draw code, so `wheel_position` maps them
// into the car's local Bevy frame as (-dy, z, -dx).
const STANDARD_WHEELS: &[[f32; 3]] = &[
    [17.0, -28.0, 7.0],
    [-13.0, -28.0, 7.0],
    [17.0, 25.0, 7.0],
    [-13.0, 25.0, 7.0],
];
const LOWRIDER_WHEELS: &[[f32; 3]] = &[
    [20.0, -28.0, 7.0],
    [-15.5, -28.0, 7.0],
    [18.0, 25.0, 7.0],
    [-14.0, 25.0, 7.0],
];
const H2_WHEELS: &[[f32; 3]] = &[
    [19.0, -30.0, 9.0],
    [-13.0, -30.0, 9.0],
    [19.0, 28.0, 9.0],
    [-13.0, 28.0, 9.0],
];
const GOLF_WHEELS: &[[f32; 3]] = &[
    [16.5, -23.0, 7.0],
    [-12.0, -23.0, 7.0],
    [16.5, 24.0, 7.0],
    [-12.0, 24.0, 7.0],
];
const PROBE_WHEELS: &[[f32; 3]] = &[
    [15.0, -26.0, 7.0],
    [-11.0, -26.0, 7.0],
    [15.0, 23.0, 7.0],
    [-11.0, 23.0, 7.0],
];
const SMART_WHEELS: &[[f32; 3]] = &[
    [14.5, -20.0, 7.0],
    [-10.0, -20.0, 7.0],
    [14.5, 21.0, 7.0],
    [-10.0, 21.0, 7.0],
];
const VAN_WHEELS: &[[f32; 3]] = &[
    [19.0, -36.0, 7.0],
    [-14.0, -36.0, 7.0],
    [19.0, 27.0, 7.0],
    [-14.0, 27.0, 7.0],
];
const R8_WHEELS: &[[f32; 3]] = &[
    [19.0, -21.0, 7.0],
    [-15.0, -21.0, 7.0],
    [19.0, 25.0, 7.0],
    [-15.0, 25.0, 7.0],
];
const GALLARDO_WHEELS: &[[f32; 3]] = &[
    [17.0, -22.0, 7.0],
    [-13.0, -22.0, 7.0],
    [19.0, 26.0, 7.0],
    [-15.0, 26.0, 7.0],
];
const MERCURY_WHEELS: &[[f32; 3]] = &[
    [17.0, -28.0, 7.0],
    [-13.0, -28.0, 7.0],
    [17.0, 27.0, 7.0],
    [-13.0, 27.0, 7.0],
];
const RAM_WHEELS: &[[f32; 3]] = &[
    [14.5, -28.0, 7.0],
    [-10.0, -28.0, 7.0],
    [14.5, 28.0, 7.0],
    [-10.0, 28.0, 7.0],
];
const TAXI_WHEELS: &[[f32; 3]] = &[
    [15.0, -26.0, 7.0],
    [-11.0, -26.0, 7.0],
    [15.0, 24.0, 7.0],
    [-11.0, 24.0, 7.0],
];
const COP_WHEELS: &[[f32; 3]] = &[
    [15.0, -27.0, 7.0],
    [-11.0, -27.0, 7.0],
    [15.0, 24.0, 7.0],
    [-11.0, 24.0, 7.0],
];
const AMBULANCE_WHEELS: &[[f32; 3]] = &[
    [17.0, -26.0, 7.0],
    [-12.0, -26.0, 7.0],
    [17.0, 28.0, 7.0],
    [-12.0, 28.0, 7.0],
];
const STREETBIKE_WHEELS: &[[f32; 3]] = &[
    [0.0, -15.0, 6.5],
    [0.0, 11.0, 7.0],
];
const CROSSBIKE_WHEELS: &[[f32; 3]] = &[
    [0.0, -16.0, 6.5],
    [0.0, 14.0, 7.0],
];
const VESPA_WHEELS: &[[f32; 3]] = &[
    [1.2, -13.0, 4.0],
    [1.7, 11.0, 5.0],
];

#[derive(Clone, Copy)]
struct Wheels {
    model: &'static str,
    texture: &'static str,
    scale: f32,
    offsets: &'static [[f32; 3]],
    /// Degrees a front wheel turns for each degree of `dir_speed`.
    steer: f32,
}

/// How the player looks on a two-wheeler.
#[derive(Clone, Copy)]
struct Ride {
    legs: &'static str,
    legs_offset: [f32; 3],
    body: &'static str,
    body_offset: [f32; 3],
    /// Where the head is, compared to a standing player: forwards and up in
    /// model units, and how many degrees the nose points up. Measured from the
    /// corners both models have in common.
    head: ([f32; 2], f32),
    /// Bikes lean into the corner by this multiple of the body roll.
    lean: f32,
    /// How far the whole rider sits from where the poses were made: forwards,
    /// to the left and up.
    seat: [f32; 3],
    /// Which of the poses of `make_franky.py` and `make_playable.py` fits.
    pose: &'static str,
}

#[derive(Clone, Copy)]
pub struct VehicleSpec {
    pub name: &'static str,
    model: &'static str,
    second_model: Option<&'static str>,
    texture: &'static str,
    /// Number of paint jobs the original has for it.
    paints: usize,
    scale: f32,
    /// Some models point sideways.
    model_rotation: f32,
    body_height: f32,
    wheels: Option<Wheels>,
    handling: &'static Handling,
    ride: Option<Ride>,
    /// Who sits in it when it belongs to the law.
    pub crew: Option<Crew>,
    /// Something mounted on it: model, texture.
    cargo: Option<(&'static str, &'static str)>,
    /// Goes on water, and only there.
    floats: bool,
    /// Goes up in the air.
    flies: bool,
    /// Half the length and width to bump with, where the model is no guide.
    size: Option<[f32; 2]>,
}

impl std::fmt::Debug for VehicleSpec {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.label())
    }
}

impl PartialEq for VehicleSpec {
    fn eq(&self, other: &Self) -> bool {
        self.is(other)
    }
}

impl VehicleSpec {
    pub fn top_speed(&self) -> f32 {
        self.handling.top_speed
    }

    pub fn handling(&self) -> &'static Handling {
        self.handling
    }

    /// The same vehicle, driving otherwise, as a mod tunes it.
    pub fn with_handling(&self, handling: &'static Handling) -> Self {
        Self { handling, ..*self }
    }

    pub fn paints(&self) -> usize {
        self.paints
    }

    /// Texture of one of its paint jobs.
    pub fn paint(&self, number: usize) -> String {
        format!("s_tex_{}_{number}", self.texture)
    }

    /// The same vehicle. Constants have no address of their own to compare.
    pub fn is(&self, other: &VehicleSpec) -> bool {
        self.name == other.name && self.model == other.model && self.texture == other.texture
    }

    /// Keeps one wheel in the air with a little practice.
    pub fn can_wheelie(&self) -> bool {
        self.ride.is_some() && !self.floats
    }

    pub fn floats(&self) -> bool {
        self.floats
    }

    /// Where the eyes of whoever rides it are, from the ground below its
    /// middle: ahead, up and to the right. `None` inside of a car.
    #[cfg(feature = "vr")]
    pub fn eyes(&self) -> Option<Vec3> {
        let ride = self.ride.as_ref()?;
        let [ahead, up] = ride.head.0;
        // Those of a standing figure are 14 above the middle of its body.
        let up = self.body_height + ride.seat[2] + up * self.scale + 14.0;
        Some(Vec3::new(ride.seat[0] + ahead * self.scale + 3.0, up, ride.seat[1]))
    }

    pub fn flies(&self) -> bool {
        self.flies
    }

    /// The speed above which hitting something throws the rider of this bike
    /// off; `None` for vehicles with doors. The Vespa's rider comes off a fat
    /// woman sooner.
    pub fn spills_above(&self, fat_woman: bool) -> Option<f32> {
        let vespa = self.model == VESPA.model;
        let ride = self.ride.as_ref().filter(|_| !self.floats);
        ride.map(|_| if fat_woman && vespa { 6.0 } else { SPILL_SPEED })
    }

    pub fn is_tall(&self) -> bool {
        // Crimelife 2 also lifts the camera above its box truck, the ambulance
        // built on it and the school bus (`camzval = 40`).
        matches!(self.name, "Fire truck" | "Tank" | "Bus" | "School bus")
            || self.model == BOX_TRUCK.model
    }

    pub fn has_cannon(&self) -> bool {
        self.name == TANK.name
    }
}

const fn wheels(
    texture: &'static str,
    scale: f32,
    offsets: &'static [[f32; 3]],
) -> Option<Wheels> {
    Some(Wheels {
        model: "wheel",
        texture,
        scale,
        offsets,
        steer: 4.0,
    })
}

const fn car(
    name: &'static str,
    model: &'static str,
    texture: &'static str,
    paints: usize,
    scale: f32,
    body_height: f32,
    wheels: Option<Wheels>,
) -> VehicleSpec {
    VehicleSpec {
        name,
        model,
        second_model: None,
        texture,
        paints,
        scale,
        model_rotation: 0.0,
        body_height,
        wheels,
        handling: &physics::CAR,
        ride: None,
        crew: None,
        cargo: None,
        floats: false,
        flies: false,
        size: None,
    }
}

/// `tx_wheel`, numbered by the `rims` of each car.
const RIMS: [&str; 5] = [
    "s_tx_wheel_0",
    "s_tx_wheel_1",
    "s_tx_wheel_2",
    "s_tx_wheel_3",
    "s_tx_wheel_4",
];

pub const MUSTANG: VehicleSpec = car(
    "Mustang", "mustng", "mustang", 3, 3.6, 9.0, wheels(RIMS[0], 1.4, STANDARD_WHEELS),
);
pub const LOWRIDER: VehicleSpec = VehicleSpec {
    handling: &physics::LOWRIDER,
    ..car("Lowrider", "low", "lowrider", 3, 11.0, 8.0, wheels(RIMS[1], 1.4, LOWRIDER_WHEELS))
};
pub const GOLF: VehicleSpec = car(
    "Golf", "golf", "golf", 3, 11.0, 8.5, wheels(RIMS[0], 1.4, GOLF_WHEELS),
);
pub const PROBE: VehicleSpec = car(
    "Probe", "probe", "probe", 4, 3.6, 11.0, wheels(RIMS[0], 1.4, PROBE_WHEELS),
);
pub const MERCURY: VehicleSpec = car(
    "Mercury", "mercury", "mercury", 2, 3.6, 9.0, wheels(RIMS[1], 1.4, MERCURY_WHEELS),
);
pub const TAXI: VehicleSpec = car(
    "Taxi", "taxi", "taxi", 1, 3.6, 10.0, wheels(RIMS[1], 1.4, TAXI_WHEELS),
);
pub const RAM: VehicleSpec = car(
    "Ram", "ram", "ram", 2, 3.7, 12.0, wheels(RIMS[1], 1.4, RAM_WHEELS),
);
/// Where it stands, and which way it faces: `object7302ram_mis1` is made with
/// `direction` 0, as is the car in the space next to it (`object7458`).
pub const FATHERS_PLACE: (Vec2, f32) = (Vec2::new(4816.0, 4736.0), 0.0);
pub const FATHER_RAM: VehicleSpec = VehicleSpec {
    name: "Father's old Ram",
    ..RAM
};
pub const SMART: VehicleSpec = VehicleSpec {
    model_rotation: -90.0,
    handling: &physics::SMART,
    ..car("Smart", "smart", "smart", 3, 3.6, 8.5, wheels(RIMS[0], 1.4, SMART_WHEELS))
};
pub const H2: VehicleSpec = VehicleSpec {
    model_rotation: -90.0,
    ..car("H2", "h2", "h2", 3, 3.6, 10.0, wheels(RIMS[4], 1.8, H2_WHEELS))
};
pub const VAN: VehicleSpec = VehicleSpec {
    handling: &physics::VAN,
    ..car("Van", "van", "van", 3, 3.6, 11.0, wheels(RIMS[2], 1.5, VAN_WHEELS))
};
pub const FIRE_TRUCK: VehicleSpec = VehicleSpec {
    handling: &physics::FIRE_TRUCK,
    ..car("Fire truck", "frtruck", "frtruck", 1, 11.0, 10.0, wheels(RIMS[2], 1.8, AMBULANCE_WHEELS))
};
pub const AMBULANCE: VehicleSpec = VehicleSpec {
    handling: &physics::VAN,
    ..car("Ambulance", "ambul", "ambul", 1, 3.6, 9.0, wheels(RIMS[2], 1.4, AMBULANCE_WHEELS))
};
pub const POLICE_CAR: VehicleSpec = VehicleSpec {
    crew: Some(Crew::Cop),
    ..car("Police car", "copcar", "copcar", 1, 3.7, 10.0, wheels(RIMS[1], 1.4, COP_WHEELS))
};
pub const FBI_TRUCK: VehicleSpec = VehicleSpec {
    handling: &physics::VAN,
    crew: Some(Crew::Fbi),
    ..car("FBI truck", "ambul", "fbitruck", 1, 3.6, 11.0, wheels(RIMS[2], 1.5, AMBULANCE_WHEELS))
};
/// The bus of Crimelife 2, whose wheels are a part of the model.
pub const BUS: VehicleSpec = VehicleSpec {
    handling: &physics::FIRE_TRUCK,
    ..car("Bus", "bus", "bus", 1, 1.0, 23.0, None)
};
const CROSS_RIDE: Ride = Ride {
    legs: "legsoncrossbike",
    legs_offset: [0.0; 3],
    body: "bdyoncrossbike",
    body_offset: [0.0; 3],
    head: ([-0.475, 1.581], 0.2),
    lean: 4.0,
    seat: [0.0; 3],
    pose: "crossbike",
};
pub const CROSSBIKE: VehicleSpec = VehicleSpec {
    wheels: Some(Wheels {
        model: "bkwheel",
        texture: "s_tx_crosswheel_0",
        scale: 6.0,
        offsets: CROSSBIKE_WHEELS,
        steer: 2.0,
    }),
    handling: &physics::CROSS_BIKE,
    ride: Some(CROSS_RIDE),
    ..car("Cross bike", "crossbike", "crossbike", 3, 6.5, 12.0, None)
};
pub const STREET_BIKE: VehicleSpec = VehicleSpec {
    wheels: Some(Wheels {
        model: "bkwheel",
        texture: "s_tx_bikewheel_0",
        scale: 6.0,
        offsets: STREETBIKE_WHEELS,
        steer: 2.0,
    }),
    handling: &physics::STREET_BIKE,
    ride: Some(Ride {
        legs: "lgsonsbbike",
        legs_offset: [0.0; 3],
        body: "bdyonsbbike",
        body_offset: [0.0; 3],
        head: ([-0.173, 0.826], -24.7),
        lean: 4.0,
        seat: [0.0; 3],
        pose: "sbbike",
    }),
    ..car("Street bike", "sbbike", "sbbike", 3, 6.5, 11.0, None)
};
pub const VESPA: VehicleSpec = VehicleSpec {
    wheels: Some(Wheels {
        model: "wheel",
        texture: RIMS[0],
        scale: 0.9,
        offsets: VESPA_WHEELS,
        steer: 3.0,
    }),
    handling: &physics::VESPA,
    ride: Some(Ride {
        legs: "lgsonvespa",
        legs_offset: [0.0, 0.0, 0.07],
        body: "bdyonvespa",
        body_offset: [-0.1, 0.0, 0.03],
        head: ([-0.872, 1.001], -9.8),
        lean: 2.0,
        seat: [0.0; 3],
        pose: "vespa",
    }),
    ..car("Vespa", "vespa", "vespa", 5, 6.5, 12.0, None)
};
pub const DELIVERY_VESPA: VehicleSpec = VehicleSpec {
    name: "Delivery Vespa",
    cargo: Some(("delivbox", "b_background1982")),
    ..VESPA
};
pub const R8: VehicleSpec = car(
    "R8", "scar", "r8", 3, 11.0, 8.0, wheels(RIMS[3], 1.4, R8_WHEELS),
);
pub const GALLARDO: VehicleSpec = car(
    "Gallardo", "lamb", "lamb", 2, 11.0, 8.0, wheels(RIMS[3], 1.4, GALLARDO_WHEELS),
);
pub const JETSKI: VehicleSpec = VehicleSpec {
    handling: &physics::JETSKI,
    // `object5581jetski` draws the rider in the jet ski's own frame.
    ride: Some(Ride {
        legs: "legsonjetski",
        legs_offset: [0.0; 3],
        body: "bodyonjetski",
        body_offset: [0.0; 3],
        head: ([-2.068, 2.72], -15.0),
        lean: 1.0,
        seat: [0.0; 3],
        pose: "jetski",
    }),
    floats: true,
    // Drawn at the height of the ground; the hull reaches below the sea.
    ..car("Jet ski", "jetski", "jetski", 5, 6.5, 0.0, None)
};
/// `object7457heli1`, never placed in a room of the original. Its long tail
/// does not count when it bumps into things.
pub const HELICOPTER: VehicleSpec = VehicleSpec {
    flies: true,
    size: Some([46.0, 16.0]),
    ..car("Helicopter", "helif", "heli1", 2, 9.2, 20.0, None)
};
/// Where the helicopter of each town stands: Seaside's on the vacation island,
/// so that one has to cross the sea for it, Torina's on open ground near home.
pub const HELIPADS: [(City, Vec2, f32); 2] = [
    (City::Seaside, island::HELIPAD.0, island::HELIPAD.1),
    (City::Torina, Vec2::new(-32700.0, 3100.0), 90.0),
];
pub const TANK: VehicleSpec = VehicleSpec {
    second_model: Some("tank2"),
    handling: &physics::TANK,
    crew: Some(Crew::Army),
    ..car("Tank", "tank1", "tank", 1, 4.0, 25.0, None)
};

// The vehicles of Crimelife 2, made by `tools/crimelife2/make_vehicles.py`.
// Their wheels stand where the Draw events of its objects put them
// (`object955buick` and the rest), and are as large as those events make them.
const BUICK_WHEELS: &[[f32; 3]] = &[
    [19.0, -35.0, 7.0],
    [-14.0, -35.0, 7.0],
    [19.0, 26.0, 7.0],
    [-14.0, 26.0, 7.0],
];
const BOX_TRUCK_WHEELS: &[[f32; 3]] = &[
    [21.0, -42.0, 8.0],
    [-16.0, -42.0, 8.0],
    [21.0, 48.0, 8.0],
    [-16.0, 48.0, 8.0],
];
const BMW_WHEELS: &[[f32; 3]] = &[
    [18.0, -38.0, 7.0],
    [-13.0, -38.0, 7.0],
    [19.0, 28.0, 7.0],
    [-14.0, 28.0, 7.0],
];
const HUMMER_WHEELS: &[[f32; 3]] = &[
    [22.0, -35.0, 9.0],
    [-16.0, -35.0, 9.0],
    [22.0, 32.0, 9.0],
    [-16.0, 32.0, 9.0],
];
const CRUISER_WHEELS: &[[f32; 3]] = &[
    [18.0, -38.0, 7.0],
    [-12.0, -38.0, 7.0],
    [17.0, 21.0, 7.0],
    [-14.0, 21.0, 7.0],
];
const RIO_WHEELS: &[[f32; 3]] = &[
    [16.5, -27.0, 7.0],
    [-13.0, -27.0, 7.0],
    [16.5, 26.0, 7.0],
    [-13.0, 26.0, 7.0],
];
const PICKUP_WHEELS: &[[f32; 3]] = &[
    [19.5, -29.0, 7.0],
    [-15.0, -29.0, 7.0],
    [21.0, 26.0, 7.0],
    [-16.0, 26.0, 7.0],
];
/// The cab and the Mustang.
const SEDAN_WHEELS: &[[f32; 3]] = &[
    [18.0, -33.0, 7.0],
    [-13.0, -33.0, 7.0],
    [19.0, 28.0, 7.0],
    [-14.0, 28.0, 7.0],
];
const FORKLIFT_WHEELS: &[[f32; 3]] = &[
    [13.0, 13.0, 5.0],
    [-8.0, 13.0, 5.0],
    [13.0, -17.0, 5.0],
    [-8.0, -17.0, 5.0],
];
const CHOPPER_WHEELS: &[[f32; 3]] = &[
    [1.5, -24.0, 7.0],
    [1.5, 16.0, 7.0],
];

pub const BUICK: VehicleSpec = car(
    "Buick", "cl2_buick", "cl2_buick", 4, 1.0, 16.0, wheels(RIMS[0], 1.5, BUICK_WHEELS),
);
pub const BOX_TRUCK: VehicleSpec = VehicleSpec {
    handling: &physics::VAN,
    ..car("Box truck", "cl2_boxtruck", "cl2_boxtruck", 1, 1.0, 6.0, wheels(RIMS[0], 1.7, BOX_TRUCK_WHEELS))
};
pub const BMW: VehicleSpec = car(
    "BMW", "cl2_bmw", "cl2_bmw", 4, 1.0, 15.0, wheels(RIMS[1], 1.5, BMW_WHEELS),
);
pub const HUMMER: VehicleSpec = car(
    "H2", "cl2_h2", "cl2_h2", 3, 1.0, 23.0, wheels(RIMS[4], 2.0, HUMMER_WHEELS),
);
pub const CRUISER: VehicleSpec = VehicleSpec {
    crew: Some(Crew::Cop),
    cargo: Some(("cl2_lightbar", "s_tex_cl2_lightbar_0")),
    ..car("Police car", "cl2_police", "cl2_police", 1, 1.0, 17.0, wheels(RIMS[3], 1.5, CRUISER_WHEELS))
};
pub const RIO: VehicleSpec = car(
    "Rio", "cl2_rio", "cl2_rio", 5, 1.0, 4.0, wheels(RIMS[1], 1.5, RIO_WHEELS),
);
pub const PICKUP: VehicleSpec = car(
    "Pickup", "cl2_pickup", "cl2_pickup", 4, 1.0, 11.0, wheels(RIMS[1], 1.5, PICKUP_WHEELS),
);
pub const MEDIC_TRUCK: VehicleSpec = VehicleSpec {
    handling: &physics::VAN,
    ..car("Ambulance", "cl2_boxtruck", "cl2_ambulance", 1, 1.0, 6.0, wheels(RIMS[0], 1.7, BOX_TRUCK_WHEELS))
};
pub const CAB: VehicleSpec = car(
    "Taxi", "cl2_taxi", "cl2_taxi", 1, 1.0, 4.0, wheels(RIMS[1], 1.5, SEDAN_WHEELS),
);
pub const FASTBACK: VehicleSpec = car(
    "Mustang", "cl2_mustang", "cl2_mustang", 3, 1.0, 14.0, wheels(RIMS[1], 1.5, SEDAN_WHEELS),
);
pub const SCHOOL_BUS: VehicleSpec = VehicleSpec {
    handling: &physics::FIRE_TRUCK,
    cargo: Some(("cl2_schoolbus_wheels", "s_tex_cl2_buswheels_0")),
    ..car("School bus", "cl2_schoolbus", "cl2_schoolbus", 1, 1.0, 8.0, None)
};
pub const FORKLIFT: VehicleSpec = VehicleSpec {
    handling: &physics::FORKLIFT,
    ..car("Forklift", "cl2_forklift", "cl2_forklift", 1, 1.0, 8.0, wheels("s_tx_wheel_5", 1.1, FORKLIFT_WHEELS))
};
/// Saved at the scale of the cross bike, whose riders sit on it: a little
/// further back and lower, on its long and low seat.
pub const CHOPPER: VehicleSpec = VehicleSpec {
    wheels: Some(Wheels {
        model: "cl2_chopper_wheel",
        texture: RIMS[1],
        scale: 1.0,
        offsets: CHOPPER_WHEELS,
        steer: 2.0,
    }),
    handling: &physics::STREET_BIKE,
    ride: Some(Ride {
        seat: [-2.0, 0.0, -4.0],
        ..CROSS_RIDE
    }),
    ..car("Chopper", "cl2_chopper", "cl2_chopper", 1, 6.5, 11.5, None)
};

/// What drives through Torina City, as in `ped_car_par` of Crimelife 2.
pub const TORINA_TRAFFIC: [&VehicleSpec; 9] = [
    &BUICK, &BOX_TRUCK, &BMW, &HUMMER, &RIO, &CAB, &PICKUP, &FASTBACK, &CHOPPER,
];

/// What the townspeople of a town drive.
pub fn roster(city: City) -> &'static [&'static VehicleSpec] {
    match city {
        City::Seaside => &TRAFFIC_ROSTER,
        City::Torina => &TORINA_TRAFFIC,
    }
}

/// The police car of a town.
pub fn police_car(city: City) -> &'static VehicleSpec {
    match city {
        City::Seaside => &POLICE_CAR,
        City::Torina => &CRUISER,
    }
}

/// What the townspeople drive.
pub const TRAFFIC_ROSTER: [&VehicleSpec; 15] = [
    &MUSTANG, &H2, &GOLF, &LOWRIDER, &STREET_BIKE, &VESPA, &CROSSBIKE, &PROBE, &SMART, &VAN,
    &MERCURY, &RAM, &TAXI, &R8, &GALLARDO,
];
/// Parking spots, and the way the cars on them face.
/// For tests that look vehicles up by their names.
#[cfg(test)]
pub const ALL_VEHICLES: [&VehicleSpec; 37] = [
    &MUSTANG, &LOWRIDER, &GOLF, &PROBE, &MERCURY, &TAXI, &RAM, &FATHER_RAM, &SMART, &H2, &VAN,
    &FIRE_TRUCK, &AMBULANCE, &POLICE_CAR, &FBI_TRUCK, &CROSSBIKE, &STREET_BIKE, &VESPA,
    &DELIVERY_VESPA, &R8, &GALLARDO, &TANK, &BUS, &BUICK, &BOX_TRUCK, &BMW, &HUMMER, &CRUISER,
    &RIO, &PICKUP, &MEDIC_TRUCK, &CAB, &FASTBACK, &SCHOOL_BUS, &FORKLIFT, &CHOPPER, &HELICOPTER,
];

/// What the trainer can put down: everything of both games but the father's
/// Ram of the story.
pub const SPAWNABLE: [&VehicleSpec; 37] = [
    &MUSTANG, &LOWRIDER, &GOLF, &PROBE, &MERCURY, &TAXI, &RAM, &SMART, &H2, &VAN, &FIRE_TRUCK,
    &AMBULANCE, &POLICE_CAR, &FBI_TRUCK, &CROSSBIKE, &STREET_BIKE, &VESPA, &DELIVERY_VESPA, &R8,
    &GALLARDO, &TANK, &JETSKI, &HELICOPTER, &BUS, &BUICK, &BOX_TRUCK, &BMW, &HUMMER, &CRUISER,
    &RIO, &PICKUP, &MEDIC_TRUCK, &CAB, &FASTBACK, &SCHOOL_BUS, &FORKLIFT, &CHOPPER,
];

impl VehicleSpec {
    /// Its name, and which game it is from where both have one of that name.
    /// Which of the vehicles one can choose a mod or a script means: by the
    /// trainer's name for it ("Mustang (CL3)"), or by a name only one has.
    /// Capitals do not matter.
    pub fn named(name: &str) -> Option<&'static VehicleSpec> {
        let name = name.trim();
        SPAWNABLE
            .iter()
            .copied()
            .find(|spec| spec.label().eq_ignore_ascii_case(name))
            .or_else(|| {
                let mut same = SPAWNABLE.iter().copied().filter(|spec| spec.name.eq_ignore_ascii_case(name));
                let first = same.next()?;
                same.next().is_none().then_some(first)
            })
    }

    pub fn label(&self) -> String {
        let cl2 = self.model.starts_with("cl2_");
        let shared = SPAWNABLE.iter().filter(|other| other.name == self.name).count() > 1;
        match (shared, cl2) {
            (true, true) => format!("{} (CL2)", self.name),
            (true, false) => format!("{} (CL3)", self.name),
            _ => self.name.to_string(),
        }
    }
}

const PARKING_SPOTS: [(&str, f32); 4] = [
    ("object7458", 0.0),
    ("object7459", 90.0),
    ("object7460", 180.0),
    ("object7461", 270.0),
];
/// Always the same vehicle, and which way it faces. The markers of the fire
/// engine and the ambulances are children of `object7461` in the original, and
/// so what they make faces south like whatever stands there.
const FIXED_VEHICLES: [(&str, &VehicleSpec, f32); 4] = [
    ("object7462crossbk", &CROSSBIKE, 0.0),
    ("object7471firetruck", &FIRE_TRUCK, 270.0),
    ("object7472ambul", &AMBULANCE, 270.0),
    ("object5580jetski", &JETSKI, 0.0),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Driver {
    Nobody,
    Player,
    /// Follows the streets, or the player if it is the police.
    Autopilot(Autopilot),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Autopilot {
    pub lane: Lane,
    pub speed: f32,
    /// Steps left to stand still after a bump.
    pub wait: u32,
    /// Steps spent behind an obstacle.
    pub patience: u32,
    /// Steps left to back away from what was rammed, for another run at it.
    pub back: u32,
}

#[derive(Component)]
pub struct Vehicle {
    pub spec: &'static VehicleSpec,
    pub position: Vec2,
    pub motion: CarMotion,
    /// Half the length and half the width.
    pub half: Vec2,
    /// Height of the roof.
    pub roof: f32,
    /// Bonnet, cabin and boot.
    pub shape: Shape,
    pub health: f32,
    /// Which of its paint jobs it wears.
    pub paint: usize,
    pub driver: Driver,
    /// Came with the traffic and may leave again.
    pub passing: bool,
    /// The player set it on fire, rammed it or shot it last.
    pub hit_by_player: bool,
    /// Where the autopilot is going; without it, anywhere.
    pub destination: Option<Vec2>,
    /// Nobody but its driver gets in.
    pub locked: bool,
    /// Parked by somebody in town, and not the player's to take.
    pub owned: bool,
    /// Degrees the front of a bike is up in the air, `souza`.
    pub wheelie: f32,
    /// Kept on the spot until a race starts.
    pub held: bool,
    /// Of a tank that drives itself.
    pub gun: Gun,
    bump_pause: u32,
    /// Who drives it when the player does not, and gets out when it is taken.
    pub rider: PedKind,
    /// How far it has gone down into the sea; below 0 it is sinking.
    pub depth: f32,
    /// A jet ski rides up and down on the waves like a swimmer.
    pub float: Swim,
    /// How high a helicopter is, `z`.
    pub altitude: f32,
    pub flight: Flight,
}

/// How high somebody on a bike reaches.
const RIDDEN: f32 = 30.0;
/// No bodywork is lower than this.
const LOWEST: f32 = 10.0;

/// Higher than this a helicopter is out of reach of everything on the ground.
const AIRBORNE: f32 = 10.0;

impl Vehicle {
    pub fn driven_by_player(&self) -> bool {
        self.driver == Driver::Player
    }

    /// In the air, above people, cars and lamp posts.
    pub fn airborne(&self) -> bool {
        self.altitude > AIRBORNE
    }

    /// How high the bodywork reaches at a point on it: less over the bonnet
    /// than over the cabin. Who sits on a bike or a jet ski counts as well.
    pub fn top(&self, point: Vec2) -> f32 {
        if !self.has_deck() {
            return RIDDEN;
        }
        let along = (point - self.position).dot(direction_vector(self.motion.heading));
        self.shape.at(along / self.half.x)
    }

    /// Something flat enough on top to stand on.
    pub fn has_deck(&self) -> bool {
        !self.spec.can_wheelie() && !self.spec.floats && !self.spec.flies
    }

    /// The bodywork is in the way of a point at this height.
    pub fn blocks(&self, point: Vec2, z: f32) -> bool {
        self.covers(point, 0.0) && z < self.top(point)
    }

    /// Whether a point lies within `margin` of the bodywork, on the ground.
    pub fn covers(&self, point: Vec2, margin: f32) -> bool {
        if self.airborne() {
            return false;
        }
        let ahead = direction_vector(self.motion.heading);
        let offset = point - self.position;
        offset.dot(ahead).abs() <= self.half.x + margin
            && offset.perp_dot(ahead).abs() <= self.half.y + margin
    }

    /// The way from the bodywork to a pole, less than 0 if it is inside, and the
    /// direction to it.
    fn way_to(&self, post: &Post) -> (f32, Vec2) {
        let ahead = direction_vector(self.motion.heading);
        let side = ahead.perp();
        let offset = post.at - self.position;
        let local = Vec2::new(offset.dot(ahead), offset.dot(side));
        let nearest = local.clamp(-self.half, self.half);
        let turned = |way: Vec2| ahead * way.x + side * way.y;
        if local != nearest {
            let way = local - nearest;
            return (way.length() - post.radius, turned(way.normalize()));
        }
        // Its middle is within the car: out of the nearest side.
        let depth = self.half - local.abs();
        let way = if depth.x < depth.y {
            Vec2::new(local.x.signum(), 0.0)
        } else {
            Vec2::new(0.0, local.y.signum())
        };
        (-depth.min_element() - post.radius, turned(way))
    }

    fn gap(&self, post: &Post) -> f32 {
        self.way_to(post).0
    }

    /// Keeps the car out of a pole that stands firm. True if it ran into it.
    fn stop_at(&mut self, post: &Post, world: &CollisionWorld) -> bool {
        let (gap, way) = self.way_to(post);
        let heading = self.motion.heading;
        let moved = self.position + way * gap;
        let touching = self.contacts(world, self.position, heading).len();
        if self.contacts(world, moved, heading).len() <= touching {
            self.position = moved;
        }
        let closing = self.motion.velocity.dot(way);
        if closing <= 0.0 {
            return false;
        }
        // Fast enough to break it, the car pushes on.
        if self.motion.speed() <= FAST {
            self.motion.velocity -= way * closing;
        }
        closing > 1.0
    }

    /// Points on the outline at a given place.
    pub(crate) fn outline(&self, position: Vec2, heading: f32) -> [Vec2; 12] {
        let ahead = direction_vector(heading);
        let side = Vec2::new(-ahead.y, ahead.x);
        [
            (1.0, 1.0),
            (1.0, 0.0),
            (1.0, -1.0),
            (0.5, 1.0),
            (0.5, -1.0),
            (0.0, 1.0),
            (0.0, -1.0),
            (-0.5, 1.0),
            (-0.5, -1.0),
            (-1.0, 1.0),
            (-1.0, 0.0),
            (-1.0, -1.0),
        ]
        .map(|(x, y)| position + ahead * self.half.x * x + side * self.half.y * y)
    }

    fn contacts(&self, world: &CollisionWorld, position: Vec2, heading: f32) -> Vec<Vec2> {
        let mut points = self.outline(position, heading).to_vec();
        points.retain(|point| self.hits(world, *point));
        points
    }

    /// Move one step; walls stop and turn the car. Returns the speed it hit with.
    fn advance(&mut self, world: &CollisionWorld, old_heading: f32) -> Option<f32> {
        // A car that already touches something may always move out of it.
        let mut touching = self.contacts(world, self.position, old_heading).len();
        if self.contacts(world, self.position, self.motion.heading).len() > touching {
            self.motion.heading = old_heading;
            self.motion.rotation = 0.0;
        }
        let pieces = (self.motion.speed() / 4.0).ceil().max(1.0);
        for _ in 0..pieces as u32 {
            let next = self.position + self.motion.velocity / pieces;
            let contacts = self.contacts(world, next, self.motion.heading);
            if contacts.len() > touching {
                let normal = wall_normal(|at| self.hits(world, at), &contacts, self.motion.velocity);
                let impact = -self.motion.velocity.dot(normal);
                self.motion.bounce(normal);
                return Some(impact.max(0.0));
            }
            touching = contacts.len();
            self.position = next;
        }
        let [low, high] = City::at(self.position).bounds();
        self.position = self.position.clamp(low, high);
        None
    }

    /// One step with somebody at the handlebars, and nothing else about.
    #[cfg(test)]
    pub fn ride(&mut self, world: &CollisionWorld, controls: Controls) {
        let old = self.motion.heading;
        self.motion.step(self.spec.handling, controls);
        self.advance(world, old);
    }

    /// Circles that fill the outline, for bumps between vehicles.
    fn circles(&self) -> impl Iterator<Item = Vec2> {
        let reach = (self.half.x - self.half.y).max(0.0);
        let count = (self.half.x / self.half.y).ceil().max(2.0) as i32;
        let (middle, ahead) = (self.position, direction_vector(self.motion.heading));
        (0..count).map(move |index| {
            let along = index as f32 / (count - 1) as f32 * 2.0 - 1.0;
            middle + ahead * along * reach
        })
    }

    /// A dent as deep as the original's.
    fn dent(&mut self, impact: f32) -> bool {
        if impact < DENT_SPEED || self.bump_pause > 0 {
            return false;
        }
        self.bump_pause = 8;
        self.health -= 4.0 + impact / 2.5;
        true
    }

    pub fn root(&self) -> Transform {
        let z = self.depth + self.altitude + if self.spec.floats { self.float.bob } else { 0.0 };
        Transform::from_translation(gm_to_bevy([self.position.x, self.position.y, z]))
            .with_rotation(Quat::from_rotation_y(self.motion.heading.to_radians()))
    }

    pub fn sinking(&self) -> bool {
        self.depth < 0.0
    }

    /// One step of going down in the sea: `None` on land, else whether it is
    /// gone. The player's car lasts to -30, any other to -20.
    pub(crate) fn go_down(&mut self, world: &CollisionWorld, with_player: bool) -> Option<bool> {
        let afloat = self.spec.floats || self.altitude > 0.0;
        if afloat || !self.sinking() && !world.in_sea(self.position) {
            return None;
        }
        self.motion.velocity = Vec2::ZERO;
        self.motion.rotation = 0.0;
        self.depth -= SINKING;
        Some(self.depth < if with_player { -30.0 } else { -20.0 })
    }

    /// Where its rear wheels touch the ground; twice the same for a bike.
    pub fn rear_wheels(&self) -> [Vec2; 2] {
        let mut back = 0.7 * self.half.x;
        let mut side = 0.75 * self.half.y;
        if let Some(wheels) = &self.spec.wheels {
            let rear = wheels.offsets.iter().filter(|offset| offset[1] > 0.0);
            back = rear.clone().map(|offset| offset[1]).fold(0.0, f32::max);
            side = rear.map(|offset| offset[0].abs()).fold(0.0, f32::max);
        }
        if self.spec.can_wheelie() {
            side = 0.0;
        }
        let ahead = direction_vector(self.motion.heading);
        let across = direction_vector(self.motion.heading + 90.0);
        let middle = self.position - ahead * back;
        [middle + across * side, middle - across * side]
    }

    /// What stops it: a jet ski keeps to the sea, the rest to the land and the
    /// sea, where they sink.
    fn hits(&self, world: &CollisionWorld, point: Vec2) -> bool {
        if self.spec.floats {
            world.blocked(point.x, point.y) || !world.in_sea(point)
        } else {
            world.solid(point.x, point.y)
        }
    }
}

/// Which way is out of the wall, judged by the free space around each contact.
fn wall_normal(hits: impl Fn(Vec2) -> bool, contacts: &[Vec2], velocity: Vec2) -> Vec2 {
    const PROBES: usize = 16;
    let back = -velocity.normalize_or(Vec2::X);
    let mut free = Vec2::ZERO;
    // Doubled angles of the blocked directions; opposite ones add up.
    let mut along = Vec2::ZERO;
    for contact in contacts {
        for probe in 0..PROBES {
            let way = direction_vector(probe as f32 * 360.0 / PROBES as f32);
            let spot = *contact + way * 12.0;
            if hits(spot) {
                along += Vec2::new(way.x * way.x - way.y * way.y, 2.0 * way.x * way.y);
            } else {
                free += way;
            }
        }
    }
    let normal = if free.length() > 2.5 * contacts.len() as f32 {
        free.normalize()
    } else if along.length() > 0.5 * contacts.len() as f32 {
        // As much space behind it as before it: a fence.
        Vec2::from_angle(along.to_angle() / 2.0).perp()
    } else {
        back
    };
    if normal.dot(back) >= 0.0 { normal } else { -normal }
}

#[derive(Resource, Default)]
pub struct DrivingState {
    pub(crate) active: Option<Entity>,
    pub(crate) nearby_name: Option<&'static str>,
    /// The grappling gun has pulled the player into this one.
    pub(crate) board: Option<Entity>,
    /// Pixels per step, as in the original.
    pub(crate) speed: f32,
    /// How much the tyres are sliding, 0 to 1.
    pub(crate) skid: f32,
    pub(crate) health: f32,
    pub(crate) active_name: Option<&'static str>,
}

#[derive(Component)]
pub(crate) struct Chassis(Entity);

/// The blades of a helicopter.
#[derive(Component)]
pub(crate) struct Rotor(Entity);

/// The blur of fast blades, over the rotor of this helicopter.
#[derive(Component)]
pub(crate) struct RotorBlur(Entity);

/// A shadow that stays on the ground under a helicopter.
#[derive(Component)]
pub(crate) struct GroundShadow(Entity);

/// The rotor turns 36 above the helicopter's `z`; the body is drawn at 20, so
/// the rotor is 16 above the body. Its mast then reaches just into the roof.
const ROTOR_ABOVE_BODY: f32 = 36.0 - 20.0;
/// `cpad` reaches 48 from its middle, drawn 1.5 times as large; its blades lie
/// between 2 and 7.4 above where it is drawn.
const ROTOR_REACH: f32 = 72.0;
const ROTOR_MIDDLE: f32 = 4.7;
/// The blur shows once the rotor turns this much a step, and lets this much
/// of what is behind it through.
const BLURRING: f32 = 12.0;
const BLUR_ALPHA: u8 = 120;
/// Shadows lie this far above the ground.
const SHADOW_LIFT: f32 = 0.45;
/// A helicopter's shadow shows only below this, as `if z < 40` draws it.
const SHADOW_BELOW: f32 = 40.0;

/// The upper part of a tank, with the gun.
#[derive(Component)]
pub(crate) struct Turret(Entity);

/// Beams that shine at night.
#[derive(Component)]
#[require(Visibility)]
pub(crate) struct Headlights(pub Entity);

/// Painted parts of a vehicle.
#[derive(Component)]
pub struct Bodywork(pub Entity);

#[derive(Component)]
pub(crate) struct Wheel {
    vehicle: Entity,
    offset: [f32; 3],
}

#[derive(Component)]
#[require(Visibility)]
pub(crate) struct Rider(pub Entity);

/// The townsperson on a bike, in the clothes of `Vehicle::rider`; the looks of
/// the heroes are for the player.
#[derive(Component)]
#[require(Transform, Visibility)]
pub(crate) struct Stranger;

/// What a rider may have on the head: the helmet (0), or something from the
/// player's wardrobe.
#[derive(Component)]
pub(crate) struct RiderGear {
    vehicle: Entity,
    gear: usize,
}

/// A hat the player has chosen to wear takes the place of the helmet.
pub(crate) fn dress_riders(
    progress: Res<Progress>,
    vehicles: Query<&Vehicle>,
    mut gear: Query<(&RiderGear, &mut Visibility)>,
) {
    for (item, mut visibility) in &mut gear {
        let vehicle = vehicles.get(item.vehicle).ok();
        let player = vehicle.is_some_and(Vehicle::driven_by_player);
        let hats = player && progress.hero != Hero::Franky;
        let worn = if hats { progress.clothes[2] } else { 0 };
        // `object5581jetski` draws a hat, but never a helmet.
        let bare = vehicle.is_some_and(|vehicle| vehicle.spec.floats) && item.gear == 0;
        visibility.set_if_neq(if item.gear == worn && !bare {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

pub fn setup_vehicles(
    mut commands: Commands,
    mut library: Library,
    cache: Res<ModelCache>,
    collision: Res<CollisionWorld>,
) {
    commands.insert_resource(DrivingState::default());
    let mut rng = rand::thread_rng();

    // Have every mesh and texture ready before traffic needs it.
    for spec in TRAFFIC_ROSTER
        .into_iter()
        .chain(TORINA_TRAFFIC)
        .chain([&POLICE_CAR, &CRUISER, &FBI_TRUCK, &TANK])
    {
        for paint in 0..spec.paints {
            library.solid(&spec.paint(paint));
        }
        library.part(spec.model, [spec.scale; 3], [0.0; 3]);
    }

    let mut park = |spec, x: f32, y: f32, direction, paint| {
        let spot = Vec2::new(x, y);
        spawn_vehicle(&mut commands, &mut library, &cache, spec, spot, direction, paint)
    };
    // Keep a starter car close, but leave the taxi of the intro room to pull out.
    park(&MUSTANG, SPAWN_X + 260.0, SPAWN_Y - 50.0, 0.0, 0);
    // Mission 1 places the father's Dodge Ram at this exact room location.
    let (at, facing) = FATHERS_PLACE;
    park(&FATHER_RAM, at.x, at.y, facing, 2);
    // Park the tank at the far edge of town near the weapon pickup.
    park(&TANK, 9744.0, 1120.0, 180.0, 0);

    let mut count = 3;
    let mut parked = 0;
    let mut owned = Vec::new();
    for (name, x, y) in room_objects(include_str!("../assets/room399.tsv")) {
        if let Some((_, spec, direction)) = FIXED_VEHICLES.iter().find(|fixed| fixed.0 == name) {
            park(spec, x, y, *direction, 0);
        } else if let Some((_, direction)) = PARKING_SPOTS.iter().find(|spot| spot.0 == name) {
            let spec = TRAFFIC_ROSTER[parked % TRAFFIC_ROSTER.len()];
            parked += 1;
            let car = park(spec, x, y, *direction, rng.gen_range(0..spec.paints));
            owned.push(car);
        } else {
            continue;
        }
        count += 1;
        if blocked_at(&collision, x, y, 4.0) && name != "object5580jetski" {
            warn!("{name} at {x}, {y} is parked inside a wall");
        }
    }
    for car in owned {
        belongs_to_somebody(&mut commands, car);
    }
    info!("spawned {count} driveable vehicles");
}

/// To take it is theft. Nobody minds who drives the vehicles of the jobs.
pub fn belongs_to_somebody(commands: &mut Commands, car: Entity) {
    commands.entity(car).entry::<Vehicle>().and_modify(|mut vehicle| vehicle.owned = true);
}

pub fn spawn_vehicle(
    commands: &mut Commands,
    library: &mut Library,
    cache: &ModelCache,
    spec: &'static VehicleSpec,
    position: Vec2,
    direction: f32,
    paint: usize,
) -> Entity {
    let material = library.solid(&spec.paint(paint));
    let vehicle = Vehicle {
        spec,
        position,
        motion: CarMotion {
            heading: direction,
            ..default()
        },
        half: half_size(cache, spec),
        roof: roof_height(cache, spec),
        shape: Shape::of(cache, spec),
        health: FULL_HEALTH,
        paint,
        driver: Driver::Nobody,
        passing: false,
        hit_by_player: false,
        destination: None,
        locked: false,
        owned: false,
        wheelie: 0.0,
        held: false,
        gun: Gun::default(),
        bump_pause: 0,
        depth: 0.0,
        float: Swim::default(),
        altitude: 0.0,
        flight: Flight::default(),
        rider: spec
            .crew
            .map_or_else(|| PedKind::civilian(&mut rand::thread_rng()), PedKind::Law),
    };
    let rider_kind = vehicle.rider;
    let root = vehicle.root();
    let vehicle_half = vehicle.half;
    let shadow = if spec.ride.is_some() {
        [24.0, 4.0]
    } else {
        [vehicle.half.x * 1.3, vehicle.half.y * 1.3]
    };
    let entity = commands.spawn((vehicle, Stepped::new(root), root)).id();
    // Nothing throws a shadow on the sea.
    if !spec.floats {
        // `d3d_draw_floor(-46, -22, ...)` under a helicopter, on the ground.
        let shadow = if spec.flies { [46.0, 22.0] } else { shadow };
        let mut floor = commands.spawn((
            Mesh3d(library.floor([-shadow[0], -shadow[1]], shadow)),
            MeshMaterial3d(library.blended("s_spr_carshadow_0")),
            Transform::from_xyz(0.0, SHADOW_LIFT, 0.0),
            ChildOf(entity),
        ));
        if spec.flies {
            floor.insert(GroundShadow(entity));
        }
    }

    let turn = Transform::from_rotation(Quat::from_rotation_y(spec.model_rotation.to_radians()));
    let at = Transform::from_xyz(0.0, spec.body_height, 0.0);
    let chassis = commands
        .spawn((Chassis(entity), Stepped::new(at), at, ChildOf(entity)))
        .id();
    for model in [Some(spec.model), spec.second_model].into_iter().flatten() {
        let mut part = commands.spawn((
            Bodywork(entity),
            Mesh3d(library.part(model, [spec.scale; 3], [0.0; 3])),
            MeshMaterial3d(material.clone()),
            turn,
            ChildOf(chassis),
        ));
        if spec.has_cannon() && Some(model) == spec.second_model {
            part.insert(Turret(entity));
        }
    }
    if let Some((model, texture)) = spec.cargo {
        commands.spawn((
            Mesh3d(library.part(model, [spec.scale; 3], [0.0; 3])),
            MeshMaterial3d(library.solid(texture)),
            turn,
            ChildOf(chassis),
        ));
    }
    if spec.flies {
        // The skids, two walls of `background1996` under the body: the
        // picture's top row is the skid on the ground, and its struts go up.
        let skid = library.standing_wall([6.0 * spec.scale, spec.scale]);
        let struts = library.solid("b_background1996");
        for side in [-1.0, 1.0] {
            commands.spawn((
                Mesh3d(skid.clone()),
                MeshMaterial3d(struts.clone()),
                Transform::from_xyz(0.0, -1.5 * spec.scale, side * spec.scale),
                ChildOf(chassis),
            ));
        }
        // The original keeps the rotor level when the body tilts, which pulls
        // the mast off the roof; here it tilts with the body.
        let at = Transform::from_xyz(0.0, ROTOR_ABOVE_BODY, 0.0);
        let rotor = commands
            .spawn((
                Rotor(entity),
                // `d3d_model_draw(cpad, 0, 0, 5, ...)`
                Mesh3d(library.part("cpad", [1.5, 1.5, 0.8], [0.0, 0.0, 5.0])),
                MeshMaterial3d(library.solid("s_sprite6580_0")),
                Stepped::new(at),
                at,
                ChildOf(chassis),
            ))
            .id();
        commands.spawn((
            RotorBlur(entity),
            Mesh3d(library.disc(ROTOR_REACH)),
            MeshMaterial3d(library.tinted("s_sprite6580_0", [255; 3], BLUR_ALPHA)),
            Transform::from_xyz(0.0, ROTOR_MIDDLE, 0.0),
            Visibility::Hidden,
            ChildOf(rotor),
        ));
    }
    if spec.wheels.is_some() {
        // The lights were made to fit the Mustang and the street bike.
        let (model, scale, offset) = if spec.ride.is_some() {
            ("bikelights", [spec.scale; 3], [0.9, 0.0, -0.2])
        } else {
            ("carlights", [vehicle_half.x / BEAM_REACH, 3.6, 3.6], [0.0; 3])
        };
        commands.spawn((
            Headlights(entity),
            Mesh3d(library.part(model, scale, offset)),
            MeshMaterial3d(library.beaming("s_sprite2565_0", 6)),
            Transform::default(),
            Visibility::Hidden,
            ChildOf(chassis),
        ));
    }
    if let Some(ride) = &spec.ride {
        let helmet = library.solid("s_sprite2560_0");
        // Townspeople wear what Eric does in the same places of the picture.
        let stranger_body = library.solid(&rider_kind.body_texture());
        let stranger_legs = library.solid(rider_kind.legs_texture());
        let seat = Transform::from_translation(gm_to_bevy(ride.seat));
        let rider = commands
            .spawn((
                Rider(entity),
                seat,
                Visibility::Hidden,
                ChildOf(chassis),
            ))
            .id();
        let stranger = commands.spawn((Stranger, ChildOf(rider))).id();
        let mut add = |look, model: &str, scale, offset, material| {
            commands.spawn((
                Mesh3d(library.part(model, [scale; 3], offset)),
                MeshMaterial3d(material),
                Transform::default(),
                ChildOf(look),
            ));
        };
        add(stranger, ride.legs, spec.scale, ride.legs_offset, stranger_legs);
        let bodies = [0, 1, 2, 3].map(|part| format!("{}_{part}", ride.body));
        for model in &bodies {
            add(stranger, model, spec.scale, ride.body_offset, stranger_body.clone());
        }
        let ([ahead, up], nose) = ride.head;
        let head = Transform::from_xyz(ahead * spec.scale, up * spec.scale, 0.0)
            .with_rotation(Quat::from_rotation_z(nose.to_radians()));
        commands.spawn((
            Mesh3d(library.part("helmet", [spec.scale; 3], [0.0; 3])),
            MeshMaterial3d(helmet),
            head,
            ChildOf(stranger),
        ));
        for hero in Hero::ALL {
            let look = commands.spawn((Look(hero), ChildOf(rider))).id();
            let mut shapes = hero.sitting(library, ride.pose, (&bodies, spec.scale, ride.body_offset));
            if hero == Hero::Franky {
                // His hair leaves no room for hats, so he wears a helmet on bikes.
                let [legs, shoes] = [LEGS, SHOES].map(|piece| hero.first(library, piece));
                let covers = library.solid("s_sprite2560_0");
                let mut sits = |part, material| {
                    let model = format!("fk_{}_{part}", ride.pose);
                    shapes.push((library.part(&model, [1.0; 3], [0.0; 3]), material));
                };
                sits("legs", legs);
                sits("shoes", shoes);
                if !spec.floats {
                    sits("helmet", covers);
                }
            } else {
                let legs = library.part(ride.legs, [spec.scale; 3], ride.legs_offset);
                shapes.push((legs, hero.first(library, LEGS)));
            }
            for (mesh, material) in shapes {
                let shape = (Mesh3d(mesh), MeshMaterial3d(material));
                commands.spawn((shape, Transform::default(), ChildOf(look)));
            }
            if hero == Hero::Franky {
                continue;
            }
            let hats = HATS.into_iter().enumerate();
            let hats = hats.map(|(number, model)| (model, format!("s_tex_hats_{number}")));
            let worn = std::iter::once(("helmet", "s_sprite2560_0".to_string())).chain(hats).enumerate();
            // There is no helmet for the head of a cheetah.
            for (gear, (model, texture)) in worn.skip(hero.cheetah().is_some() as usize) {
                commands.spawn((
                    RiderGear { vehicle: entity, gear },
                    Mesh3d(library.part(model, [spec.scale; 3], hero.hat_offset(gear))),
                    MeshMaterial3d(library.solid(&texture)),
                    head,
                    Visibility::Hidden,
                    ChildOf(look),
                ));
            }
        }
    }
    if let Some(wheels) = &spec.wheels {
        let mesh = library.part(wheels.model, [wheels.scale; 3], [0.0; 3]);
        for offset in wheels.offsets {
            let at = wheel_place(*offset, 0.0, 0.0);
            commands.spawn((
                Wheel {
                    vehicle: entity,
                    offset: *offset,
                },
                Mesh3d(mesh.clone()),
                MeshMaterial3d(library.solid(wheels.texture)),
                Stepped::new(at),
                at,
                ChildOf(entity),
            ));
        }
    }
    entity
}

/// Paint, chrome and rubber after the fire.
const BURNT: [u8; 3] = [112, 100, 92];

/// Everything a wreck is made of, around the ground under its middle: the same
/// parts as `spawn_vehicle` puts together, without glass lights and riders.
#[allow(clippy::type_complexity)]
pub fn wreck_parts(
    library: &mut Library,
    spec: &VehicleSpec,
    paint: usize,
) -> Vec<(Handle<Mesh>, Handle<Paint>, Transform)> {
    let at = Transform::from_xyz(0.0, spec.body_height, 0.0);
    let turn = Transform::from_rotation(Quat::from_rotation_y(spec.model_rotation.to_radians()));
    let painted = library.coloured(&spec.paint(paint), BURNT);
    let mut parts = vec![(library.part(spec.model, [spec.scale; 3], [0.0; 3]), painted.clone(), at * turn)];
    if let Some(model) = spec.second_model {
        // The blast has thrown the turret askew.
        let askew = if spec.has_cannon() {
            Quat::from_rotation_y(0.5) * Quat::from_rotation_x(0.12)
        } else {
            turn.rotation
        };
        let mesh = library.part(model, [spec.scale; 3], [0.0; 3]);
        parts.push((mesh, painted, at * Transform::from_rotation(askew)));
    }
    if let Some((model, texture)) = spec.cargo {
        let mesh = library.part(model, [spec.scale; 3], [0.0; 3]);
        parts.push((mesh, library.coloured(texture, BURNT), at * turn));
    }
    if spec.flies {
        let skid = library.standing_wall([6.0 * spec.scale, spec.scale]);
        let struts = library.coloured("b_background1996", BURNT);
        for side in [-1.0, 1.0] {
            let place = Transform::from_xyz(0.0, -1.5 * spec.scale, side * spec.scale);
            parts.push((skid.clone(), struts.clone(), at * place));
        }
        let bent = Transform::from_xyz(0.0, ROTOR_ABOVE_BODY, 0.0).with_rotation(Quat::from_rotation_x(0.1));
        let blades = library.part("cpad", [1.5, 1.5, 0.8], [0.0, 0.0, 5.0]);
        parts.push((blades, library.coloured("s_sprite6580_0", BURNT), at * bent));
    }
    if let Some(wheels) = &spec.wheels {
        let mesh = library.part(wheels.model, [wheels.scale; 3], [0.0; 3]);
        let rubber = library.coloured(wheels.texture, BURNT);
        for offset in wheels.offsets {
            parts.push((mesh.clone(), rubber.clone(), wheel_place(*offset, 0.0, 0.0)));
        }
    }
    parts
}

/// How high a vehicle is, piece by piece from the back to the front.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape(pub [f32; Self::PIECES]);

impl Shape {
    const PIECES: usize = 16;

    fn of(cache: &ModelCache, spec: &VehicleSpec) -> Self {
        let half = half_size(cache, spec);
        let mut shape = [0.0f32; Self::PIECES];
        let turn = spec.model_rotation.to_radians();
        if let Some(model) = cache.models.get(spec.model) {
            for corners in model.verts.chunks_exact(3) {
                // Along the vehicle, across it, and up.
                let corners = [0, 1, 2].map(|number| {
                    let [x, y, z] = corners[number];
                    let along = (x * turn.cos() + y * turn.sin()) * spec.scale / half.x;
                    let across = (y * turn.cos() - x * turn.sin()) * spec.scale / half.y;
                    let piece = (along + 1.0) / 2.0 * Self::PIECES as f32;
                    (piece, across, spec.body_height + z * spec.scale)
                });
                // Only the middle: the sides of a truck's bed are no floor.
                if corners.iter().all(|corner| corner.1 > 0.6) || corners.iter().all(|corner| corner.1 < -0.6) {
                    continue;
                }
                for (number, height) in shape.iter_mut().enumerate() {
                    let (low, high) = (number as f32, number as f32 + 1.0);
                    for side in 0..3 {
                        let (a, b) = (corners[side], corners[(side + 1) % 3]);
                        let at = |piece: f32| a.2 + (b.2 - a.2) * (piece - a.0) / (b.0 - a.0);
                        if (low..=high).contains(&a.0) {
                            *height = height.max(a.2);
                        }
                        for edge in [low, high] {
                            if (a.0.min(b.0)..a.0.max(b.0)).contains(&edge) {
                                *height = height.max(at(edge));
                            }
                        }
                    }
                }
            }
        }
        // Lights and turrets are no part of it. A gap between bumper and wheels is no hole to walk into.
        for number in 0..Self::PIECES {
            if shape[number] < LOWEST {
                let near = |other: &usize| other.abs_diff(number);
                let next = (0..Self::PIECES).filter(|other| shape[*other] >= LOWEST).min_by_key(near);
                shape[number] = next.map_or(LOWEST, |next| shape[next]);
            }
        }
        Self(shape)
    }

    /// From -1 at the back to 1 at the front; beyond that as at the end.
    fn at(&self, along: f32) -> f32 {
        let piece = (along + 1.0) / 2.0 * Self::PIECES as f32;
        self.0[(piece.max(0.0) as usize).min(Self::PIECES - 1)]
    }
}

pub(crate) fn half_size(cache: &ModelCache, spec: &VehicleSpec) -> Vec2 {
    if let Some([long, wide]) = spec.size {
        return Vec2::new(long, wide);
    }
    let mut half = Vec2::splat(1.0);
    if let Some(model) = cache.models.get(spec.model) {
        for vertex in &model.verts {
            half = half.max(Vec2::new(vertex[0].abs(), vertex[1].abs()) * spec.scale);
        }
    }
    if spec.model_rotation != 0.0 {
        half = half.yx();
    }
    // Mirrors and handlebars do not count.
    Vec2::new(half.x, (half.y * 0.92).max(5.0))
}

fn roof_height(cache: &ModelCache, spec: &VehicleSpec) -> f32 {
    let top = cache.models.get(spec.model).map_or(0.0, |model| {
        model.verts.iter().map(|vertex| vertex[2]).fold(0.0, f32::max)
    });
    spec.body_height + top * spec.scale
}

fn wheel_position([dx, dy, z]: [f32; 3]) -> Vec3 {
    Vec3::new(-dy, z, -dx)
}

/// `rot_x(90 + spin)`, `rot_y(180)`, `rot_z(90 + steering)`.
fn wheel_place(offset: [f32; 3], spin: f32, steering: f32) -> Transform {
    Transform::from_translation(wheel_position(offset)).with_rotation(
        Quat::from_rotation_y((90.0 + steering).to_radians())
            * Quat::from_rotation_z(180f32.to_radians())
            * Quat::from_rotation_x((90.0 + spin).to_radians()),
    )
}

fn held_controls(doing: &Doing, pad: &Pad, bike: bool) -> Controls {
    let keys = doing.pressed(Action::SteerLeft) as i32 as f32
        - doing.pressed(Action::SteerRight) as i32 as f32;
    Controls {
        throttle: doing.pressed(Action::Accelerate),
        reverse: doing.pressed(if bike { Action::BikeReverse } else { Action::Reverse }),
        handbrake: doing.pressed(Action::Handbrake),
        steer: if keys == 0.0 { -pad.left.x } else { keys },
    }
}

fn flight_keys(doing: &Doing, pad: &Pad) -> FlightKeys {
    // The stick steers, as it does a car; the triggers fly forward and back.
    FlightKeys {
        forward: doing.pressed(Action::Accelerate),
        back: doing.pressed(Action::Reverse),
        left: doing.pressed(Action::SteerLeft) || pad.left.x < -0.5,
        right: doing.pressed(Action::SteerRight) || pad.left.x > 0.5,
        climb: doing.pressed(Action::Climb),
        descend: doing.pressed(Action::Descend),
    }
}

/// Getting in and out.
#[allow(clippy::too_many_arguments)]
pub fn enter_and_leave(
    mut presses: ResMut<Presses>,
    collision: Res<CollisionWorld>,
    crime: Res<Crime>,
    mut driving: ResMut<DrivingState>,
    mut player: ResMut<PlayerState>,
    mut camera: ResMut<CameraRig>,
    (mut peds, mut thefts): (MessageWriter<NewPed>, MessageWriter<Theft>),
    mut vehicles: Query<(Entity, &mut Vehicle)>,
    mut body: Query<(&mut Stepped, &mut Visibility), With<Player>>,
) {
    let pulled_in = driving.board.take().filter(|_| crime.alive() && !player.down());
    let pressed = std::mem::take(&mut presses.enter) && crime.alive() && !player.down();
    let Ok((mut stepped, mut visibility)) = body.single_mut() else {
        return;
    };

    if let Some(active) = driving.active {
        let Ok((_, mut vehicle)) = vehicles.get_mut(active) else {
            driving.active = None;
            driving.active_name = None;
            *visibility = Visibility::Inherited;
            return;
        };
        // Nobody gets out of a car as the sea closes over it, nor of a
        // helicopter that has not landed. The dead fall out anyway.
        let aloft = vehicle.altitude >= flight::LANDED;
        if (pressed && !aloft || !crime.alive()) && !vehicle.sinking() {
            let Some(spot) = way_out(&vehicle, &collision) else {
                return;
            };
            vehicle.driver = Driver::Nobody;
            player.place(spot, vehicle.motion.heading);
            stepped.jump(player.root());
            camera.yaw = vehicle.motion.heading;
            *visibility = Visibility::Inherited;
            driving.active = None;
            driving.active_name = None;
        }
        return;
    }

    let here = player.position();
    // Nothing is in reach of a player who flies above it.
    if player.out_of_reach() && pulled_in.is_none() {
        driving.nearby_name = None;
        return;
    }
    let within_reach = vehicles
        .iter()
        .filter(|(_, vehicle)| vehicle.covers(here, REACH) && !vehicle.locked && !vehicle.sinking())
        .min_by(|a, b| {
            let distance = |vehicle: &Vehicle| vehicle.position.distance(here);
            distance(a.1).total_cmp(&distance(b.1))
        })
        .map(|(entity, _)| entity);
    let nearest = pulled_in.or(within_reach);
    driving.nearby_name = None;
    let Some((entity, mut vehicle)) = nearest.and_then(|entity| vehicles.get_mut(entity).ok())
    else {
        return;
    };
    driving.nearby_name = Some(vehicle.spec.name);
    if !pressed && pulled_in.is_none() {
        return;
    }
    if let Driver::Autopilot(_) = vehicle.driver {
        // The driver is thrown out on the far side.
        let spot = way_out(&vehicle, &collision).unwrap_or(vehicle.position);
        peds.write(NewPed::driver_of(&vehicle, spot));
        thefts.write(Theft(vehicle.position));
    } else if vehicle.owned {
        thefts.write(Theft(vehicle.position));
    }
    // Stolen once, it is as good as the player's.
    vehicle.owned = false;
    vehicle.driver = Driver::Player;
    vehicle.motion.velocity = Vec2::ZERO;
    vehicle.hit_by_player = true;
    // `autoheightgain = 40`: it lifts off by itself.
    if vehicle.spec.flies {
        vehicle.flight = Flight {
            lift: flight::LIFT_STEPS,
            ..default()
        };
    }
    *visibility = Visibility::Hidden;
    driving.active = Some(entity);
    driving.active_name = Some(vehicle.spec.name);
    driving.nearby_name = None;
}

/// The player has just taken a car that belongs to somebody else, here.
#[derive(Message, Clone, Copy)]
pub struct Theft(pub Vec2);

/// The rider of the player's bike flies off: `obj_plfallendown`.
#[derive(Message, Clone, Copy)]
pub struct Spill {
    /// Speed of the bike before it hit.
    pub speed: f32,
    /// Way the bike was going, as a unit vector.
    pub way: Vec2,
    pub sound: Sfx,
}

/// Where the rider of a bike that hit something comes down: on the far side of
/// whatever is low enough to fly over, else beside the bike.
pub fn landing(
    world: &CollisionWorld,
    bike: &Vehicle,
    way: Vec2,
    taken: impl Fn(Vec2) -> bool,
) -> Vec2 {
    let start = bike.position;
    let mut flown = 0.0;
    while flown < FLIGHT {
        flown += 4.0;
        let at = start + way * flown;
        if world.blocked(at.x, at.y) && world.height_at(at) >= OVER {
            break;
        }
        let clear = !blocked_at(world, at.x, at.y, 7.0) && !taken(at);
        if flown >= bike.half.x + 12.0 && clear {
            return at;
        }
    }
    way_out(bike, world).filter(|spot| !taken(*spot)).unwrap_or(start)
}

/// Throw the player off the bike when it has hit something.
#[allow(clippy::too_many_arguments)]
pub fn spill_rider(
    mut spills: MessageReader<Spill>,
    collision: Res<CollisionWorld>,
    audio: Res<GameAudio>,
    mut crime: ResMut<Crime>,
    mut driving: ResMut<DrivingState>,
    mut player: ResMut<PlayerState>,
    mut camera: ResMut<CameraRig>,
    mut vehicles: Query<(Entity, &mut Vehicle)>,
    mut body: Query<(&mut Stepped, &mut Visibility), With<Player>>,
) {
    let Some(spill) = spills.read().last().copied() else { return };
    let Some(active) = driving.active else { return };
    let Ok((mut stepped, mut visibility)) = body.single_mut() else { return };
    let Ok((_, bike)) = vehicles.get(active) else { return };
    if !bike.driven_by_player() || bike.spec.spills_above(false).is_none() {
        return;
    }
    let to = landing(&collision, bike, spill.way, |at| {
        vehicles.iter().any(|(entity, vehicle)| entity != active && vehicle.covers(at, 7.0))
    });
    // As the original: body armour takes all of it, if there is any.
    let harm = if crime.god { 0.0 } else { 4.0 + spill.speed };
    if crime.armor > 0.0 {
        crime.armor = (crime.armor - harm).max(0.0);
    } else {
        crime.health = (crime.health - harm).max(0.0);
    }
    crime.pain = 1.0;
    audio.play(spill.sound);
    let Ok((_, mut bike)) = vehicles.get_mut(active) else { return };
    bike.driver = Driver::Nobody;
    let direction = physics::vector_direction(spill.way);
    player.throw(bike.position, to, direction);
    stepped.jump(player.root());
    camera.yaw = direction;
    *visibility = Visibility::Inherited;
    driving.active = None;
    driving.active_name = None;
}

/// A free spot beside or behind the vehicle.
pub fn way_out(vehicle: &Vehicle, collision: &CollisionWorld) -> Option<Vec2> {
    let ahead = direction_vector(vehicle.motion.heading);
    let left = Vec2::new(ahead.y, -ahead.x);
    let (side, end) = (vehicle.half.y + 12.0, vehicle.half.x + 12.0);
    [left * side, -left * side, -ahead * end, ahead * end]
        .into_iter()
        .map(|offset| vehicle.position + offset)
        .find(|spot| !solid_at(collision, spot.x, spot.y, 7.0))
}

/// Holding the down arrow at speed lifts the front wheel of a bike.
fn pull_up(vehicle: &mut Vehicle, held: bool) {
    let speed = vehicle.motion.speed();
    if held && vehicle.spec.can_wheelie() && speed > 5.0 {
        vehicle.wheelie = (vehicle.wheelie + 2.0).min(30.0);
    } else {
        vehicle.wheelie = (vehicle.wheelie - 5.0).max(0.0);
    }
}

/// Steps in which the law backs away from a car it has rammed.
const BACK_AWAY: u32 = 28;

/// Roll every vehicle on by one step and settle what it runs into.
#[allow(clippy::too_many_arguments)]
pub fn move_vehicles(
    (doing, pad): (Res<Doing>, Res<Pad>),
    mut collision: ResMut<CollisionWorld>,
    audio: Res<GameAudio>,
    mut crime: ResMut<Crime>,
    mut driving: ResMut<DrivingState>,
    mut player: ResMut<PlayerState>,
    (mut effects, mut struck): (MessageWriter<Effect>, MessageWriter<Struck>),
    mut spills: MessageWriter<Spill>,
    mut vehicles: Query<(Entity, &mut Vehicle, &mut Stepped)>,
) {
    // The player's bike: its speed and way before it hit anything.
    let mut ridden = vehicles
        .iter()
        .find(|(_, vehicle, _)| vehicle.driven_by_player() && vehicle.spec.can_wheelie())
        .map(|(_, vehicle, _)| {
            let ahead = direction_vector(vehicle.motion.heading);
            (vehicle.motion.speed(), vehicle.motion.velocity.try_normalize().unwrap_or(ahead))
        });
    let mut crash = |vehicle: &mut Vehicle, impact: f32, sound: Sfx, listener: Vec2| {
        let spilled = vehicle.driven_by_player() && ridden.is_some_and(|(speed, way)| {
            let throws = vehicle.spec.spills_above(false).is_some_and(|above| speed > above);
            if throws {
                spills.write(Spill { speed, way, sound: Sfx::BikeCrash });
                ridden = None;
            }
            throws
        });
        if vehicle.dent(impact) {
            let distance = vehicle.position.distance(listener);
            audio.play_at(sound, distance);
            audio.play_at(Sfx::SmallHit, distance);
            if vehicle.spec.can_wheelie() && vehicle.driven_by_player() && !spilled {
                audio.play(Sfx::BikeCrash);
            }
            let nose = direction_vector(vehicle.motion.heading) * vehicle.half.x;
            effects.write(Effect::Smoke {
                at: vehicle.position + nose,
                z: 12.0,
                size: 6.0,
            });
        }
    };

    for (_, mut vehicle, _) in &mut vehicles {
        let vehicle = &mut *vehicle;
        vehicle.bump_pause = vehicle.bump_pause.saturating_sub(1);
        let old_heading = vehicle.motion.heading;
        let handling = vehicle.spec.handling;
        // Whatever goes down in the sea goes nowhere else.
        if vehicle.held || vehicle.sinking() {
            vehicle.motion.velocity = Vec2::ZERO;
            vehicle.motion.rotation = 0.0;
            continue;
        }
        if vehicle.spec.flies {
            if vehicle.driven_by_player() {
                let hit = flight::fly(vehicle, flight_keys(&doing, &pad), &collision);
                match hit {
                    // It blows up in this very step.
                    Some(hit) if hit.crashes() => vehicle.health = 0.0,
                    Some(hit) if hit.speed > flight::DENTING => {
                        crash(vehicle, hit.speed, Sfx::WallHit, player.position());
                    }
                    _ => {}
                }
            } else {
                flight::settle(vehicle, &collision);
            }
            continue;
        }
        match vehicle.driver {
            Driver::Player => {
                let bike = vehicle.spec.can_wheelie();
                // The down arrow brakes a car but lifts the front of a bike.
                let lift = bike && doing.pressed(Action::Wheelie);
                vehicle.motion.step(handling, held_controls(&doing, &pad, bike));
                pull_up(vehicle, lift);
            }
            // `traffic.rs` has already chosen the motion.
            Driver::Autopilot(pilot) if pilot.wait == 0 => {}
            _ => {
                // Whoever left it has put on the handbrake.
                let parked = Controls {
                    handbrake: true,
                    ..default()
                };
                vehicle.motion.step(handling, parked);
            }
        }
        if vehicle.motion.speed() == 0.0 && vehicle.motion.rotation == 0.0 {
            continue;
        }
        if let Some(impact) = vehicle.advance(&collision, old_heading) {
            crash(vehicle, impact, Sfx::WallHit, player.position());
            if let Driver::Autopilot(pilot) = &mut vehicle.driver {
                pilot.speed = 0.0;
                pilot.wait = 20;
            }
        }
    }

    let mut pairs = vehicles.iter_combinations_mut::<2>();
    while let Some([(_, mut a, _), (_, mut b, _)]) = pairs.fetch_next() {
        if let Some(impact) = bump(&mut a, &mut b, &collision) {
            let by_player = a.driven_by_player() || b.driven_by_player();
            let wanted = crime.wanted;
            let crushed = if crushes(&a, &b, wanted) {
                Some(&mut b)
            } else if crushes(&b, &a, wanted) {
                Some(&mut a)
            } else {
                None
            };
            if let Some(vehicle) = crushed {
                // `damage = 0`; it blows up in this very step.
                vehicle.health = 0.0;
                vehicle.hit_by_player |= by_player;
                let manned = matches!(vehicle.driver, Driver::Autopilot(_));
                if by_player && manned && vehicle.spec.crew.is_some() {
                    crime.police_shot();
                }
                audio.play_at(Sfx::CarHit, vehicle.position.distance(player.position()));
                continue;
            }
            let listener = player.position();
            let players = a.driven_by_player() || b.driven_by_player();
            if !players {
                rammed(&a, &mut b, impact, &crime);
                rammed(&b, &mut a, impact, &crime);
            }
            for vehicle in [&mut *a, &mut *b] {
                vehicle.hit_by_player |= by_player;
                crash(vehicle, impact, Sfx::CarHit, listener);
                let shoves = chasing(vehicle.spec, &crime) && !players;
                if let Driver::Autopilot(pilot) = &mut vehicle.driver {
                    if pilot.wait == 0 && shoves {
                        // The law shoves whatever it is out of the way.
                        if impact > 1.0 && pilot.back == 0 {
                            pilot.speed = 0.0;
                            pilot.back = BACK_AWAY;
                        }
                    } else if pilot.wait == 0 && impact > 1.0 {
                        pilot.speed = 0.0;
                        pilot.wait = 60;
                        if vehicle.spec.crew.is_none() {
                            audio.play_at(Sfx::Horn, vehicle.position.distance(listener));
                        }
                    }
                }
            }
        }
    }

    for (_, mut vehicle, _) in &mut vehicles {
        let still = vehicle.motion.speed() == 0.0 && vehicle.motion.rotation == 0.0;
        if still || vehicle.airborne() {
            continue;
        }
        // As in the original, traffic harms nothing. Who hunts the player does.
        if matches!(vehicle.driver, Driver::Autopilot(_)) && !chasing(vehicle.spec, &crime) {
            continue;
        }
        for index in 0..collision.posts.len() {
            let post = &collision.posts[index];
            if !post.standing || vehicle.gap(post) >= 0.0 {
                continue;
            }
            let velocity = vehicle.motion.velocity;
            let falls = collision.posts[index].strike(velocity.length());
            if !falls {
                let post = &collision.posts[index];
                if !vehicle.stop_at(post, &collision) {
                    continue;
                }
            }
            let by_player = vehicle.driven_by_player();
            struck.write(Struck { post: index, velocity, falls, by_player });
        }
    }

    for (entity, vehicle, mut stepped) in &mut vehicles {
        stepped.set(vehicle.root());
        if driving.active == Some(entity) {
            player.ride(vehicle.position, vehicle.motion.heading, vehicle.motion.velocity);
            driving.speed = vehicle.motion.speed();
            driving.skid = if vehicle.spec.flies {
                0.0
            } else if doing.pressed(Action::Handbrake) && driving.speed > 1.0 {
                1.0
            } else {
                ((vehicle.motion.slide() - 0.25) * 2.0).clamp(0.0, 1.0)
            };
            driving.health = vehicle.health;
        }
    }
    if driving.active.is_none() {
        driving.speed = 0.0;
        driving.skid = 0.0;
    }
}

/// See `VehicleSpec::named`.
pub fn spec_named(name: &str) -> Option<&'static VehicleSpec> {
    VehicleSpec::named(name)
}

/// The jet ski floats here, `object5580jetski` of the town's room.
pub const MOORING: Vec2 = Vec2::new(784.0, 6816.0);
/// Where the jet ski of each town floats, and which way it faces. Torina's
/// lies off the east shore, the open water nearest to home.
pub const MOORINGS: [(City, Vec2, f32); 2] = [
    (City::Seaside, MOORING, 0.0),
    (City::Torina, Vec2::new(-31_376.0, 3504.0), 0.0),
];
/// Left this far from its mooring, out of the player's sight, it comes back.
const ADRIFT: f32 = 1500.0;
/// `z -= 3` a step in the sea.
const SINKING: f32 = 3.0;

/// A car that drives into the sea stops and goes down, as `object16must` and
/// `object21must` do when they touch `sea_par`. Whoever drove it comes up
/// swimming ahead of it. Jet skis only bob on the waves.
#[allow(clippy::too_many_arguments)]
pub fn sink_vehicles(
    mut commands: Commands,
    collision: Res<CollisionWorld>,
    audio: Res<GameAudio>,
    mut driving: ResMut<DrivingState>,
    mut player: ResMut<PlayerState>,
    mut camera: ResMut<CameraRig>,
    mut splashes: MessageWriter<Splash>,
    mut vehicles: Query<(Entity, &mut Vehicle)>,
    mut body: Query<(&mut Stepped, &mut Visibility), With<Player>>,
) {
    let mut rng = rand::thread_rng();
    for (entity, mut vehicle) in &mut vehicles {
        if vehicle.spec.floats {
            vehicle.float.float(&mut rng);
            continue;
        }
        let with_player = driving.active == Some(entity);
        let Some(gone) = vehicle.go_down(&collision, with_player) else {
            continue;
        };
        for _ in 0..3 {
            let off = Vec2::new(rng.gen_range(-20.0..20.0), rng.gen_range(-20.0..20.0));
            splashes.write(Splash(vehicle.position + off));
        }
        if !gone {
            continue;
        }
        audio.play_at(Sfx::HitWater, vehicle.position.distance(player.position()));
        if with_player {
            let heading = vehicle.motion.heading;
            let ahead = vehicle.position + direction_vector(heading) * 60.0;
            let open = collision.in_sea(ahead) && !solid_at(&collision, ahead.x, ahead.y, 5.0);
            player.dive(if open { ahead } else { vehicle.position }, heading);
            if let Ok((mut stepped, mut visibility)) = body.single_mut() {
                stepped.jump(player.root());
                *visibility = Visibility::Inherited;
            }
            camera.yaw = heading;
            driving.active = None;
            driving.active_name = None;
        }
        commands.entity(entity).despawn();
    }
}

/// Put there by the trainer: never moored, and the first to go when there
/// are too many. The number counts them in order.
#[derive(Component)]
pub struct Summoned(pub u64);

/// The homes of a town's jet skis and its helicopter, the jet ski of the room
/// first. Seaside's helicopter and four more jet skis are on the vacation
/// island.
fn homes(city: City) -> Vec<(&'static VehicleSpec, Vec2, f32)> {
    let moorings = MOORINGS.iter().filter(|mooring| mooring.0 == city);
    let pads = HELIPADS.iter().filter(|pad| pad.0 == city);
    let mut homes: Vec<_> = moorings.map(|(_, at, facing)| (&JETSKI, *at, *facing)).collect();
    homes.extend(pads.map(|(_, at, facing)| (&HELICOPTER, *at, *facing)));
    if city == City::Seaside {
        homes.extend(island::BERTHS.map(|(at, facing)| (&JETSKI, at, facing)));
    }
    homes
}

/// Which of the `homes` of its town a vehicle belongs to. The jet ski of the
/// room has none, and belongs to the first.
#[derive(Component)]
pub struct Berth(usize);

/// The jet skis and the town's helicopter go back to where they belong when
/// they have been left far away, and new ones stand there after they have
/// burnt or sunk, once the player is far off. All are there from the start.
#[allow(clippy::type_complexity)]
pub fn moor_vehicles(
    mut commands: Commands,
    mut library: Library,
    cache: Res<ModelCache>,
    player: Res<PlayerState>,
    progress: Res<Progress>,
    mut placed: Local<Option<City>>,
    mut vehicles: Query<(&mut Vehicle, &mut Stepped, Option<&Berth>), Without<Summoned>>,
) {
    let away = |at: Vec2| at.distance(player.position()) > ADRIFT;
    let first = *placed != Some(progress.city);
    *placed = Some(progress.city);
    for (number, (spec, home, facing)) in homes(progress.city).into_iter().enumerate() {
        let mut there = false;
        for (mut vehicle, mut stepped, berth) in &mut vehicles {
            let its_own = berth.map_or(0, |berth| berth.0) == number;
            if !its_own || !vehicle.spec.is(spec) || City::at(vehicle.position) != City::at(home) {
                continue;
            }
            there = true;
            let left = vehicle.driver == Driver::Nobody && vehicle.position.distance(home) > ADRIFT;
            if left && !vehicle.sinking() && away(vehicle.position) && away(home) {
                vehicle.position = home;
                vehicle.motion = CarMotion {
                    heading: facing,
                    ..default()
                };
                vehicle.altitude = 0.0;
                vehicle.flight = Flight::default();
                stepped.jump(vehicle.root());
            }
        }
        // Seaside's room puts its jet ski there at the start; Torina has none.
        let wanted = first || away(home);
        if !there && wanted {
            let paint = rand::thread_rng().gen_range(0..spec.paints);
            let new = spawn_vehicle(&mut commands, &mut library, &cache, spec, home, facing, paint);
            commands.entity(new).insert(Berth(number));
        }
    }
}

/// Push two overlapping vehicles apart. Returns how fast they met.
fn bump(a: &mut Vehicle, b: &mut Vehicle, world: &CollisionWorld) -> Option<f32> {
    // Up there, nothing on the ground reaches a helicopter.
    if a.airborne() || b.airborne() {
        return None;
    }
    if a.position.distance(b.position) > a.half.x + b.half.x {
        return None;
    }
    let reach = a.half.y + b.half.y;
    let (from, to) = a
        .circles()
        .flat_map(|from| b.circles().map(move |to| (from, to)))
        .min_by(|x, y| x.0.distance(x.1).total_cmp(&y.0.distance(y.1)))?;
    let overlap = reach - from.distance(to);
    if overlap <= 0.0 {
        return None;
    }
    let normal = (from - to).normalize_or(Vec2::X);
    let weight = |vehicle: &Vehicle| vehicle.half.x * vehicle.half.y;
    let share = weight(b) / (weight(a) + weight(b));
    for (vehicle, push) in [
        (&mut *a, normal * overlap * share),
        (&mut *b, -normal * overlap * (1.0 - share)),
    ] {
        let heading = vehicle.motion.heading;
        let touching = vehicle.contacts(world, vehicle.position, heading).len();
        let moved = vehicle.position + push;
        if vehicle.contacts(world, moved, heading).len() <= touching {
            vehicle.position = moved;
        }
    }
    let closing = -(a.motion.velocity - b.motion.velocity).dot(normal);
    if closing <= 0.0 {
        return Some(0.0);
    }
    let impulse = normal * closing * 1.2;
    a.motion.velocity += impulse * share;
    b.motion.velocity -= impulse * (1.0 - share);
    Some(closing)
}

/// Whatever stands in the way of the law is thrown aside, and turned around.
fn rammed(ram: &Vehicle, struck: &mut Vehicle, impact: f32, crime: &Crime) {
    let left = matches!(struck.driver, Driver::Nobody);
    if !left || impact < 1.0 || !chasing(ram.spec, crime) || ram.driver == Driver::Nobody {
        return;
    }
    let way = direction_vector(ram.motion.heading);
    struck.motion.velocity += way * impact * 0.9;
    // The end that was hit goes along.
    let side = (ram.position - struck.position).perp_dot(way);
    struck.motion.rotation += if side < 0.0 { 5.0 } else { -5.0 };
}

/// Smoke from wrecked engines, and the end of cars that took too much.
#[allow(clippy::too_many_arguments)]
pub fn burn_and_explode(
    mut commands: Commands,
    mut crime: ResMut<Crime>,
    mut driving: ResMut<DrivingState>,
    mut player: ResMut<PlayerState>,
    collision: Res<CollisionWorld>,
    mut effects: MessageWriter<Effect>,
    mut drivers: MessageWriter<NewPed>,
    vehicles: Query<(Entity, &Vehicle)>,
    mut body: Query<(&mut Stepped, &mut Visibility), With<Player>>,
) {
    let mut rng = rand::thread_rng();
    for (entity, vehicle) in &vehicles {
        let pause = match vehicle.health {
            health if health < 15.0 => 5.0,
            health if health < 30.0 => 8.0,
            _ => continue,
        };
        if rng.gen_range(0.0..pause) < 1.0 {
            let nose = direction_vector(vehicle.motion.heading) * vehicle.half.x * 0.7;
            effects.write(Effect::Smoke {
                at: vehicle.position + nose,
                z: vehicle.altitude + 16.0,
                size: 4.0 + rng.gen_range(0.0..12.0),
            });
        }
        if vehicle.health >= 1.0 {
            continue;
        }
        if driving.active == Some(entity) {
            // Out of the sky one falls, and is hurt again on the ground.
            let aloft = vehicle.altitude >= flight::LANDED;
            if aloft {
                let taken = |at: Vec2| vehicles.iter().any(|(_, other)| other.covers(at, 7.0));
                player.fall(&collision, vehicle.position, vehicle.altitude, vehicle.motion.heading, taken);
            } else {
                let spot = way_out(vehicle, &collision).unwrap_or(vehicle.position);
                player.place(spot, vehicle.motion.heading);
            }
            if let Ok((mut stepped, mut visibility)) = body.single_mut() {
                stepped.jump(player.root());
                *visibility = Visibility::Inherited;
            }
            driving.active = None;
            driving.active_name = None;
            crime.hurt(if aloft { 10.0 } else { 25.0 });
        }
        if matches!(vehicle.driver, Driver::Autopilot(_)) {
            // On the side where the player can see it, if there is room.
            let side = direction_vector(vehicle.motion.heading - 90.0) * (vehicle.half.y + 12.0);
            let here = player.position();
            let spot = [vehicle.position + side, vehicle.position - side]
                .into_iter()
                .filter(|spot| !solid_at(&collision, spot.x, spot.y, 7.0))
                .min_by(|one, other| one.distance(here).total_cmp(&other.distance(here)))
                .or_else(|| way_out(vehicle, &collision))
                .unwrap_or(vehicle.position);
            // Nobody burns in the sea.
            if !collision.in_sea(spot) {
                drivers.write(NewPed::blown_out_of(vehicle, spot, &mut rng));
            }
        }
        effects.write(Effect::Explosion {
            at: vehicle.position,
            z: vehicle.altitude,
            by_player: vehicle.hit_by_player,
            power: 1.0,
        });
        effects.write(Effect::Wreck {
            at: vehicle.position,
            z: vehicle.altitude,
            direction: vehicle.motion.heading,
            half: vehicle.half,
            spec: vehicle.spec,
            paint: vehicle.paint,
            by_player: vehicle.hit_by_player,
        });
        commands.entity(entity).despawn();
    }
}

/// The gun of the player's tank points where the camera looks, at once, as in
/// the original. The army has its own aim, and any other gun points ahead.
pub(crate) fn aim_turrets(
    rig: Res<CameraRig>,
    time: Res<Time<Fixed>>,
    driving: Res<DrivingState>,
    vehicles: Query<&Vehicle>,
    bodies: Query<&Transform, Without<Turret>>,
    parents: Query<&ChildOf>,
    mut turrets: Query<(Entity, &Turret, &mut Transform)>,
) {
    for (entity, turret, mut transform) in &mut turrets {
        let mut turn = Quat::IDENTITY;
        if driving.active == Some(turret.0) {
            let below = parents.iter_ancestors(entity).filter_map(|body| bodies.get(body).ok());
            let body = below.fold(Quat::IDENTITY, |turn, body| body.rotation * turn);
            turn = body.inverse() * Quat::from_rotation_y(rig.yaw.to_radians());
        } else if let Ok(vehicle) = vehicles.get(turret.0) {
            let aim = vehicle.gun.between(time.overstep_fraction());
            turn = Quat::from_rotation_y(aim.to_radians());
        }
        transform.set_if_neq(Transform::from_rotation(turn));
    }
}

/// Lean, squat and dive of the body, the wheels, and who sits on the bike.
#[allow(clippy::type_complexity)]
pub fn tilt_vehicles(
    vehicles: Query<&Vehicle>,
    mut bodies: Query<(&Chassis, &mut Stepped), (Without<Wheel>, Without<Rotor>)>,
    mut wheels: Query<(&Wheel, &mut Stepped), (Without<Chassis>, Without<Rotor>)>,
    mut rotors: Query<(&Rotor, &mut Stepped), (Without<Chassis>, Without<Wheel>)>,
    mut riders: Query<(&Rider, &mut Visibility), (Without<GroundShadow>, Without<RotorBlur>)>,
    mut shadows: Query<(&GroundShadow, &mut Transform, &mut Visibility), (Without<Rider>, Without<RotorBlur>)>,
    mut blurs: Query<(&RotorBlur, &mut Visibility), (Without<Rider>, Without<GroundShadow>)>,
) {
    for (blur, mut visibility) in &mut blurs {
        let fast = vehicles.get(blur.0).is_ok_and(|vehicle| vehicle.flight.spin > BLURRING);
        visibility.set_if_neq(if fast { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (rotor, mut stepped) in &mut rotors {
        let Ok(vehicle) = vehicles.get(rotor.0) else {
            continue;
        };
        let turn = Quat::from_rotation_y(vehicle.flight.rotor.to_radians());
        stepped.set(Transform::from_xyz(0.0, ROTOR_ABOVE_BODY, 0.0).with_rotation(turn));
    }
    for (shadow, mut transform, mut visibility) in &mut shadows {
        let Ok(vehicle) = vehicles.get(shadow.0) else {
            continue;
        };
        transform.translation.y = SHADOW_LIFT - vehicle.altitude;
        visibility.set_if_neq(if vehicle.altitude < SHADOW_BELOW {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (chassis, mut stepped) in &mut bodies {
        let Ok(vehicle) = vehicles.get(chassis.0) else {
            continue;
        };
        stepped.set(body_place(vehicle));
    }
    for (wheel, mut stepped) in &mut wheels {
        let Ok(vehicle) = vehicles.get(wheel.vehicle) else {
            continue;
        };
        let front = wheel.offset[1] < 0.0;
        let turn = match &vehicle.spec.wheels {
            Some(wheels) if front => vehicle.motion.steering * wheels.steer,
            _ => 0.0,
        };
        stepped.set(wheel_at(vehicle, wheel.offset, turn));
    }
    for (rider, mut visibility) in &mut riders {
        let ridden = vehicles
            .get(rider.0)
            .is_ok_and(|vehicle| vehicle.driver != Driver::Nobody);
        visibility.set_if_neq(if ridden {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// Where the body is. A car rolls and pitches about its middle, on its springs.
fn body_place(vehicle: &Vehicle) -> Transform {
    let at = Transform::from_xyz(0.0, vehicle.spec.body_height, 0.0);
    if vehicle.spec.ride.is_some() {
        return bike_lean(vehicle) * at;
    }
    at.with_rotation(body_tilt(vehicle))
}

fn wheel_at(vehicle: &Vehicle, offset: [f32; 3], steering: f32) -> Transform {
    let at = wheel_place(offset, vehicle.motion.wheel_spin, steering);
    match vehicle.spec.ride {
        Some(_) => bike_lean(vehicle) * at,
        None => at,
    }
}

/// A bike, body and wheels in one piece, leans about the ground under its
/// middle; on one wheel it also rises, to turn about that wheel. The original
/// tilts the wheels less than the body, which puts them through the frame.
fn bike_lean(vehicle: &Vehicle) -> Transform {
    let rise = vehicle.wheelie.to_radians().sin() * vehicle.half.x * 0.5;
    Transform::from_xyz(0.0, rise, 0.0).with_rotation(body_tilt(vehicle))
}

fn body_tilt(vehicle: &Vehicle) -> Quat {
    let motion = &vehicle.motion;
    let roll = match &vehicle.spec.ride {
        Some(ride) => -motion.roll * ride.lean,
        None => motion.roll,
    };
    let pitch = motion.pitch + vehicle.wheelie;
    Quat::from_rotation_z(pitch.to_radians()) * Quat::from_rotation_x(roll.to_radians())
}

/// A vehicle that stands somewhere.
#[cfg(test)]
pub fn parked(spec: &'static VehicleSpec, position: Vec2, heading: f32) -> Vehicle {
    static CACHE: std::sync::OnceLock<ModelCache> = std::sync::OnceLock::new();
    Vehicle {
        spec,
        half: half_size(CACHE.get_or_init(crate::modelfmt::load_model_cache), spec),
        roof: roof_height(CACHE.get_or_init(crate::modelfmt::load_model_cache), spec),
        shape: Shape::of(CACHE.get_or_init(crate::modelfmt::load_model_cache), spec),
        motion: CarMotion { heading, ..default() },
        ..tests::test_car(position, Vec2::ZERO)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn hats_and_helmets_sit_on_the_riders_heads() {
        let cache = crate::modelfmt::load_model_cache();
        let corners = |model: &str| -> Vec<Vec3> {
            cache.models[model].verts.iter().map(|vertex| Vec3::from(*vertex)).collect()
        };
        // Everything above the neck of the standing player.
        let head: Vec<Vec3> = corners("body1").into_iter().filter(|at| at.z > 1.9).collect();
        assert!(head.len() > 50);
        for spec in [&CROSSBIKE, &STREET_BIKE, &VESPA, &DELIVERY_VESPA, &JETSKI] {
            let ride = spec.ride.as_ref().unwrap();
            let rider: Vec<Vec3> = (0..4)
                .flat_map(|piece| corners(&format!("{}_{piece}", ride.body)))
                .map(|at| at + Vec3::from(ride.body_offset))
                .collect();
            let ([ahead, up], nose) = ride.head;
            let (sin, cos) = nose.to_radians().sin_cos();
            for at in &head {
                let there = Vec3::new(at.x * cos - at.z * sin + ahead, at.y, at.x * sin + at.z * cos + up);
                let off = rider.iter().map(|corner| corner.distance(there)).fold(9.0, f32::min);
                assert!(off < 0.06, "{}: {off} away from the head", spec.name);
            }
            for part in ["body", "legs", "shoes", "helmet"] {
                assert!(cache.models.contains_key(&format!("fk_{}_{part}", spec.model)));
            }
        }
    }

    pub fn test_car(position: Vec2, velocity: Vec2) -> Vehicle {
        Vehicle {
            spec: &MUSTANG,
            position,
            motion: CarMotion {
                velocity,
                ..default()
            },
            half: Vec2::new(43.0, 17.0),
            roof: 25.0,
            shape: Shape([25.0; Shape::PIECES]),
            health: FULL_HEALTH,
            paint: 0,
            driver: Driver::Nobody,
            passing: false,
            hit_by_player: false,
            destination: None,
            locked: false,
        owned: false,
            wheelie: 0.0,
            held: false,
            gun: Gun::default(),
            bump_pause: 0,
            rider: PedKind::Man(0),
            depth: 0.0,
            float: Swim::default(),
            altitude: 0.0,
            flight: Flight::default(),
        }
    }

    #[test]
    fn tanks_crush_what_they_should() {
        let drive = |spec, driver| Vehicle { spec, driver, ..test_car(Vec2::ZERO, Vec2::ZERO) };
        let lane = Lane::nearest(Vec2::new(5000.0, 5000.0), 0.0);
        let auto = Driver::Autopilot(Autopilot { lane, speed: 5.0, wait: 0, patience: 0, back: 0 });
        let mine = drive(&TANK, Driver::Player);
        let (army, empty) = (drive(&TANK, auto), drive(&TANK, Driver::Nobody));
        let car = drive(&MUSTANG, auto);
        let police = drive(&POLICE_CAR, auto);
        for wanted in 0..=6 {
            assert!(crushes(&mine, &car, wanted) && crushes(&mine, &police, wanted));
            assert!(!crushes(&mine, &army, wanted) && !crushes(&army, &mine, wanted));
            assert!(!crushes(&empty, &car, wanted) && !crushes(&car, &police, wanted));
            assert_eq!(crushes(&army, &car, wanted), wanted >= 5);
            assert!(!crushes(&army, &police, wanted));
            assert!(!crushes(&army, &drive(&MUSTANG, Driver::Player), wanted));
            assert!(!crushes(&army, &Vehicle { locked: true, ..drive(&GOLF, auto) }, wanted));
        }
        // Nothing is crushed twice.
        assert!(!crushes(&mine, &Vehicle { health: 0.0, ..car }, 0));
    }

    /// A room 400 by 100 with a low fence at 200 and a high wall at 300.
    fn fenced() -> (CollisionWorld, Vec2) {
        let corner = Vec2::new(crate::world::INDOORS + 100.0, 0.0);
        let heights = (0..100 * 400)
            .map(|index| match index % 400 {
                200..208 => 20,
                300..308 => 255,
                _ => 0,
            })
            .collect();
        let mut world = CollisionWorld::default();
        world.add_room(crate::world::RoomPlan { corner, width: 400, heights });
        (world, corner)
    }

    #[test]
    fn fast_bikes_throw_their_riders() {
        assert_eq!(STREET_BIKE.spills_above(false), Some(7.0));
        assert_eq!(CROSSBIKE.spills_above(true), Some(7.0));
        assert_eq!(VESPA.spills_above(true), Some(6.0));
        assert_eq!(DELIVERY_VESPA.spills_above(false), Some(7.0));
        assert_eq!(MUSTANG.spills_above(false), None);
    }

    #[test]
    fn the_rider_flies_over_a_fence_but_not_through_a_wall() {
        let (world, corner) = fenced();
        let mut bike = test_car(corner + Vec2::new(180.0, 50.0), Vec2::new(9.0, 0.0));
        (bike.spec, bike.half) = (&STREET_BIKE, Vec2::new(14.0, 5.0));
        let nobody = |_| false;
        let over = landing(&world, &bike, Vec2::X, nobody) - corner;
        assert!(over.x > 208.0 && over.x < 300.0 && over.y == 50.0, "{over}");
        assert!(!blocked_at(&world, over.x + corner.x, over.y, 7.0));
        // A car standing there sends the rider further.
        let taken = |at: Vec2| (at - corner).x < 240.0;
        assert!((landing(&world, &bike, Vec2::X, taken) - corner).x >= 240.0);

        bike.position = corner + Vec2::new(285.0, 50.0);
        let beside = landing(&world, &bike, Vec2::X, nobody) - corner;
        assert!(beside.x < 300.0, "never into the wall: {beside}");
        let spot = beside + corner;
        assert!(!blocked_at(&world, spot.x, spot.y, 7.0));
    }

    #[test]
    fn poles_stop_slow_cars_and_fall_under_fast_ones() {
        let world = CollisionWorld::default();
        let room = "obj_column1\t5000\t5000";
        for heading in (0..360).step_by(30) {
            let way = direction_vector(heading as f32);
            for (speed, falls) in [(2.0, false), (4.9, false), (5.5, true), (14.0, true)] {
                let mut post = crate::street::posts(room).remove(0);
                let mut car = test_car(Vec2::splat(5000.0) - way * 120.0, way * speed);
                car.motion.heading = heading as f32;
                for _ in 0..100 {
                    car.position += car.motion.velocity;
                    if post.standing && car.gap(&post) < 0.0 && !post.strike(car.motion.speed()) {
                        car.stop_at(&post, &world);
                        assert!(car.gap(&post) > -0.01);
                    }
                }
                assert_eq!(post.standing, !falls, "{speed}");
                let passed = (car.position - post.at).dot(way) > 0.0;
                assert_eq!(passed, falls);
                assert_eq!(car.motion.speed() > 1.0, falls);
            }
        }
        // Inside of it, it comes out at the nearest side and can drive off.
        let post = crate::street::posts(room).remove(0);
        let mut car = test_car(Vec2::new(4962.0, 5000.0), Vec2::new(-3.0, 0.0));
        assert!(!car.stop_at(&post, &world));
        assert!(car.gap(&post).abs() < 0.01 && car.motion.velocity.x == -3.0);
    }

    #[test]
    fn parked_cars_do_not_touch_poles() {
        let cache = crate::modelfmt::load_model_cache();
        let room = include_str!("../assets/room399.tsv");
        let posts = crate::street::posts(room);
        for (name, x, y) in room_objects(room) {
            let Some((_, heading)) = PARKING_SPOTS.iter().find(|spot| spot.0 == name) else {
                continue;
            };
            for spec in TRAFFIC_ROSTER {
                let car = Vehicle {
                    spec,
                    half: half_size(&cache, spec),
                    motion: CarMotion { heading: *heading, ..default() },
                    ..test_car(Vec2::new(x, y), Vec2::ZERO)
                };
                for post in &posts {
                    assert!(car.gap(post) > 0.0, "{} at {x}, {y}", spec.name);
                }
            }
        }
    }

    /// The original's draw code for `lDirection = 0` puts a wheel at
    /// `x - dy`, `y - dx`; cars are longer (x) than they are wide (z).
    #[test]
    fn wheels_sit_along_the_car() {
        assert_eq!(
            wheel_position([17.0, -28.0, 7.0]),
            Vec3::new(28.0, 7.0, -17.0)
        );
        for spec in TRAFFIC_ROSTER.into_iter().chain(TORINA_TRAFFIC) {
            for offset in spec.wheels.as_ref().unwrap().offsets {
                let wheel = wheel_position(*offset);
                assert!(wheel.x.abs() > wheel.z.abs(), "{} {wheel}", spec.name);
            }
        }
    }

    #[test]
    fn cars_lean_out_of_a_corner_and_bikes_into_it() {
        let mut car = test_car(Vec2::ZERO, Vec2::ZERO);
        // Turning left while facing east; the right-hand side is +z.
        car.motion.roll = 4.0;
        assert!((body_tilt(&car) * Vec3::Y).z > 0.0);
        car.spec = &STREET_BIKE;
        assert!((body_tilt(&car) * Vec3::Y).z < -0.2);
        car.motion.pitch = 2.0;
        assert!((body_tilt(&car) * Vec3::X).y > 0.0, "power lifts the nose");
    }

    #[test]
    fn the_wheels_of_a_bike_stay_where_they_are_on_its_frame() {
        for spec in [&STREET_BIKE, &CROSSBIKE, &VESPA, &CHOPPER] {
            let mut bike = test_car(Vec2::ZERO, Vec2::ZERO);
            bike.spec = spec;
            let on_frame = |bike: &Vehicle, offset| {
                let frame = body_place(bike).compute_affine();
                frame.inverse() * wheel_at(bike, offset, 0.0).compute_affine()
            };
            let offsets = spec.wheels.as_ref().unwrap().offsets;
            let upright: Vec<_> = offsets.iter().map(|offset| on_frame(&bike, *offset)).collect();
            bike.motion.roll = 5.0;
            bike.motion.pitch = 3.0;
            bike.wheelie = 20.0;
            assert!(body_place(&bike).rotation.angle_between(Quat::IDENTITY) > 0.3);
            for (offset, before) in offsets.iter().zip(upright) {
                let after = on_frame(&bike, *offset);
                assert!(after.abs_diff_eq(before, 1e-3), "{}: {before:?} {after:?}", spec.name);
            }
        }
    }

    #[test]
    fn every_model_and_texture_exists() {
        let cache = crate::modelfmt::load_model_cache();
        let textures = crate::modelfmt::asset_root().join("textures");
        let specs = ALL_VEHICLES.into_iter().chain(FIXED_VEHICLES.map(|fixed| fixed.1));
        for spec in specs {
            let mut models = vec![spec.model.to_string()];
            let mut pictures: Vec<String> = (0..spec.paints).map(|paint| spec.paint(paint)).collect();
            models.extend(spec.second_model.map(String::from));
            if let Some(wheels) = &spec.wheels {
                models.push(wheels.model.to_string());
                pictures.push(wheels.texture.to_string());
            }
            if let Some((model, texture)) = spec.cargo {
                models.push(model.to_string());
                pictures.push(texture.to_string());
            }
            if let Some(ride) = &spec.ride {
                models.push(ride.legs.to_string());
                models.extend((0..4).map(|piece| format!("{}_{piece}", ride.body)));
                let franky = ["body", "legs", "shoes", "helmet"];
                models.extend(franky.map(|part| format!("fk_{}_{part}", ride.pose)));
            }
            for model in models {
                assert!(cache.models.contains_key(&model), "{}: {model}", spec.name);
            }
            for picture in pictures {
                let file = textures.join(format!("{picture}.png"));
                assert!(file.exists(), "{file:?}");
            }
            let half = half_size(&cache, spec);
            assert!(half.x > half.y && half.x < 110.0, "{} {half}", spec.name);
        }
    }

    #[test]
    fn a_crash_passes_speed_on_and_parts_the_cars() {
        let world = CollisionWorld::default();
        let mut a = test_car(Vec2::ZERO, Vec2::new(10.0, 0.0));
        let mut b = test_car(Vec2::new(80.0, 0.0), Vec2::ZERO);
        let impact = bump(&mut a, &mut b, &world).unwrap();
        assert_eq!(impact, 10.0);
        assert!(b.motion.velocity.x > 5.0 && a.motion.velocity.x < 5.0);
        assert!(b.position.x - a.position.x > 85.0);
        assert!(a.dent(impact) && !a.dent(impact), "one dent per crash");
    }

    const GAS: Controls = Controls {
        throttle: true,
        reverse: false,
        handbrake: false,
        steer: 0.0,
    };

    #[test]
    fn cars_drive_into_the_sea_and_sink() {
        let world = crate::world::town_collision();
        // Down the beach south of the town, into the sea at y 9685.
        let mut car = parked(&MUSTANG, Vec2::new(6000.0, 9450.0), 270.0);
        let mut steps = 0;
        while car.go_down(&world, true).is_none() {
            let heading = car.motion.heading;
            car.motion.step(&physics::CAR, GAS);
            car.advance(&world, heading);
            steps += 1;
            assert!(steps < 200, "stuck at {}", car.position);
        }
        assert!(car.position.y > 9685.0 && car.motion.velocity == Vec2::ZERO);
        // 3 a step: gone below -30 with the player in it, else below -20.
        let mut traffic = parked(&MUSTANG, car.position, 270.0);
        let goes = |car: &mut Vehicle, with_player| {
            (1..40).find(|_| car.go_down(&world, with_player) == Some(true)).unwrap()
        };
        assert_eq!(goes(&mut car, true), 10);
        assert_eq!(goes(&mut traffic, false), 7);
        assert!(car.root().translation.y < -30.0);
    }

    #[test]
    fn the_rotor_mast_stands_on_the_roof() {
        // Where the original draws it: 36 above the helicopter's `z`.
        assert_eq!(HELICOPTER.body_height + ROTOR_ABOVE_BODY, 36.0);
        let cache = crate::modelfmt::load_model_cache();
        let body = &cache.models["helif"];
        let rotor = &cache.models["cpad"];
        // `d3d_model_draw(cpad, 0, 0, 5)` at scale 0.8 upright: the foot of
        // its mast, above the body.
        let foot = rotor
            .verts
            .iter()
            .filter(|v| v[0].abs() < 3.0 && v[1].abs() < 3.0)
            .map(|v| (v[2] + 5.0) * 0.8)
            .fold(f32::MAX, f32::min)
            + ROTOR_ABOVE_BODY;
        // The roof right under the mast, drawn 9.2 times as large.
        let roof = body
            .verts
            .iter()
            .filter(|v| v[0].abs() < 1.5 && v[1].abs() < 1.0)
            .map(|v| v[2] * HELICOPTER.scale)
            .fold(f32::MIN, f32::max);
        assert!(foot < roof && roof - foot < 2.0, "foot {foot}, roof {roof}");
    }

    /// The player beside a helicopter that stands on open ground.
    fn helipad() -> (App, Entity) {
        let mut app = App::new();
        let (_, pad, facing) = HELIPADS[0];
        let mut player = PlayerState::default();
        player.place(pad + Vec2::new(0.0, 30.0), facing);
        app.insert_resource(player)
            .insert_resource(crate::world::town_collision())
            .init_resource::<Presses>()
            .init_resource::<Crime>()
            .init_resource::<DrivingState>()
            .init_resource::<CameraRig>()
            .add_message::<Theft>()
            .add_message::<NewPed>()
            .add_systems(Update, enter_and_leave);
        let heli = app.world_mut().spawn(parked(&HELICOPTER, pad, facing)).id();
        let root = Transform::default();
        app.world_mut().spawn((Player, Stepped::new(root), root, Visibility::Inherited));
        (app, heli)
    }

    fn press_enter(app: &mut App) -> Option<Entity> {
        app.world_mut().resource_mut::<Presses>().enter = true;
        app.update();
        app.world().resource::<DrivingState>().active
    }

    #[test]
    fn nobody_gets_out_in_the_air() {
        let (mut app, heli) = helipad();
        assert_eq!(press_enter(&mut app), Some(heli));
        let flight = app.world().get::<Vehicle>(heli).unwrap().flight;
        assert_eq!(flight.lift, flight::LIFT_STEPS, "it lifts off by itself");
        app.world_mut().get_mut::<Vehicle>(heli).unwrap().altitude = 100.0;
        assert_eq!(press_enter(&mut app), Some(heli), "not up there");
        app.world_mut().get_mut::<Vehicle>(heli).unwrap().altitude = 1.0;
        assert_eq!(press_enter(&mut app), None, "landed, one gets out");
    }

    #[test]
    fn whoever_crashes_a_helicopter_falls_out_of_the_sky() {
        let (mut app, heli) = helipad();
        app.add_message::<Effect>().add_systems(Update, burn_and_explode.after(enter_and_leave));
        assert_eq!(press_enter(&mut app), Some(heli));
        {
            let mut vehicle = app.world_mut().get_mut::<Vehicle>(heli).unwrap();
            (vehicle.altitude, vehicle.health) = (150.0, 0.0);
        }
        app.update();
        assert!(app.world().get_entity(heli).is_err(), "it is gone at once");
        let player = app.world().resource::<PlayerState>();
        assert!(player.down() && player.z == 150.0);
        assert_eq!(app.world().resource::<DrivingState>().active, None);
        assert!(app.world().resource::<Crime>().alive());
    }

    #[test]
    fn a_flying_helicopter_touches_nothing_below() {
        let (_, pad, facing) = HELIPADS[0];
        let mut heli = parked(&HELICOPTER, pad, facing);
        let car = parked(&MUSTANG, pad, facing);
        assert!(heli.covers(pad, 0.0) && !heli.airborne());
        heli.altitude = 60.0;
        assert!(heli.airborne() && !heli.covers(pad, 0.0) && !heli.covers(pad, 30.0));
        // Nor is it pushed about by the car below.
        let world = crate::world::town_collision();
        let mut car = car;
        assert_eq!(bump(&mut heli, &mut car, &world), None);
        assert_eq!((heli.position, car.position), (pad, pad));
        heli.altitude = 0.0;
        assert!(bump(&mut heli, &mut car, &world).is_some(), "landed, it is in the way");
    }

    #[test]
    fn a_landed_helicopter_sinks_in_the_sea() {
        let world = crate::world::town_collision();
        let mut heli = parked(&HELICOPTER, MOORING, 0.0);
        heli.altitude = 50.0;
        assert_eq!(heli.go_down(&world, true), None, "it flies over the sea");
        heli.altitude = 0.0;
        assert_eq!(heli.go_down(&world, true), Some(false), "landed, it goes down");
    }

    #[test]
    fn cars_and_helicopters_sink_off_torina() {
        let world = crate::torina::collision();
        let (_, at, _) = MOORINGS[1];
        let mut heli = parked(&HELICOPTER, at, 0.0);
        heli.altitude = 50.0;
        assert_eq!(heli.go_down(&world, true), None);
        heli.altitude = 0.0;
        assert_eq!(heli.go_down(&world, true), Some(false));
        let mut car = parked(&MUSTANG, at, 0.0);
        assert_eq!(car.go_down(&world, false), Some(false));
        assert!(!car.hits(&world, at), "a car can drive into the water");
        let mut ski = parked(&JETSKI, at, 0.0);
        assert_eq!(ski.go_down(&world, true), None, "the jet ski floats");
        assert!(!ski.hits(&world, at));
        // On the street at home nothing sinks.
        let mut parked_car = parked(&MUSTANG, crate::arrival::home().0, 0.0);
        assert_eq!(parked_car.go_down(&world, false), None);
    }

    #[test]
    fn the_helicopter_of_seaside_is_on_the_island_with_four_jet_skis() {
        let seaside = homes(City::Seaside);
        assert_eq!(seaside[0].1, MOORING, "the jet ski of the room comes first");
        let far = |spec: &'static VehicleSpec| {
            let its = seaside.iter().filter(|home| home.0.is(spec));
            its.filter(|home| home.1.distance(crate::island::MIDDLE) < 1100.0).count()
        };
        assert_eq!((far(&HELICOPTER), far(&JETSKI), seaside.len()), (1, 4, 6));
        assert_eq!(homes(City::Torina).len(), 2);
    }

    #[test]
    fn the_jet_ski_floats_and_keeps_to_the_sea() {
        let world = crate::world::town_collision();
        assert!(world.in_sea(MOORING));
        let room = include_str!("../assets/room399.tsv");
        assert!(room_objects(room).any(|(name, x, y)| name == "object5580jetski"
            && Vec2::new(x, y) == MOORING));
        // Full speed at the southern beach and along it.
        for heading in [90.0, 60.0, 120.0] {
            let mut ski = parked(&JETSKI, Vec2::new(6000.0, 9850.0), heading);
            for _ in 0..300 {
                let old = ski.motion.heading;
                ski.motion.step(JETSKI.handling, GAS);
                ski.advance(&world, old);
                assert!(world.in_sea(ski.position), "{heading}: {}", ski.position);
                assert_eq!(ski.go_down(&world, true), None, "it floats");
            }
            assert!(ski.position.y < 9800.0, "{heading}: it got going");
        }
        assert!(!JETSKI.can_wheelie() && JETSKI.spills_above(false).is_none());
        assert!(VESPA.can_wheelie() && !MUSTANG.floats() && JETSKI.floats());
    }

    #[test]
    fn thin_fences_push_back_square_on() {
        let world = crate::world::town_collision();
        // The fence along the railway, hit at an angle.
        let mut car = test_car(Vec2::new(5500.0, 1250.0), Vec2::new(4.0, -10.0));
        car.motion.heading = 68.0;
        let impact = (0..60).find_map(|_| car.advance(&world, 68.0));
        assert!(impact.is_some_and(|impact| impact > 8.0), "{impact:?}");
        assert!(car.motion.velocity.y > 0.0 && car.motion.velocity.x > 0.0);
    }

    #[test]
    fn walls_stop_cars_without_trapping_them() {
        let world = crate::world::town_collision();
        // Straight at the burger shop from the street to the south of it.
        let mut car = test_car(Vec2::new(5856.0, 1650.0), Vec2::ZERO);
        car.motion.heading = 90.0;
        let gas = Controls {
            throttle: true,
            ..default()
        };
        let mut impacts = 0;
        for _ in 0..200 {
            let heading = car.motion.heading;
            car.motion.step(&physics::CAR, gas);
            impacts += car.advance(&world, heading).is_some() as u32;
        }
        assert!(impacts > 0 && car.position.y > 1510.0, "{}", car.position);
        let stuck = car.position;
        for _ in 0..90 {
            let heading = car.motion.heading;
            let back = Controls {
                reverse: true,
                ..default()
            };
            car.motion.step(&physics::CAR, back);
            car.advance(&world, heading);
        }
        assert!(car.position.distance(stuck) > 60.0, "cannot back out");
    }

    #[test]
    fn bonnets_are_lower_than_cabins() {
        let all = TRAFFIC_ROSTER.into_iter().chain(TORINA_TRAFFIC);
        for spec in all.chain([&POLICE_CAR, &CRUISER, &FBI_TRUCK, &TANK, &FATHER_RAM]) {
            let car = parked(spec, Vec2::ZERO, 0.0);
            if !car.has_deck() {
                continue;
            }
            let along = |part: f32| car.top(Vec2::new(car.half.x * part, 0.0));
            assert!(car.shape.0.iter().all(|top| (LOWEST..car.roof + 0.1).contains(top)), "{}", spec.name);
            assert!(car.shape.0.iter().any(|top| *top > car.roof - 4.0), "{}", spec.name);
            if spec.name != TANK.name {
                assert!(along(0.95) < along(0.1), "{}", spec.name);
            }
            // A bullet flies over the bonnet and not through the cabin.
            let nose = Vec2::new(car.half.x * 0.95, 0.0);
            assert!(!car.blocks(nose, along(0.95) + 1.0) && car.blocks(nose, along(0.95) - 1.0));
        }
    }
}
