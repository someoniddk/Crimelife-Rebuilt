//! Inside Torina City: the player's house by the museum, where the bus stops,
//! the second one near the cinema, which is for sale, the museum, the bowling
//! alley and the cinema. `tools/crimelife2/make_rooms.py` has taken them out of
//! the original; they lie among the rooms of `interiors.rs`, far east of both
//! towns, and the town stands still while one is inside.

use bevy::prelude::*;

use crate::actors::{roam, spawn_actor, Role};
use crate::audio::{GameAudio, Line, Sfx};
use crate::beacons::{Beacons, Glow};
use crate::bowling::Bowling;
use crate::clock::Clock;
use crate::crime::{Crime, FULL_HEALTH};
use crate::torina::{Door, Drawing};
use crate::dialog::{Dialogs, Question};
use crate::holdup::Holdup;
use crate::hud::Notices;
use crate::companions::Companions;
use crate::interiors::{
    asks_for_friends, corner, entrance, way_out, Place, AT_THE_DOOR, BRING_FRIENDS, GUN_SHOP,
    GUN_SHOP_SIGN, TORINA_ROOMS,
};
use crate::library::Library;
use crate::menu::MainMenu;
use crate::modelfmt::{asset, build_mesh, gm_to_bevy};
use crate::physics::vector_direction;
use crate::player::{blocked_at, CameraRig, Player, PlayerState};
use crate::progress::{Progress, SaveGame};
use crate::steps::Stepped;
use crate::textures::Tiles;
use crate::vehicles::DrivingState;
use crate::wardrobe::Wardrobe;
use crate::weapons::WeaponState;
use crate::world::{CollisionWorld, RoomPlan, INDOORS};

/// The rooms one walks into, in the order of their numbers in `Place`. The
/// bowling lane comes last; nobody walks there.
pub const HALLS: [&str; 6] = ["home", "house2", "museum", "bowling", "cinema", "lane"];
pub const LANE: usize = 5;
const BOWLING: usize = 3;
/// What Torina City's second house costs; in Crimelife 2 it was free. As much
/// as the cheaper house of Seaside City.
pub const SECOND_HOUSE_PRICE: u32 = 9700;
/// The door of Crimelife 2's weapon shop leads into Weapon-Nation of
/// Crimelife 3.
const SHOP: &str = "weapons";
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
    /// The lane of the bowling game lies in a copy of the alley, `alley.bin`,
    /// moved this far.
    pub alley: Option<Vec2>,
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
                "alley" => hall.alley = Some(Vec2::new(number(1)?, number(2)?)),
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

/// The rooms of Torina City and the doors into them.
#[derive(Resource, Default)]
pub struct Buildings {
    pub halls: Vec<Hall>,
    doors: Vec<(usize, Door)>,
}

impl Buildings {
    pub fn hall(&self, room: usize) -> Option<&Hall> {
        self.halls.get(room.checked_sub(TORINA_ROOMS)?)
    }
}

/// The colour of the room all around what a room draws: Game Maker fills
/// what nothing covers with it, so it is a ceiling, four walls and a floor
/// below everything, in the coordinates of the room, seen from inside.
fn shell(size: Vec2, drawing: &Drawing, height: f32) -> Mesh {
    let (mut low, mut high) = (Vec3::new(0.0, 0.0, 0.0), Vec3::new(size.x, size.y, height));
    for corner in drawing.corners() {
        // Back in Game Maker's axes.
        let corner = Vec3::new(corner.x, corner.z, corner.y);
        (low, high) = (low.min(corner), high.max(corner));
    }
    let (low, high) = (low - Vec3::ONE, Vec3::new(high.x + 1.0, high.y + 1.0, height));
    let point = |x: bool, y: bool, z: bool| {
        let pick = |up: bool, axis: usize| if up { high[axis] } else { low[axis] };
        gm_to_bevy([pick(x, 0), pick(y, 1), pick(z, 2)]).to_array()
    };
    let mut positions = Vec::new();
    for x in [false, true] {
        for y in [false, true] {
            for z in [false, true] {
                positions.push(point(x, y, z));
            }
        }
    }
    // Corner `x * 4 + y * 2 + z`; each face twice, so that it shows from
    // either side.
    let faces = [[0, 2, 6, 4], [1, 5, 7, 3], [0, 4, 5, 1], [2, 3, 7, 6], [0, 1, 3, 2], [4, 6, 7, 5]];
    let mut indices = Vec::new();
    for [a, b, c, d] in faces {
        indices.extend([a, b, c, a, c, d, a, c, b, a, d, c]);
    }
    build_mesh(positions, vec![[0.0, 0.0]; 8], indices)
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
    let file = |name: String| asset(&format!("torina/rooms/{name}"));
    let drawing = |name: &str| {
        let data = std::fs::read(file(format!("{name}.bin"))).ok()?;
        Drawing::parse(&data)
    };
    for (number, name) in HALLS.iter().enumerate() {
        let at = corner(TORINA_ROOMS + number);
        let hall = std::fs::read_to_string(file(format!("{name}.tsv")))
            .ok()
            .and_then(|text| Hall::parse(&text, at));
        // The bowling game is played inside a copy of the alley, as large and
        // as dark above as the alley itself.
        let alley = hall.as_ref().and_then(|hall| hall.alley).zip(buildings.halls.get(BOWLING));
        let look = match alley {
            Some((shift, bowling)) => drawing("alley").map(|alley| (alley, at + shift, bowling.size, bowling.cover)),
            None => drawing(name).zip(hall.as_ref()).map(|(drawing, hall)| (drawing, at, hall.size, hall.cover)),
        };
        let (Some((drawing, place, size, cover)), Some(hall)) = (look, hall) else {
            error!("cannot load the room {name} from {}", file(format!("{name}.tsv")).display());
            buildings.halls.push(Hall::default());
            continue;
        };
        drawing.build(commands, library, tiles, place, false);
        if let Some((height, colour)) = cover {
            commands.spawn((
                Mesh3d(library.meshes.add(shell(size, &drawing, height))),
                MeshMaterial3d(library.coloured(PLAIN, colour)),
                Transform::from_translation(gm_to_bevy([place.x, place.y, 0.0])),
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
        let room = match HALLS.iter().position(|name| *name == door.room) {
            Some(number) => TORINA_ROOMS + number,
            None if door.room == SHOP => GUN_SHOP,
            None => {
                warn!("a door leads to the unknown room {}", door.room);
                continue;
            }
        };
        buildings.doors.push((room, door.clone()));
    }
    buildings
}

/// Run condition: the game is played in Torina City.
pub fn in_torina(progress: Res<Progress>) -> bool {
    progress.city == crate::cities::City::Torina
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
    (mut progress, mut bowling, holdup): (ResMut<Progress>, ResMut<Bowling>, Res<Holdup>),
    (mut saves, mut wardrobe): (MessageWriter<SaveGame>, ResMut<Wardrobe>),
    mut companions: ResMut<Companions>,
    mut figure: Query<&mut Stepped, With<Player>>,
) {
    place.fade = (place.fade - 0.08).max(0.0);
    let Some(buildings) = buildings else { return };
    let Ok(mut figure) = figure.single_mut() else { return };
    if bowling.on_the_lane() {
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
        // Waking up in hospital also ends a visit.
        if player.x < INDOORS {
            place.forget();
            return;
        }
        // What there is to do in the shop, `interiors::use_rooms` sees to.
        if room == GUN_SHOP {
            if beacons.entered(way_out(GUN_SHOP), Glow::Indoors) {
                let peace = !crime.rampage() && !place.feud();
                if let Some((back, facing)) = place.leave() {
                    go(&mut player, back, facing);
                    if peace {
                        audio.say(Line::WeaponsGoodbye);
                    }
                }
            }
            return;
        }
        let Some(hall) = buildings.hall(room) else { return };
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
            if beacons.entered(bed, Glow::Save) {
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
        if let Some(bowl) = hall.bowl.filter(|_| crime.rampage()) {
            // They make somebody with six stars play for nothing.
            if here.distance(bowl) < NEAR {
                let closed = holdup.alley_closed();
                notices.offer = if closed { "NO MORE BOWLING FOR YOU" } else { "BOWLING, FREE FOR YOU" }.into();
            }
            if !holdup.alley_closed() && beacons.entered(bowl, Glow::Indoors) {
                if let Some(lane) = buildings.halls.get(LANE) {
                    bowling.start(lane);
                    return;
                }
            }
        } else if let Some(bowl) = hall.bowl {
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
            wardrobe.enter(&player, &camera, &mut dialogs);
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

    let mut bought = false;
    if let Some(yes) = dialogs.answer(Question::BuySecondHouse) {
        if yes && crime.money < SECOND_HOUSE_PRICE {
            dialogs.say("Not enough money.");
        } else if yes {
            crime.money -= SECOND_HOUSE_PRICE;
            progress.second_house = true;
            audio.play(Sfx::Money);
            bought = true;
        }
    }
    let on_foot = driving.active.is_none() && crime.alive() && !player.down();
    for (room, door) in &buildings.doors {
        let for_sale = for_sale(door, &progress);
        // As in Seaside City: the white glow and the sign of `BUYhouse1`.
        let glow = if for_sale { Glow::ForSale } else { Glow::Yellow };
        if !on_foot {
            beacons.show(door.at, glow);
            continue;
        }
        if player.position().distance(door.at) < 70.0 {
            notices.offer = match door.room.as_str() {
                "home" => "YOUR HOUSE".into(),
                "house2" if for_sale => format!("HOUSE FOR SALE, ${SECOND_HOUSE_PRICE}"),
                "house2" => "YOUR OTHER HOUSE".into(),
                "museum" => "MUSEUM".into(),
                "bowling" => "BOWLING".into(),
                "cinema" => "CINEMA".into(),
                SHOP => GUN_SHOP_SIGN.into(),
                _ => String::new(),
            };
        }
        let entered = beacons.entered(door.at, glow);
        if entered && for_sale {
            dialogs.ask(
                Question::BuySecondHouse,
                format!("Purchase this house for {SECOND_HOUSE_PRICE}$?"),
            );
            continue;
        }
        let shop = *room == GUN_SHOP;
        if entered && shop && asks_for_friends(&crime, &companions) {
            dialogs.ask(Question::BringFriends, BRING_FRIENDS);
            continue;
        }
        let answers = shop && player.position().distance(door.at) < AT_THE_DOOR;
        let feud = answers.then(|| dialogs.answer(Question::BringFriends)).flatten();
        if feud == Some(false) {
            companions.wait_outside();
        }
        // Into the house that has just been bought, as in Seaside City.
        let bought = bought && door.room == "house2";
        if !(entered || bought || feud.is_some()) {
            continue;
        }
        let back = outside(&world, door);
        if shop {
            place.enter(GUN_SHOP, back, vector_direction(door.out));
            if feud == Some(true) {
                place.start_feud(companions.company());
            }
            let peace = !crime.rampage() && !place.feud();
            if peace {
                weapons.put_away();
            }
            go(&mut player, entrance(GUN_SHOP), 270.0);
            if peace {
                audio.say(Line::WeaponsWelcome);
            }
            break;
        }
        let Some(hall) = buildings.hall(*room) else { continue };
        if hall.size != Vec2::ZERO {
            if !crime.rampage() {
                weapons.put_away();
            }
            place.enter(*room, back, vector_direction(door.out));
            go(&mut player, hall.start, hall.facing());
            break;
        }
    }
}

/// Whether a door is that of a house still for sale.
fn for_sale(door: &Door, progress: &Progress) -> bool {
    door.room == "house2" && !progress.second_house
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelfmt::asset_root;
    use crate::torina::Town;

    fn halls() -> Vec<Hall> {
        HALLS
            .iter()
            .enumerate()
            .map(|(number, name)| {
                let path = asset_root().join(format!("torina/rooms/{name}.tsv"));
                let text = std::fs::read_to_string(&path).expect("a room of Torina City");
                Hall::parse(&text, corner(TORINA_ROOMS + number)).expect(name)
            })
            .collect()
    }

    #[test]
    fn every_room_is_there_and_has_a_way_out() {
        let halls = halls();
        for (name, hall) in HALLS.iter().zip(&halls) {
            let data = std::fs::read(asset_root().join(format!("torina/rooms/{name}.bin"))).unwrap();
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
            let next = corner(TORINA_ROOMS + number + 1);
            assert!(corner(TORINA_ROOMS + number).x + hall.size.x < next.x);
        }
    }

    #[test]
    fn the_second_house_is_for_sale_until_bought_and_the_shop_is_weapon_nation() {
        let town = Town::read().unwrap();
        let mut buildings = Buildings::default();
        for door in &town.doors {
            let room = match door.room.as_str() {
                SHOP => GUN_SHOP,
                name => TORINA_ROOMS + HALLS.iter().position(|hall| *hall == name).unwrap(),
            };
            buildings.doors.push((room, door.clone()));
        }
        let mut progress = Progress::default();
        let sale: Vec<&str> = buildings
            .doors
            .iter()
            .filter(|(_, door)| for_sale(door, &progress))
            .map(|(_, door)| door.room.as_str())
            .collect();
        assert_eq!(sale, ["house2"]);
        // The bus stops at the player's own house, by the museum; the one for
        // sale is near the cinema.
        let (stop, _) = crate::arrival::home();
        let nearest = |to: Vec2| {
            let doors = buildings.doors.iter().map(|(_, door)| door);
            doors.min_by(|a, b| a.at.distance(to).total_cmp(&b.at.distance(to))).unwrap()
        };
        assert_eq!(nearest(stop).room, "home");
        assert!(nearest(stop).at.distance(stop) < 300.0);
        let cinema = buildings.doors.iter().find(|(_, door)| door.room == "cinema").unwrap();
        let house2 = buildings.doors.iter().find(|(_, door)| door.room == "house2").unwrap();
        assert!(house2.1.at.distance(cinema.1.at) < house2.1.at.distance(nearest(stop).at));
        progress.second_house = true;
        assert!(!buildings.doors.iter().any(|(_, door)| for_sale(door, &progress)));
        let shop = buildings.doors.iter().filter(|(room, _)| *room == GUN_SHOP).count();
        assert_eq!(shop, 1);
    }

    #[test]
    fn the_game_of_bowling_is_played_inside_a_copy_of_the_alley() {
        let halls = halls();
        let lane = &halls[LANE];
        // The middle lane of room 388 is 64 pixels right of and below that
        // of room 387: both `object2665`.
        assert_eq!(lane.alley, Some(Vec2::new(-64.0, -64.0)));
        let data = std::fs::read(asset_root().join("torina/rooms/alley.bin")).unwrap();
        let alley = Drawing::parse(&data).expect("alley.bin");
        for texture in alley.textures() {
            assert!(asset_root().join(format!("textures/{texture}.png")).is_file(), "{texture}");
        }
        // Everything the game shows lies inside the copy.
        let at = corner(TORINA_ROOMS + LANE) + lane.alley.unwrap();
        let (mut low, mut high) = (Vec2::MAX, Vec2::MIN);
        for corner in alley.corners() {
            let spot = at + Vec2::new(corner.x, corner.z);
            (low, high) = (low.min(spot), high.max(spot));
        }
        let shown = lane.pins.iter().copied().chain([lane.ball.unwrap(), lane.view.unwrap()]);
        for spot in shown {
            assert!(spot.cmpgt(low + 40.0).all() && spot.cmplt(high - 40.0).all(), "{spot}");
        }
        assert!(halls[BOWLING].cover.is_some());
    }

    #[test]
    fn one_walks_from_the_door_of_the_cinema_to_its_screen() {
        let halls = halls();
        let mut world = CollisionWorld::default();
        let number = HALLS.iter().position(|name| *name == "cinema").unwrap();
        let at = corner(TORINA_ROOMS + number);
        let hall = &halls[number];
        world.add_room(hall.plan(at));
        // In front of the first row, below the screen of `object2394`.
        let screen = at + Vec2::new(448.0, 200.0);
        let step = 4.0;
        let mut seen = std::collections::HashSet::from([IVec2::ZERO]);
        let mut open = vec![IVec2::ZERO];
        let mut reached = false;
        while let Some(cell) = open.pop() {
            let here = hall.start + cell.as_vec2() * step;
            reached |= here.distance(screen) < 20.0;
            for way in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y] {
                let next = cell + way;
                let spot = hall.start + next.as_vec2() * step;
                if !blocked_at(&world, spot.x, spot.y, 7.0) && seen.insert(next) {
                    open.push(next);
                }
            }
        }
        assert!(reached, "through the lobby and the doors of the hall");
    }

    #[test]
    fn each_door_leads_in_and_out_again() {
        let mut halls = halls();
        let mut world = CollisionWorld::default();
        for (number, hall) in halls.iter().enumerate() {
            world.add_room(hall.plan(corner(TORINA_ROOMS + number)));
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
        world.torina = Some(std::mem::take(&mut town.plan));
        assert_eq!(town.doors.len(), 6);
        for door in &town.doors {
            let out = outside(&world, door);
            assert!(!blocked_at(&world, out.x, out.y, 7.0), "{}: outside", door.room);
            assert!(out.distance(door.at) > 20.0, "{}: out of the marker", door.room);
            if door.room == SHOP {
                continue;
            }
            let hall = &halls[HALLS.iter().position(|name| *name == door.room).unwrap()];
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
