//! The original's car physics (`scrCarStep`) and body tilt.
//!
//! Everything here is in GameMaker room units and runs once per room step, 30
//! times a second: x is east, y is south and directions turn
//! counter-clockwise from east.

use bevy::math::Vec2;

pub const STEPS_PER_SECOND: f32 = 30.0;
const FRICTION: f32 = 0.07;
const ROTATION_DRAG: f32 = 0.2;
const AIR_DRAG: f32 = 1.0;
const ROLLING_RESISTANCE: f32 = 5.0;
const GRIP: f32 = 30.0;

#[derive(Clone, Copy, Debug)]
pub struct Gear {
    /// Speed up to which this gear is used.
    limit: f32,
    /// Engine force, after the original's per-gear divisor.
    force: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Handling {
    mass: f32,
    turn: f32,
    brake: f32,
    reverse: f32,
    gears: [Gear; 5],
    /// Body roll gained per step is speed divided by this.
    roll_divisor: f32,
    max_roll: f32,
    roll_return: f32,
    /// Front wheels: gain per step, return per step, limit.
    steering: [f32; 3],
    /// Highest speed the gears can hold, in pixels per step.
    pub top_speed: f32,
}

impl Handling {
    /// The same, made faster, quicker, handier or better at braking by a mod:
    /// each a multiple of its own. The engine is made strong enough to hold
    /// the multiple of each gear's speed against the drag; acceleration takes
    /// weight off, which leaves the top speed as it is.
    pub fn tuned(&self, tuning: &crate::mods::Tuning) -> Handling {
        let mass = self.mass / tuning.acceleration;
        let resistance =
            |speed: f32| AIR_DRAG * speed * speed + ROLLING_RESISTANCE * speed + FRICTION * (mass - 1.0);
        let mut gears = self.gears;
        for gear in &mut gears {
            let speed = gear.limit.min(self.top_speed);
            gear.force *= resistance(speed * tuning.speed) / resistance(speed);
            gear.limit *= tuning.speed;
        }
        Handling {
            mass,
            turn: self.turn * tuning.turning,
            brake: self.brake * tuning.brakes,
            gears,
            top_speed: self.top_speed * tuning.speed,
            ..*self
        }
    }
}

const CAR_LIMITS: [f32; 5] = [6.0, 11.0, 17.0, 22.0, 27.0];
const VESPA_LIMITS: [f32; 5] = [5.0, 8.0, 12.0, 15.0, 20.0];
const CAR_DIVISORS: [f32; 5] = [2.0, 2.0, 1.7, 1.4, 1.0];
const TANK_DIVISORS: [f32; 5] = [2.2, 2.2, 2.0, 1.7, 1.0];

const fn gears(limits: [f32; 5], force: [f32; 5], divisors: [f32; 5]) -> [Gear; 5] {
    let mut gears = [Gear {
        limit: 0.0,
        force: 0.0,
    }; 5];
    let mut i = 0;
    while i < 5 {
        gears[i] = Gear {
            limit: limits[i],
            force: force[i] / divisors[i],
        };
        i += 1;
    }
    gears
}

const fn car(force: [f32; 5], turn_divisor: f32, top_speed: f32) -> Handling {
    Handling {
        mass: 800.0,
        turn: 2.5 / turn_divisor,
        brake: 900.0,
        reverse: force[0] / 3.0,
        gears: gears(CAR_LIMITS, force, CAR_DIVISORS),
        roll_divisor: 10.0,
        max_roll: 4.0,
        roll_return: 0.2,
        steering: [0.8, 0.8, 10.0],
        top_speed,
    }
}

const fn bike(limits: [f32; 5], force: [f32; 5], steering: [f32; 3], top_speed: f32) -> Handling {
    Handling {
        mass: 500.0,
        turn: 3.8 / 4.0,
        brake: 1275.0,
        max_roll: 7.0,
        roll_return: 0.4,
        gears: gears(limits, force, CAR_DIVISORS),
        steering,
        ..car(force, 4.0, top_speed)
    }
}

const fn heavy(turn_divisor: f32, top_speed: f32) -> Handling {
    Handling {
        roll_divisor: 8.0,
        steering: [1.0, 0.6, 8.0],
        ..car([400.0, 410.0, 450.0, 500.0, 520.0], turn_divisor, top_speed)
    }
}

const STANDARD: [f32; 5] = [450.0, 500.0, 600.0, 700.0, 800.0];

pub const CAR: Handling = car(STANDARD, 4.0, 14.9);
pub const SMART: Handling = car(STANDARD, 3.0, 14.9);
pub const LOWRIDER: Handling = car([560.0, 600.0, 640.0, 680.0, 700.0], 3.4, 15.6);
pub const STREET_BIKE: Handling = bike(
    CAR_LIMITS,
    [450.0, 500.0, 600.0, 650.0, 700.0],
    [0.4, 0.4, 8.0],
    15.5,
);
pub const CROSS_BIKE: Handling = bike(
    CAR_LIMITS,
    [450.0, 600.0, 600.0, 600.0, 700.0],
    [0.4, 0.4, 8.0],
    15.5,
);
pub const VESPA: Handling = bike(
    VESPA_LIMITS,
    [320.0, 310.0, 320.0, 320.0, 320.0],
    [0.8, 0.8, 12.0],
    10.1,
);
/// `object5581jetski`: the gears of a car with nearly twice its weight behind
/// them, which friction holds back more, and `lTurnRate = 2`.
pub const JETSKI: Handling = Handling {
    mass: 1400.0,
    turn: 2.0 / 4.0,
    ..car(STANDARD, 4.0, 10.15)
};
pub const VAN: Handling = heavy(6.0, 10.0);
pub const FIRE_TRUCK: Handling = heavy(4.0, 10.0);
/// Crimelife 2's forklift, slow and quick to turn.
pub const FORKLIFT: Handling = car([300.0, 320.0, 340.0, 360.0, 380.0], 2.5, 7.0);
pub const TANK: Handling = Handling {
    turn: 2.5 / 5.0,
    gears: gears(
        CAR_LIMITS,
        [400.0, 410.0, 450.0, 500.0, 520.0],
        TANK_DIVISORS,
    ),
    steering: [4.0, 4.0, 8.0],
    ..heavy(5.0, 9.2)
};

#[derive(Clone, Copy, Default, Debug)]
pub struct Controls {
    pub throttle: bool,
    pub reverse: bool,
    pub handbrake: bool,
    /// 1 steers left (counter-clockwise), -1 right.
    pub steer: f32,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct CarMotion {
    /// Direction the body points, `lDirection`.
    pub heading: f32,
    /// Where it actually goes; sliding makes the two differ.
    pub velocity: Vec2,
    /// Turning speed, `lRotate`.
    pub rotation: f32,
    /// `y_rot`: the body leans out of a corner.
    pub roll: f32,
    /// `x_rot`: nose up under power, down under braking.
    pub pitch: f32,
    /// `dir_speed`: front wheels.
    pub steering: f32,
    /// `w1_x_rot`
    pub wheel_spin: f32,
}

pub fn direction_vector(degrees: f32) -> Vec2 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    Vec2::new(cos, -sin)
}

pub fn vector_direction(vector: Vec2) -> f32 {
    (-vector.y).atan2(vector.x).to_degrees().rem_euclid(360.0)
}

/// Shortest turn from one direction to another, -180 to 180.
pub fn turn_between(from: f32, to: f32) -> f32 {
    (to - from + 180.0).rem_euclid(360.0) - 180.0
}

fn towards_zero(value: f32, amount: f32) -> f32 {
    value.signum() * (value.abs() - amount).max(0.0)
}

impl CarMotion {
    pub fn speed(&self) -> f32 {
        self.velocity.length()
    }

    /// Speed along the body; negative while rolling backwards.
    pub fn forward_speed(&self) -> f32 {
        self.velocity.dot(direction_vector(self.heading))
    }

    /// How far the car is sliding sideways, 0 to 1.
    pub fn slide(&self) -> f32 {
        if self.speed() < 1.0 {
            return 0.0;
        }
        direction_vector(self.heading)
            .perp_dot(self.velocity.normalize())
            .abs()
    }

    pub fn step(&mut self, handling: &Handling, controls: Controls) {
        self.velocity = self.velocity.normalize_or_zero() * (self.speed() - FRICTION).max(0.0);
        let speed = self.speed();
        let motion_direction = if speed > 0.0 {
            vector_direction(self.velocity)
        } else {
            self.heading
        };

        // Turning needs speed, and is mirrored while reversing.
        let mut turn = controls.steer * handling.turn * (speed / 8.0).min(1.0);
        let gear = handling
            .gears
            .iter()
            .find(|gear| speed < gear.limit)
            .unwrap_or(&handling.gears[4]);
        let mut engine = 0.0;
        if controls.throttle {
            engine += gear.force;
        }
        if controls.reverse {
            engine -= handling.reverse;
        }
        if engine < 0.0 && turn_between(self.heading, motion_direction).abs() > 90.0 {
            turn = -turn;
        }
        self.rotation += turn;
        self.rotation = towards_zero(
            self.rotation,
            self.rotation.abs() * ROTATION_DRAG + FRICTION,
        );
        self.heading = (self.heading + self.rotation).rem_euclid(360.0);

        let brake = if controls.handbrake {
            handling.brake * 2.0
        } else {
            0.0
        };
        // The original's brake only cancels engine force, which leaves the car
        // coasting. It really slows down below, as the skid sound suggests.
        let traction = towards_zero(engine + FRICTION, brake);
        let resistance = AIR_DRAG * speed * speed + ROLLING_RESISTANCE * speed;
        let force = direction_vector(self.heading) * traction
            - direction_vector(motion_direction) * resistance;
        self.velocity += force / handling.mass;
        if controls.handbrake {
            let slowed = (self.speed() - handling.brake / handling.mass / 3.0).max(0.0);
            self.velocity = self.velocity.normalize_or_zero() * slowed;
        }

        // Tyres pull the motion back in line with the body.
        let speed = self.speed();
        if speed > 0.0 {
            let slip = turn_between(vector_direction(self.velocity), self.heading);
            if slip != 0.0 {
                let grip = speed * slip.abs().to_radians().sin() * GRIP / handling.mass;
                self.velocity += direction_vector(self.heading + 90.0 * slip.signum()) * grip;
            }
        }
        self.tilt(handling, controls);
    }

    fn tilt(&mut self, handling: &Handling, controls: Controls) {
        let speed = self.speed();
        self.roll = (self.roll + controls.steer * speed / handling.roll_divisor)
            .clamp(-handling.max_roll, handling.max_roll);
        self.roll = towards_zero(self.roll, handling.roll_return);

        let power = controls.throttle as i32 as f32 - controls.reverse as i32 as f32;
        let brake_dive = if controls.handbrake { speed / 3.0 } else { 0.0 };
        self.pitch = (self.pitch + power * speed / 3.0 - brake_dive).clamp(-2.0, 2.0);
        self.pitch = towards_zero(self.pitch, 0.4);

        let [gain, centre, limit] = handling.steering;
        self.steering = if controls.steer == 0.0 {
            towards_zero(self.steering, centre)
        } else {
            (self.steering + controls.steer * gain).clamp(-limit, limit)
        };
        self.wheel_spin = (self.wheel_spin - 6.0 * self.forward_speed()).rem_euclid(360.0);
    }

    /// Motion of a car that drives itself: it goes exactly where it points.
    pub fn cruise(&mut self, heading: f32, speed: f32) {
        let turn = turn_between(self.heading, heading);
        self.heading = heading.rem_euclid(360.0);
        self.velocity = direction_vector(heading) * speed;
        self.rotation = 0.0;
        self.roll += ((turn * speed / 18.0).clamp(-4.0, 4.0) - self.roll) * 0.2;
        self.pitch = towards_zero(self.pitch, 0.4);
        self.steering += ((turn * 1.5).clamp(-8.0, 8.0) - self.steering) * 0.4;
        self.wheel_spin = (self.wheel_spin - 6.0 * speed).rem_euclid(360.0);
    }

    /// `move_bounce_solid` and the speed loss the original adds to it.
    pub fn bounce(&mut self, normal: Vec2) {
        let before = self.velocity;
        if before.dot(normal) < 0.0 {
            self.velocity = before - normal * 2.0 * before.dot(normal);
        }
        let change = turn_between(vector_direction(before), vector_direction(self.velocity)).abs();
        self.velocity *= 1.0 - (change / 180.0).min(0.8);
        self.velocity += self.velocity.normalize_or_zero() * FRICTION * 2.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAS: Controls = Controls {
        throttle: true,
        reverse: false,
        handbrake: false,
        steer: 0.0,
    };

    fn drive(handling: &Handling, controls: Controls, steps: usize) -> CarMotion {
        let mut car = CarMotion::default();
        for _ in 0..steps {
            car.step(handling, controls);
        }
        car
    }

    #[test]
    fn top_speeds_match_the_original() {
        for (name, handling) in [
            ("car", CAR),
            ("smart", SMART),
            ("lowrider", LOWRIDER),
            ("street bike", STREET_BIKE),
            ("cross bike", CROSS_BIKE),
            ("vespa", VESPA),
            ("van", VAN),
            ("fire truck", FIRE_TRUCK),
            ("tank", TANK),
            ("jet ski", JETSKI),
        ] {
            let speed = drive(&handling, GAS, 1500).speed();
            let expected = handling.top_speed;
            assert!((speed - expected).abs() < 0.2, "{name}: {speed}, not {expected}");
        }
    }

    #[test]
    fn cars_lean_out_of_corners_and_squat_under_power() {
        let left = Controls { steer: 1.0, ..GAS };
        let car = drive(&CAR, left, 60);
        assert!(car.roll > 3.5 && car.pitch > 1.0 && car.steering == 10.0);
        let right = Controls { steer: -1.0, ..GAS };
        assert!(drive(&CAR, right, 60).roll < -3.5);
        let mut coasting = car;
        for _ in 0..120 {
            coasting.step(&CAR, Controls::default());
        }
        assert_eq!((coasting.roll, coasting.pitch), (0.0, 0.0));
    }

    #[test]
    fn a_parked_car_cannot_turn_and_slides_when_thrown_into_a_corner() {
        let parked = drive(&CAR, Controls { steer: 1.0, ..Controls::default() }, 60);
        assert_eq!(parked.heading, 0.0);
        let mut car = drive(&CAR, GAS, 400);
        for _ in 0..15 {
            car.step(&CAR, Controls { steer: 1.0, ..GAS });
        }
        assert!(car.slide() > 0.1);
    }

    #[test]
    fn reversing_steers_the_right_way_round() {
        let back = Controls {
            reverse: true,
            steer: 1.0,
            ..Controls::default()
        };
        let car = drive(&CAR, back, 60);
        assert!(car.forward_speed() < -1.0);
        assert!(turn_between(0.0, car.heading) < 0.0);
    }

    #[test]
    fn the_handbrake_stops_the_car() {
        let mut car = drive(&CAR, GAS, 600);
        let mut steps = 0;
        while car.speed() > 0.0 && steps < 200 {
            car.step(&CAR, Controls { handbrake: true, ..Controls::default() });
            steps += 1;
        }
        assert!(steps < 60, "took {steps} steps");
    }

    #[test]
    fn head_on_crashes_cost_more_speed_than_scrapes() {
        let mut head_on = CarMotion { velocity: Vec2::new(10.0, 0.0), ..Default::default() };
        head_on.bounce(Vec2::NEG_X);
        assert!(head_on.velocity.x < 0.0 && head_on.speed() < 2.5);
        let mut scrape = CarMotion { velocity: Vec2::new(10.0, 1.0), ..Default::default() };
        scrape.bounce(Vec2::NEG_Y);
        assert!(scrape.speed() > 9.0 && scrape.velocity.y < 0.0);
    }
}
