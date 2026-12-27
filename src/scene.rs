//! What missions and side jobs need to move people, cars and the player about.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::actors::{spawn_actor, Actor, Role};
use crate::achievements::Achievement;
use crate::audio::GameAudio;
use crate::beacons::Beacons;
use crate::clock::Clock;
use crate::crime::Crime;
use crate::dialog::Dialogs;
use crate::hud::Notices;
use crate::library::Library;
use crate::modelfmt::ModelCache;
use crate::npcs::{NewPed, Ped};
use crate::pickups::{self, Goody};
use crate::player::{CameraRig, Player, PlayerState};
use crate::progress::{Progress, SaveGame};
use crate::steps::{Presses, Stepped};
use crate::vehicles::{spawn_vehicle, Driver, DrivingState, Vehicle, VehicleSpec};
use crate::weapons::WeaponState;

#[derive(SystemParam)]
pub struct Scene<'w, 's> {
    pub commands: Commands<'w, 's>,
    library: Library<'w>,
    cache: Res<'w, ModelCache>,
    pub audio: Res<'w, GameAudio>,
    pub beacons: ResMut<'w, Beacons>,
    pub dialogs: ResMut<'w, Dialogs>,
    pub notices: ResMut<'w, Notices>,
    pub crime: ResMut<'w, Crime>,
    pub progress: ResMut<'w, Progress>,
    pub clock: ResMut<'w, Clock>,
    pub weapons: ResMut<'w, WeaponState>,
    pub player: ResMut<'w, PlayerState>,
    pub driving: ResMut<'w, DrivingState>,
    pub camera: ResMut<'w, CameraRig>,
    pub presses: ResMut<'w, Presses>,
    figure: Query<'w, 's, (&'static mut Stepped, &'static mut Visibility), With<Player>>,
    pub vehicles:
        Query<'w, 's, (Entity, &'static mut Vehicle, &'static mut Stepped), Without<Player>>,
    pub actors: Query<'w, 's, &'static mut Actor>,
    pub peds: Query<'w, 's, (Entity, &'static Ped)>,
    arrivals: MessageWriter<'w, NewPed>,
    saves: MessageWriter<'w, SaveGame>,
    pub achieved: MessageWriter<'w, Achievement>,
}

impl Scene<'_, '_> {
    pub fn here(&self) -> Vec2 {
        self.player.position()
    }

    pub fn on_foot(&self) -> bool {
        self.driving.active.is_none() && self.crime.alive()
    }

    /// Slow enough to stop somewhere, as the original demands of drivers.
    pub fn stopped(&self) -> bool {
        self.driving.speed < 3.0
    }

    pub fn drives(&self, vehicle: Entity) -> bool {
        self.driving.active == Some(vehicle)
    }

    pub fn vehicle(&self, entity: Entity) -> Option<&Vehicle> {
        self.vehicles.get(entity).ok().map(|(_, vehicle, _)| vehicle)
    }

    pub fn cast(&mut self, role: Role, at: Vec2, direction: f32) -> Entity {
        spawn_actor(&mut self.commands, &mut self.library, role, at, direction)
    }

    /// The one of the two who is not played.
    pub fn cast_friend(&mut self, at: Vec2, direction: f32) -> Entity {
        self.cast(Role::Friend(self.progress.hero.friend()), at, direction)
    }

    /// A line of the story, which is written for Eric.
    pub fn tell(&mut self, text: &str) {
        let text = self.progress.hero.tell(text);
        self.dialogs.say(text);
    }

    pub fn dismiss(&mut self, entity: Entity) {
        if let Ok(mut entity) = self.commands.get_entity(entity) {
            entity.despawn();
        }
    }

    pub fn new_vehicle(
        &mut self,
        spec: &'static VehicleSpec,
        at: Vec2,
        direction: f32,
        paint: usize,
    ) -> Entity {
        // Whatever traffic left there makes room.
        self.clear_street(at, 70.0);
        let paint = paint % spec.paints();
        spawn_vehicle(
            &mut self.commands,
            &mut self.library,
            &self.cache,
            spec,
            at,
            direction,
            paint,
        )
    }

    pub fn clear_street(&mut self, at: Vec2, radius: f32) {
        for (entity, vehicle, _) in &self.vehicles {
            let near = vehicle.position.distance(at) < radius;
            if vehicle.passing && near && self.driving.active != Some(entity) {
                self.commands.entity(entity).despawn();
            }
        }
    }

    pub fn gangsters(&mut self, spots: &[[f32; 2]]) {
        for spot in spots {
            self.arrivals.write(NewPed::gangster(Vec2::from_array(*spot)));
        }
    }

    pub fn arrive(&mut self, new: NewPed) {
        self.arrivals.write(new);
    }

    pub fn lay_out(&mut self, goody: Goody, at: Vec2) -> Entity {
        pickups::spawn(&mut self.commands, &mut self.library, goody, at, None)
    }

    /// Members of the West Gang who belong to the mission and still stand.
    pub fn gang(&self) -> Vec<Vec2> {
        self.peds
            .iter()
            .filter(|(_, ped)| ped.alive() && ped.on_post())
            .map(|(_, ped)| ped.position)
            .collect()
    }

    pub fn send_gang_away(&mut self) {
        for (entity, ped) in &self.peds {
            if ped.alive() && ped.on_post() {
                self.commands.entity(entity).despawn();
            }
        }
    }

    pub fn nearest(&self, spots: impl IntoIterator<Item = Vec2>) -> Option<Vec2> {
        let here = self.here();
        spots
            .into_iter()
            .min_by(|a, b| a.distance(here).total_cmp(&b.distance(here)))
    }

    /// Put the player somewhere, out of any vehicle.
    pub fn place_player(&mut self, at: Vec2, direction: f32) {
        if let Some(active) = self.driving.active.take() {
            if let Ok((_, mut vehicle, _)) = self.vehicles.get_mut(active) {
                vehicle.driver = Driver::Nobody;
                vehicle.held = false;
            }
        }
        self.driving.active_name = None;
        self.driving.speed = 0.0;
        self.player.place(at, direction);
        self.camera.yaw = direction;
        if let Ok((mut stepped, mut visibility)) = self.figure.single_mut() {
            stepped.jump(self.player.root());
            *visibility = Visibility::Inherited;
        }
    }

    /// Put the player's vehicle on a starting grid.
    pub fn place_vehicle(&mut self, at: Vec2, direction: f32) {
        self.clear_street(at, 130.0);
        let Some(active) = self.driving.active else { return };
        if let Ok((_, mut vehicle, mut stepped)) = self.vehicles.get_mut(active) {
            vehicle.position = at;
            vehicle.motion.velocity = Vec2::ZERO;
            vehicle.motion.rotation = 0.0;
            vehicle.motion.heading = direction;
            stepped.jump(vehicle.root());
            self.player.ride(at, direction, Vec2::ZERO);
            self.camera.yaw = direction;
        }
    }

    pub fn save(&mut self) {
        self.saves.write(SaveGame { slot: None });
    }

    /// "MISSION COMPLETE!", which `triumph.rs` shows and plays.
    pub fn pass(&mut self, reward: u32) {
        self.crime.money += reward;
        self.crime.pardon();
        self.notices.pass(reward);
        self.save();
    }
}
