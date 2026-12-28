//! The original simulates 30 room steps a second. So does the port; what is
//! drawn glides between the last two steps, so it stays smooth at any frame rate.

use bevy::prelude::*;

use crate::controls::{Action, Doing};

/// A transform that is moved in `FixedUpdate` and shown in between steps.
#[derive(Component, Clone)]
#[require(Transform, Visibility)]
pub struct Stepped {
    from: Transform,
    to: Transform,
}

impl Stepped {
    pub fn new(at: Transform) -> Self {
        Self { from: at, to: at }
    }

    /// Glide here during the coming step.
    pub fn set(&mut self, to: Transform) {
        self.to = to;
    }

    /// Appear here at once, without gliding through what lies in between.
    pub fn jump(&mut self, to: Transform) {
        *self = Self::new(to);
    }

    pub fn target(&self) -> &Transform {
        &self.to
    }

    fn between(&self, fraction: f32) -> Transform {
        Transform {
            translation: self.from.translation.lerp(self.to.translation, fraction),
            rotation: self.from.rotation.slerp(self.to.rotation, fraction),
            scale: self.from.scale.lerp(self.to.scale, fraction),
        }
    }
}

pub fn begin_step(mut all: Query<&mut Stepped>) {
    for mut stepped in &mut all {
        stepped.from = stepped.to;
    }
}

pub fn show_steps(time: Res<Time<Fixed>>, mut all: Query<(&Stepped, &mut Transform)>) {
    let fraction = time.overstep_fraction();
    for (stepped, mut transform) in &mut all {
        transform.set_if_neq(stepped.between(fraction));
    }
}

/// Key presses wait here for the next step. A frame can contain no step at all,
/// and `just_pressed` would be over by the time one comes.
#[derive(Resource, Default)]
pub struct Presses {
    pub enter: bool,
    pub jump: bool,
    pub dodge: bool,
    pub fire: bool,
    pub pay: bool,
    pub phone: bool,
    /// Starts and stops a job.
    pub job: bool,
}

pub fn collect_presses(doing: Res<Doing>, mut presses: ResMut<Presses>) {
    presses.enter |= doing.just_pressed(Action::Enter);
    presses.jump |= doing.just_pressed(Action::Jump);
    presses.dodge |= doing.just_pressed(Action::Dodge);
    presses.pay |= doing.just_pressed(Action::Pay);
    presses.phone |= doing.just_pressed(Action::Phone);
    presses.job |= doing.just_pressed(Action::Job);
    presses.fire |= doing.just_pressed(Action::Fire);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motion_glides_but_jumps_do_not() {
        let mut stepped = Stepped::new(Transform::default());
        stepped.set(Transform::from_xyz(10.0, 0.0, 0.0));
        assert_eq!(stepped.between(0.5).translation.x, 5.0);
        stepped.jump(Transform::from_xyz(900.0, 0.0, 0.0));
        assert_eq!(stepped.between(0.5).translation.x, 900.0);
    }
}
