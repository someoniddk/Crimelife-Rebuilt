//! Inside Devit City: Crimelife 2's own house and the second one, the museum
//! and the bowling alley. `tools/crimelife2/make_rooms.py` has taken them out of
//! the original; they lie among the rooms of `interiors.rs`, far east of both
//! towns, and the town stands still while one is inside.

use bevy::prelude::*;

use crate::actors::{roam, spawn_actor, Role};
use crate::audio::{GameAudio, Sfx};
use crate::beacons::{Beacons, Glow};
use crate::bowling::Bowling;
use crate::clock::Clock;
use crate::crime::{Crime, FULL_HEALTH};
use crate::devit::{Door, Drawing};
use crate::dialog::{Dialogs, Question};
use crate::hud::Notices;
use crate::interiors::{change_clothes, corner, Place, DEVIT_ROOMS};
use crate::library::Library;
use crate::menu::MainMenu;
use crate::modelfmt::{asset_root, build_mesh, gm_to_bevy};
use crate::physics::vector_direction;
use crate::player::{blocked_at, CameraRig, Player, PlayerState};
use crate::progress::{Progress, SaveGame};
use crate::steps::Stepped;
use crate::textures::Tiles;
use crate::vehicles::DrivingState;
use crate::weapons::WeaponState;
use crate::world::{CollisionWorld, RoomPlan, INDOORS};

/// The rooms one walks into, in the order of their numbers in `Place`. The
/// bowling lane comes last; nobody walks there.
pub const HALLS: [&str; 5] = ["home", "house2", "museum", "bowling", "lane"];
pub const LANE: usize = 4;
/// What a game of bowling costs: `bowlplay`.
pub const BOWLING_PRICE: u32 = 50;
/// A white picture, for what is drawn in a colour alone.
const PLAIN: &str = "cl2_plain";
/// How close one has to be to be offered what a marker is for.
const NEAR: f32 = 60.0;

/// A room, in the coordinates of the world.
#[derive(Clone, Debug, Default)]
pub struct Hall {
    pub size: Vec2,
    pub start: Vec2,
    pub exit: Vec2,
    pub wardrobe: Option<Vec2>,
    /// The first bed is where one saves.
    pub bed: Option<Vec2>,
    pub bowl: Option<Vec2>,
    /// Who is there, and whether a woman.
    pub people: Vec<(Vec2, bool)>,
    pub pins: Vec<Vec2>,
    pub ball: Option<Vec2>,
    pub view: Option<Vec2>,
    /// What stands in the way: corners and height.
    pub solids: Vec<(Vec2, Vec2, f32)>,
    /// A room without a ceiling shows the colour of the room above its walls:
    /// how high, and the colour.
    pub cover: Option<(f32, [u8; 3])>,
}

impl Hall {
    /// Reads `<name>.tsv`, moving everything to `corner`.
    pub fn parse(text: &str, corner: Vec2) -> Option<Self> {
        let mut hall = Self::default();
        for line in text.lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<&str> = line.split('\t').collect();
            let number = |index: usize| fields.get(index)?.parse::<f32>().ok();
            let spot = |index: usize| Some(corner + Vec2::new(number(index)?, number(index + 1)?));
            match fields[0] {
                "size" => hall.size = Vec2::new(number(1)?, number(2)?),
                "solid" | "post" => hall.solids.push((spot(1)?, spot(3)?, number(5)?)),
                "start" => hall.start = spot(1)?,
                "exit" => hall.exit = spot(1)?,
                "wardrobe" => hall.wardrobe = Some(spot(1)?),
                "bed" => hall.bed = hall.bed.or(spot(1)),
                "bowl" => hall.bowl = Some(spot(1)?),
                "person" => hall.people.push((spot(2)?, fields.get(1) == Some(&"woman"))),
                "pin" => hall.pins.push(spot(1)?),
                "ball" => hall.ball = Some(spot(1)?),
                "view" => hall.view = Some(spot(1)?),
                "cover" => {
                    let [_, b, g, r] = u32::from_str_radix(fields.get(2)?, 16).ok()?.to_be_bytes();
                    hall.cover = Some((number(1)?, [r, g, b]));
                }
                _ => {}
            }
        }
        (hall.size.min_element() > 0.0).then_some(hall)
    }

    /// One height for each pixel of the room, as `world.rs` keeps them.
    pub fn plan(&self, corner: Vec2) -> RoomPlan {
        let (width, height) = (self.size.x as usize, self.size.y as usize);
        let mut heights = vec![0u8; width * height];
        for (low, high, tall) in &self.solids {
            let (low, high) = ((*low - corner).floor(), (*high - corner).ceil());
            let tall = tall.clamp(1.0, 255.0) as u8;
            for y in low.y.max(0.0) as usize..(high.y.max(0.0) as usize).min(height) {
                for x in low.x.max(0.0) as usize..(high.x.max(0.0) as usize).min(width) {
                    let cell = &mut heights[y * width + x];
                    *cell = (*cell).max(tall);
                }
            }
        }
        RoomPlan { corner, width: width as u32, heights }
    }

    /// Markers of the original stand against walls and on furniture, where one
    /// cannot quite reach them: each moves to the nearest spot that can be
    /// walked to from the door. One saves beside the bed.
    pub fn settle(&mut self, world: &CollisionWorld) {
        let step = 4.0;
        let free = |at: Vec2| !blocked_at(world, at.x, at.y, 7.0);
        let mut seen = std::collections::HashSet::from([IVec2::ZERO]);
        let mut open = vec![IVec2::ZERO];
        let mut reachable = Vec::new();
        while let Some(cell) = open.pop() {
            reachable.push(self.start + cell.as_vec2() * step);
            for way in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                let next = cell + way;
                let at = self.start + next.as_vec2() * step;
                if at.distance(self.start) < self.size.length() && free(at) && seen.insert(next) {
                    open.push(next);
                }
            }
        }
        let nearest = |marker: Vec2| {
            reachable.iter().copied().min_by(|a, b| a.distance(marker).total_cmp(&b.distance(marker)))
        };
        for marker in [&mut self.bed, &mut self.wardrobe, &mut self.bowl] {
            *marker = marker.and_then(nearest);
        }
        self.exit = nearest(self.exit).unwrap_or(self.exit);
        // One comes in beside the way out, not on it, or it would not work
        // until one has left it once.
        let away = (self.start - self.exit).normalize_or(Vec2::Y);
        if let Some(start) = (13..20)
            .map(|step| self.exit + away * step as f32 * 2.0)
            .find(|at| reachable.iter().any(|spot| spot.distance(*at) < 3.0))
        {
            self.start = start;
        }
    }

    /// The way one faces when coming in: away from the way out.
    fn facing(&self) -> f32 {
        vector_direction(self.start - self.exit)
    }
}

/// The rooms of Devit City and the doors into them.
#[derive(Resource, Default)]
pub struct Buildings {
    pub halls: Vec<Hall>,
    doors: Vec<(usize, Door)>,
}

impl Buildings {
    pub fn hall(&self, room: usize) -> Option<&Hall> {
        self.halls.get(room.checked_sub(DEVIT_ROOMS)?)
    }
}

/// Where one comes out of a door: where its marker puts them, or, if something
/// stands there, a little further on or to the side.
pub fn outside(world: &CollisionWorld, door: &Door) -> Vec2 {
    let ahead = door.out.normalize_or(Vec2::Y);
    let side = ahead.perp();
    [1.0, 1.5, 2.0]
        .into_iter()
        .flat_map(|far| [0.0, 16.0, -16.0, 32.0, -32.0].map(|aside| (far, aside)))
        .map(|(far, aside)| door.at + door.out * far + side * aside)
        .find(|at| !blocked_at(world, at.x, at.y, 7.0))
        .unwrap_or(door.at + door.out)
}

/// Reads and builds the rooms; once, together with the town.
pub fn open(
    commands: &mut Commands,
    library: &mut Library,
    tiles: &mut Tiles,
    world: &mut CollisionWorld,
    doors: &[Door],
) -> Buildings {
    let mut buildings = Buildings::default();
    for (number, name) in HALLS.iter().enumerate() {
        let at = corner(DEVIT_ROOMS + number);
        let folder = asset_root().join("devit/rooms");
        let drawing = std::fs::read(folder.join(format!("{name}.bin")))
            .ok()
            .and_then(|data| Drawing::parse(&data));
        let hall = std::fs::read_to_string(folder.join(format!("{name}.tsv")))
            .ok()
            .and_then(|text| Hall::parse(&text, at));
        let (Some(drawing), Some(hall)) = (drawing, hall) else {
            error!("cannot load the room {name} from {}", folder.display());
            buildings.halls.push(Hall::default());
            continue;
        };
        drawing.build(commands, library, tiles, at);
        if let Some((height, colour)) = hall.cover {
            let corners = [Vec2::ZERO, Vec2::new(hall.size.x, 0.0), hall.size, Vec2::new(0.0, hall.size.y)];
            let positions = corners.map(|c| gm_to_bevy([c.x, c.y, 0.0]).to_array()).to_vec();
            // Seen from below.
            let mesh = build_mesh(positions, vec![[0.0, 0.0]; 4], vec![0, 1, 2, 0, 2, 3]);
            commands.spawn((
                Mesh3d(library.meshes.add(mesh)),
                MeshMaterial3d(library.coloured(PLAIN, colour)),
                Transform::from_translation(gm_to_bevy([at.x, at.y, height])),
            ));
        }
        world.add_room(hall.plan(at));
        let mut hall = hall;
        if number != LANE {
            hall.settle(world);
        }
        for (look, (at, woman)) in hall.people.iter().enumerate() {
            let role = if *woman { Role::Lady(look) } else { Role::Guest(look) };
            let person = spawn_actor(commands, library, role, *at, 270.0);
            roam(commands, person, *at, 40.0);
        }
        buildings.halls.push(hall);
    }
    for door in doors {
        match HALLS.iter().position(|name| *name == door.room) {
            Some(number) => buildings.doors.push((DEVIT_ROOMS + number, door.clone())),
            None => warn!("a door leads to the unknown room {}", door.room),
        }
    }
    buildings
}

/// Run condition: the game is played in Devit City.
pub fn in_devit(progress: Res<Progress>) -> bool {
    progress.city == crate::cities::City::Devit
}

/// Walking in and out, saving, changing clothes, and the way to the lane.
#[allow(clippy::too_many_arguments)]
pub fn visit(
    buildings: Option<Res<Buildings>>,
    mut place: ResMut<Place>,
    (world, driving, audio): (Res<CollisionWorld>, Res<DrivingState>, Res<GameAudio>),
    (mut beacons, mut dialogs, mut notices): (ResMut<Beacons>, ResMut<Dialogs>, ResMut<Notices>),
    (mut menu, mut clock, mut crime): (ResMut<MainMenu>, ResMut<Clock>, ResMut<Crime>),
    (mut player, mut camera, mut weapons): (ResMut<PlayerState>, ResMut<CameraRig>, ResMut<WeaponState>),
    (progress, mut bowling): (Res<Progress>, ResMut<Bowling>),
    mut saves: MessageWriter<SaveGame>,
    mut figure: Query<&mut Stepped, With<Player>>,
) {
    place.fade = (place.fade - 0.08).max(0.0);
    let Some(buildings) = buildings else { return };
    let Ok(mut figure) = figure.single_mut() else { return };
    if bowling.playing() {
        return;
    }
    let mut go = |player: &mut PlayerState, to: Vec2, facing: f32| {
        player.place(to, facing);
        figure.jump(player.root());
        camera.yaw = facing;
        camera.pitch = -10.0;
        audio.play(Sfx::Door);
    };

    if let Some(room) = place.inside() {
        let Some(hall) = buildings.hall(room) else { return };
        // Waking up in hospital also ends a visit.
        if player.x < INDOORS {
            place.forget();
            return;
        }
        if beacons.entered(hall.exit, Glow::Indoors) {
            if let Some((back, facing)) = place.leave() {
                go(&mut player, back, facing);
            }
            return;
        }
        let here = player.position();
        if let Some(bed) = hall.bed {
            if here.distance(bed) < NEAR {
                notices.offer = "SAVE THE GAME".into();
            }
            if beacons.entered(bed, Glow::Indoors) {
                dialogs.ask(Question::Save, "Save your progress?\nSix hours will pass.");
            }
        }
        if let Some(wardrobe) = hall.wardrobe {
            if here.distance(wardrobe) < NEAR {
                notices.offer = "WARDROBE".into();
            }
            if beacons.entered(wardrobe, Glow::Indoors) {
                dialogs.ask(Question::Dress, "Change your clothes?");
            }
        }
        if let Some(bowl) = hall.bowl {
            if here.distance(bowl) < NEAR {
                notices.offer = format!("BOWLING, ${BOWLING_PRICE}");
            }
            if beacons.entered(bowl, Glow::Indoors) {
                dialogs.ask(Question::Bowl, format!("PLAY BOWLING FOR ${BOWLING_PRICE}?"));
            }
        }
        if dialogs.answer(Question::Save) == Some(true) {
            menu.choose_slot();
        }
        if let Some(slot) = menu.chosen_slot() {
            clock.skip_hours(6);
            crime.health = FULL_HEALTH;
            saves.write(SaveGame { slot: Some(slot) });
        }
        if dialogs.answer(Question::Dress) == Some(true) {
            change_clothes(&world, &progress, &mut player, &mut camera, &mut dialogs);
        }
        if dialogs.answer(Question::Bowl) == Some(true) {
            if crime.money < BOWLING_PRICE {
                dialogs.say("Not enough money.");
            } else if let Some(lane) = buildings.halls.get(LANE) {
                crime.money -= BOWLING_PRICE;
                audio.play(Sfx::Money);
                bowling.start(lane);
            }
        }
        return;
    }

    let on_foot = driving.active.is_none() && crime.alive() && !player.down();
    for (room, door) in &buildings.doors {
        if !on_foot {
            beacons.show(door.at, Glow::Yellow);
            continue;
        }
        if player.position().distance(door.at) < 70.0 {
            notices.offer = match door.room.as_str() {
                "home" => "YOUR HOUSE",
                "house2" => "YOUR OTHER HOUSE",
                "museum" => "MUSEUM",
                "bowling" => "BOWLING",
                _ => "",
            }
            .into();
        }
        let Some(hall) = buildings.hall(*room) else { continue };
        if beacons.entered(door.at, Glow::Yellow) && hall.size != Vec2::ZERO {
            weapons.put_away();
            place.enter(*room, outside(&world, door), vector_direction(door.out));
            go(&mut player, hall.start, hall.facing());
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devit::Town;

    fn halls() -> Vec<Hall> {
        HALLS
            .iter()
            .enumerate()
            .map(|(number, name)| {
                let path = asset_root().join(format!("devit/rooms/{name}.tsv"));
                let text = std::fs::read_to_string(&path).expect("a room of Devit City");
                Hall::parse(&text, corner(DEVIT_ROOMS + number)).expect(name)
            })
            .collect()
    }

    #[test]
    fn every_room_is_there_and_has_a_way_out() {
        let halls = halls();
        for (name, hall) in HALLS.iter().zip(&halls) {
            let data = std::fs::read(asset_root().join(format!("devit/rooms/{name}.bin"))).unwrap();
            let drawing = Drawing::parse(&data).expect(name);
            for texture in drawing.textures() {
                let path = asset_root().join(format!("textures/{texture}.png"));
                assert!(path.is_file(), "{name}: {texture}");
            }
            if *name != "lane" {
                assert!(hall.start.distance(hall.exit) < 40.0, "{name}");
            }
        }
        assert!(halls[0].bed.is_some() && halls[0].wardrobe.is_some());
        assert!(halls[1].bed.is_some() && halls[1].wardrobe.is_some());
        assert!(halls[3].bowl.is_some() && halls[3].people.len() == 4);
        assert_eq!(halls[LANE].pins.len(), 9);
        assert!(halls[LANE].ball.is_some() && halls[LANE].view.is_some());
        // Nothing of one room reaches into the next.
        for (number, hall) in halls.iter().enumerate() {
            let next = corner(DEVIT_ROOMS + number + 1);
            assert!(corner(DEVIT_ROOMS + number).x + hall.size.x < next.x);
        }
    }

    #[test]
    fn each_door_leads_in_and_out_again() {
        let mut halls = halls();
        let mut world = CollisionWorld::default();
        for (number, hall) in halls.iter().enumerate() {
            world.add_room(hall.plan(corner(DEVIT_ROOMS + number)));
        }
        for hall in &mut halls[..LANE] {
            let before = [hall.bed, hall.wardrobe, hall.bowl, Some(hall.exit)];
            hall.settle(&world);
            let after = [hall.bed, hall.wardrobe, hall.bowl, Some(hall.exit)];
            for (before, after) in before.into_iter().zip(after) {
                assert_eq!(before.is_some(), after.is_some());
                if let (Some(before), Some(after)) = (before, after) {
                    assert!(before.distance(after) < 30.0, "{before} moved to {after}");
                    assert!(!blocked_at(&world, after.x, after.y, 7.0));
                }
            }
            let apart = hall.start.distance(hall.exit);
            assert!((24.0..40.0).contains(&apart), "{apart} from the way out");
        }
        let mut town = Town::read().unwrap();
        world.devit = Some(std::mem::take(&mut town.plan));
        assert_eq!(town.doors.len(), 4);
        for door in &town.doors {
            let hall = &halls[HALLS.iter().position(|name| *name == door.room).unwrap()];
            let out = outside(&world, door);
            assert!(!blocked_at(&world, out.x, out.y, 7.0), "{}: outside", door.room);
            assert!(out.distance(door.at) > 20.0, "{}: out of the marker", door.room);
            let start = hall.start;
            assert!(!blocked_at(&world, start.x, start.y, 5.0), "{}: start", door.room);
            // From where one comes in, one can walk up to everything there is to
            // use; some markers stand against a wall or on a bed.
            let mut goals: Vec<Vec2> = [Some(hall.exit), hall.bed, hall.wardrobe, hall.bowl]
                .into_iter()
                .flatten()
                .collect();
            let step = 4.0;
            let mut seen = std::collections::HashSet::from([IVec2::ZERO]);
            let mut open = vec![IVec2::ZERO];
            while let Some(cell) = open.pop() {
                let here = hall.start + cell.as_vec2() * step;
                goals.retain(|goal| goal.distance(here) > 19.0);
                for way in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                    let next = cell + way;
                    let at = hall.start + next.as_vec2() * step;
                    if !blocked_at(&world, at.x, at.y, 5.0) && seen.insert(next) {
                        open.push(next);
                    }
                }
            }
            assert!(goals.is_empty(), "{}: out of reach {goals:?}", door.room);
        }
    }
}
