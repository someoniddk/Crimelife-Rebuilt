//! The wardrobes of the houses, after room 790 of the original: the player
//! stands in front of the camera (`WardrobeCam`), turns around with Q and E, and
//! has a list of what to wear beside them (`object7230`, `object7234`). The
//! screen goes dark on the way in and out.

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

use crate::actors::Actor;
use crate::dialog::{Choice, Dialogs, Menu, MenuKind, Row};
use crate::heroes::{Hero, HEADGEAR, LEGS, SHOES, TORSO};
use crate::modelfmt::gm_to_bevy;
use crate::pad::{Hint, Pad};
use crate::physics::direction_vector;
use crate::player::{CameraRig, FollowCamera, Player, PlayerState};
use crate::progress::{Beginning, Progress};
use crate::rig::{Joint, Pose, LEAN, LEFT_ARM, RIGHT_ARM};
use crate::settings::Settings;
use crate::steps::Stepped;
use crate::wasted::{ease, mix};
use crate::weapons::{WeaponKind, WeaponState};
use crate::world::CollisionWorld;

/// Seconds until the screen is dark, and until all can be seen again.
const DARKENS: f32 = 0.45;
const LIGHTENS: f32 = 0.75;
/// The camera comes closer for so long.
const APPROACH: f32 = 1.6;
/// `direction += 6`, 30 times a second.
const TURN: f32 = 180.0;
/// How fast a turn begins and ends.
const TURN_EASE: f32 = 9.0;
/// Degrees per pixel of the mouse.
const MOUSE_TURN: f32 = 0.45;
/// How far away the camera would like to be, and what it has to do with.
const FAR: f32 = 66.0;
const NEAR: f32 = 26.0;
/// What the picture shows of the player: this much of their height.
const SHOWN: f32 = 51.0;
const MIDDLE: f32 = 16.5;
/// They stand to the right of the list.
const ASIDE: f32 = 9.0;

const PIECES: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// The town goes dark.
    Entering,
    Dressing,
    /// The wardrobe goes dark.
    Leaving,
    /// Back in the house, which is seen again.
    Back,
}

#[derive(Resource, Default)]
pub struct Wardrobe {
    scene: Option<Scene>,
}

struct Scene {
    stage: Stage,
    /// Seconds since the stage began.
    clock: f32,
    /// From the player to the camera.
    view: f32,
    distance: f32,
    /// Degrees a second.
    turning: f32,
    /// For the breath.
    age: f32,
    /// Where the player and the camera looked before, and what they held.
    before: (f32, f32, f32),
    held: Option<Option<WeaponKind>>,
    row: usize,
    /// Seconds since each piece was changed, and which way.
    changed: [(f32, i32); PIECES],
}

impl Scene {
    fn dressing(&self) -> bool {
        matches!(self.stage, Stage::Dressing | Stage::Leaving)
    }

    /// How dark the screen is, from 0 to 1.
    fn darkness(&self) -> f32 {
        match self.stage {
            Stage::Entering | Stage::Leaving => ease(self.clock, 0.0, DARKENS),
            Stage::Dressing | Stage::Back => 1.0 - ease(self.clock, 0.05, LIGHTENS),
        }
    }

    /// How much of the list has slid in.
    fn list(&self) -> f32 {
        match self.stage {
            Stage::Dressing => ease(self.clock, 0.25, LIGHTENS + 0.15),
            Stage::Leaving => 1.0 - ease(self.clock, 0.0, DARKENS),
            _ => 0.0,
        }
    }

    fn enter(&mut self, stage: Stage) {
        (self.stage, self.clock) = (stage, 0.0);
    }
}

impl Wardrobe {
    /// The player stands in front of the camera.
    pub fn open(&self) -> bool {
        self.scene.as_ref().is_some_and(Scene::dressing)
    }

    /// Somebody wants to change their clothes.
    pub fn enter(&mut self, player: &PlayerState, camera: &CameraRig, dialogs: &mut Dialogs) {
        self.scene = Some(Scene {
            stage: Stage::Entering,
            clock: 0.0,
            view: player.dir,
            distance: FAR,
            turning: 0.0,
            age: 0.0,
            before: (player.dir, camera.yaw, camera.pitch),
            held: None,
            row: 0,
            changed: [(9.0, 1); PIECES],
        });
        dialogs.scene = true;
    }
}

/// From which side the player is seen best, and from how far away. Of those
/// with enough room, the one they look to already.
fn best_view(here: Vec2, facing: f32, hidden: impl Fn(Vec3) -> bool) -> (f32, f32) {
    let room = |view: f32| {
        let way = direction_vector(view);
        let side = Vec2::new(way.y, -way.x);
        // The picture is wider than the camera; so is the way to it.
        let free = |far: f32| {
            [-6.0, 0.0, 6.0].iter().all(|aside| {
                let point = here + way * far + side * *aside * (far / FAR);
                [6.0, MIDDLE, 34.0].iter().all(|height| !hidden(point.extend(*height)))
            })
        };
        let steps = (2..=(FAR as i32 + 4) / 3).map(|step| step as f32 * 3.0);
        steps.take_while(|far| free(*far)).last().unwrap_or(0.0)
    };
    (0..24)
        .map(|step| facing + step as f32 * 15.0)
        .map(|view| (view, room(view)))
        .max_by(|one, other| {
            let turned = |view: f32| crate::physics::turn_between(facing, view).abs();
            (one.1.total_cmp(&other.1)).then(turned(other.0).total_cmp(&turned(one.0)))
        })
        .map(|(view, room)| (view.rem_euclid(360.0), (room - 3.0).clamp(NEAR, FAR)))
        .unwrap_or((facing, NEAR))
}

pub fn wardrobe_menu() -> Menu {
    let row = Row::default;
    Menu {
        kind: MenuKind::Wardrobe,
        title: "WARDROBE".into(),
        rows: vec![row(), row(), row()],
        cursor: 0,
    }
}

/// What a row is about, what is worn, and a picture of it with the part to show.
fn label(hero: Hero, clothes: [usize; 3], piece: usize) -> (&'static str, String, Option<(String, Rect)>) {
    let worn = clothes[piece].min(hero.wardrobe()[piece] - 1);
    let count = format!("{} / {}", worn + 1, hero.wardrobe()[piece]);
    let part = |left: f32, top: f32, right: f32, bottom: f32| Rect::new(left, top, right, bottom);
    let cloth = |part: Rect| Some((hero.texture(piece, worn), part));
    match (hero, piece) {
        (Hero::Franky, TORSO) => ("TORSO", count, cloth(part(137.0, 2.0, 205.0, 94.0))),
        (Hero::Franky, LEGS) => ("LEGS", count, cloth(part(84.0, 2.0, 158.0, 78.0))),
        (Hero::Franky, SHOES..) => ("SHOES", count, cloth(part(0.0, 16.0, 48.0, 48.0))),
        (_, TORSO | LEGS) => {
            let (name, [left, top, right, bottom]) = match piece {
                TORSO => ("TORSO", [129.0, 3.0, 191.0, 88.0]),
                _ => ("LEGS", [0.0, 6.0, 64.0, 94.0]),
            };
            // The new ones are twice as large.
            let large = if hero.texture(piece, worn).starts_with("s_tex_") { 1.0 } else { 2.0 };
            (name, count, cloth(part(left * large, top * large, right * large, bottom * large)))
        }
        _ => {
            let hat = worn.checked_sub(1).map(|hat| (format!("s_tex_hats_{hat}"), part(0.0, 0.0, 64.0, 64.0)));
            ("HEADGEAR", HEADGEAR[worn].to_string(), hat)
        }
    }
}

/// One frame in front of the mirror. Everything else stands still meanwhile.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn dress_up(
    time: Res<Time<Real>>,
    (keys, motion, pad): (Res<ButtonInput<KeyCode>>, Res<AccumulatedMouseMotion>, Res<Pad>),
    windows: Query<&CursorOptions, With<PrimaryWindow>>,
    (world, actors): (Res<CollisionWorld>, Query<&Actor>),
    beginning: Res<Beginning>,
    settings: Res<Settings>,
    mut wardrobe: ResMut<Wardrobe>,
    mut dialogs: ResMut<Dialogs>,
    mut progress: ResMut<Progress>,
    mut player: ResMut<PlayerState>,
    mut camera: ResMut<CameraRig>,
    mut weapons: ResMut<WeaponState>,
    mut body: Query<(Entity, &mut Stepped, &mut Pose), (With<Player>, Without<Joint>)>,
    mut joints: Query<(&Joint, &mut Stepped), Without<Player>>,
) {
    if wardrobe.scene.is_none() || dialogs.menu_open() && beginning.0.is_none() {
        return;
    }
    if beginning.0.is_some() {
        // Another game has been loaded over this one.
        crate::dialog::close(&mut dialogs);
        while dialogs.choice(MenuKind::Wardrobe).is_some() {}
        (wardrobe.scene, dialogs.scene) = (None, false);
        return;
    }
    let Some(scene) = &mut wardrobe.scene else { return };
    let seconds = time.delta_secs().min(0.05);
    scene.clock += seconds;
    scene.age += seconds;
    for changed in &mut scene.changed {
        changed.0 += seconds;
    }

    while let Some(choice) = dialogs.choice(MenuKind::Wardrobe) {
        let (piece, way) = match choice {
            Choice::Turned(piece, way) => (piece, way),
            Choice::Picked(piece) => (piece, 1),
            Choice::Closed => {
                scene.enter(Stage::Leaving);
                continue;
            }
        };
        let count = progress.hero.wardrobe();
        if let Some(worn) = progress.clothes.get_mut(piece) {
            *worn = (*worn as i32 + way).rem_euclid(count[piece] as i32) as usize;
            scene.changed[piece] = (0.0, way);
        }
    }
    if let Some(menu) = dialogs.bypass_change_detection().menu(MenuKind::Wardrobe) {
        scene.row = menu.cursor;
    }

    let dark = scene.clock >= DARKENS;
    let here = player.position();
    let stage = scene.stage;
    match stage {
        Stage::Entering if dark => {
            // They look into the camera, with empty hands.
            (scene.view, scene.distance) = best_view(here, player.dir, |point| {
                world.hides(point)
                    || actors.iter().any(|actor| actor.position.distance(point.truncate()) < 14.0)
            });
            player.place(here, scene.view);
            scene.held = Some(weapons.selected.take());
            dialogs.open(wardrobe_menu());
            scene.enter(Stage::Dressing);
        }
        Stage::Leaving if dark => {
            let (facing, yaw, pitch) = scene.before;
            player.place(here, facing);
            (camera.yaw, camera.pitch) = (yaw, pitch);
            weapons.selected = scene.held.take().flatten();
            scene.enter(Stage::Back);
            // Whoever is in a hurry may walk off before it is light.
            dialogs.scene = false;
        }
        Stage::Back if scene.clock > LIGHTENS => {
            wardrobe.scene = None;
            return;
        }
        _ => {}
    }
    if scene.stage == Stage::Dressing {
        let held = |key| keys.pressed(key) as i32 as f32;
        let stick = pad.right.x * pad.right.x.abs() * settings.stick as f32 / 100.0;
        let wish = (held(KeyCode::KeyE) - held(KeyCode::KeyQ) + stick).clamp(-1.5, 1.5) * TURN;
        scene.turning += (wish - scene.turning) * (1.0 - (-TURN_EASE * seconds).exp());
        player.dir += scene.turning * seconds;
        let locked = windows.single().is_ok_and(|cursor| cursor.grab_mode != CursorGrabMode::None);
        if locked {
            player.dir += motion.delta.x * MOUSE_TURN * settings.mouse as f32 / 100.0;
        }
        player.dir = player.dir.rem_euclid(360.0);
    }
    // The steps of the town do not run now, so the figure is moved here. The
    // last time is when they are back where they stood.
    if !(scene.dressing() || stage == Stage::Leaving) {
        return;
    }
    let Ok((root, mut stepped, mut pose)) = body.single_mut() else { return };
    stepped.jump(player.root());
    *pose = Pose { waist_change: pose.waist_change, ..default() };
    if scene.dressing() {
        breathe(&mut pose, scene.age);
    }
    for (joint, mut stepped) in &mut joints {
        if joint.belongs_to(root) {
            stepped.jump(joint.place(&pose));
        }
    }
}

/// Nobody stands as still as a doll.
fn breathe(pose: &mut Pose, age: f32) {
    let breath = (age * 1.9).sin();
    pose.rot[LEAN] = 0.8 * breath;
    pose.rot[RIGHT_ARM] = 2.0 + 1.6 * breath;
    pose.rot[LEFT_ARM] = 2.0 + 1.6 * (age * 1.9 - 0.4).sin();
}

/// Runs after `camera_follow` and replaces its view.
pub fn wardrobe_view(
    wardrobe: Res<Wardrobe>,
    player: Res<PlayerState>,
    mut camera: Query<(&mut Transform, &mut Projection), With<FollowCamera>>,
) {
    let Some(scene) = wardrobe.scene.as_ref().filter(|scene| scene.dressing()) else { return };
    let Ok((mut transform, mut projection)) = camera.single_mut() else { return };
    let way = direction_vector(scene.view);
    // Seen from the camera, to the left.
    let left = Vec2::new(-way.y, way.x);
    let come = if scene.stage == Stage::Leaving { 1.0 } else { ease(scene.clock, 0.0, APPROACH) };
    let distance = scene.distance * mix(1.0, 0.9, come);
    let room = |spot: Vec2, height: f32| gm_to_bevy([spot.x, spot.y, height]);
    let eye = room(player.position() + way * distance, mix(26.0, 22.0, come));
    let at = room(player.position() + left * ASIDE, MIDDLE);
    *transform = Transform::from_translation(eye).looking_at(at, Vec3::Y);
    if let Projection::Perspective(perspective) = &mut *projection {
        perspective.fov = 2.0 * (SHOWN / 2.0 / scene.distance).atan();
    }
}

#[derive(Component, Clone, Copy)]
pub(crate) enum MirrorPart {
    List,
    Row(usize),
    Bar(usize),
    Swatch(usize),
    Name(usize),
    Worn(usize),
    /// To the left (-1) or the right (1) of what is worn.
    Arrow(usize, i32),
    Hints,
    Edges,
    Dark,
}

const ORANGE: Color = Color::srgb(0.93, 0.36, 0.05);
const PALE: Color = Color::srgb(1.0, 0.97, 0.88);
const DIM: Color = Color::srgb(0.72, 0.72, 0.74);

pub fn setup_wardrobe(mut commands: Commands, assets: Res<AssetServer>) {
    let words = |text: &str, size: f32, colour: Color, bold: bool| {
        let name = if bold { "Bold" } else { "Regular" };
        (
            Text::new(text),
            TextFont {
                font: assets.load(format!("fonts/LiberationSans-{name}.ttf")).into(),
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(colour),
        )
    };
    let whole = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    };
    let mut edges = ImageNode::new(assets.load("textures/film_vignette.png"));
    edges.image_mode = NodeImageMode::Stretch;
    commands.spawn((MirrorPart::Edges, Visibility::Hidden, ZIndex(17), edges, whole.clone()));
    commands
        .spawn((
            MirrorPart::List,
            Visibility::Hidden,
            ZIndex(18),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(26.0),
                top: Val::Px(112.0),
                width: Val::Px(206.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(9.0),
                ..default()
            },
        ))
        .with_children(|list| {
            list.spawn(words("WARDROBE", 25.0, PALE, true));
            list.spawn((BackgroundColor(ORANGE), Node { width: Val::Px(52.0), height: Val::Px(3.0), ..default() }));
            for piece in 0..PIECES {
                list.spawn((
                    MirrorPart::Row(piece),
                    BackgroundColor(Color::NONE),
                    Node {
                        height: Val::Px(50.0),
                        column_gap: Val::Px(10.0),
                        align_items: AlignItems::Center,
                        padding: UiRect::right(Val::Px(8.0)),
                        ..default()
                    },
                ))
                .with_children(|row| {
                    let bar = Node { width: Val::Px(3.0), height: Val::Percent(100.0), ..default() };
                    row.spawn((MirrorPart::Bar(piece), BackgroundColor(ORANGE), bar));
                    row.spawn((
                        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
                        Node { width: Val::Px(36.0), height: Val::Px(40.0), ..default() },
                    ))
                    .with_children(|frame| {
                        let mut picture = ImageNode::default();
                        picture.image_mode = NodeImageMode::Stretch;
                        frame.spawn((MirrorPart::Swatch(piece), picture, Node {
                            width: Val::Percent(100.0),
                            height: Val::Percent(100.0),
                            ..default()
                        }));
                    });
                    row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(3.0), ..default() })
                        .with_children(|column| {
                            column.spawn((MirrorPart::Name(piece), words("", 13.0, PALE, true)));
                            column
                                .spawn(Node {
                                    width: Val::Px(128.0),
                                    justify_content: JustifyContent::SpaceBetween,
                                    align_items: AlignItems::Center,
                                    ..default()
                                })
                                .with_children(|line| {
                                    let arrow = |way| (MirrorPart::Arrow(piece, way), UiTransform::default());
                                    line.spawn((arrow(-1), words("<", 15.0, ORANGE, true)));
                                    line.spawn((MirrorPart::Worn(piece), words("", 13.0, DIM, false)));
                                    line.spawn((arrow(1), words(">", 15.0, ORANGE, true)));
                                });
                        });
                });
            }
        });
    commands
        .spawn((
            MirrorPart::Hints,
            Visibility::Hidden,
            ZIndex(18),
            Node { bottom: Val::Px(14.0), height: Val::Auto, justify_content: JustifyContent::Center, ..whole.clone() },
        ))
        .with_child((
            Hint("{turn}  Turn around      UP / DOWN  Choose      LEFT / RIGHT  Change      {leave}  Done"),
            words("", 11.0, PALE, false),
        ));
    // Over the list, and over everything of the game but its menu.
    commands.spawn((MirrorPart::Dark, Visibility::Hidden, ZIndex(30), BackgroundColor(Color::NONE), whole));
}

#[allow(clippy::type_complexity)]
pub fn show_wardrobe(
    wardrobe: Res<Wardrobe>,
    progress: Res<Progress>,
    assets: Res<AssetServer>,
    mut parts: Query<(
        &MirrorPart,
        &mut Node,
        Option<&mut Visibility>,
        Option<&mut Text>,
        Option<&mut TextColor>,
        Option<&mut ImageNode>,
        Option<&mut BackgroundColor>,
        Option<&mut UiTransform>,
    )>,
) {
    let scene = wardrobe.scene.as_ref();
    for (part, mut node, visibility, text, words, image, background, turn) in &mut parts {
        let open = scene.is_some_and(Scene::dressing);
        let shown = match part {
            MirrorPart::Dark => scene.is_some(),
            MirrorPart::List | MirrorPart::Hints | MirrorPart::Edges => open,
            _ => true,
        };
        if let Some(mut visibility) = visibility {
            visibility.set_if_neq(match (shown, part) {
                (false, _) => Visibility::Hidden,
                _ => Visibility::Inherited,
            });
        }
        let Some(scene) = scene.filter(|_| shown) else { continue };
        let paint = |background: Option<Mut<BackgroundColor>>, colour: Color| {
            if let Some(mut background) = background {
                background.set_if_neq(BackgroundColor(colour));
            }
        };
        let say = |text: Option<Mut<Text>>, new: String| {
            if let Some(mut text) = text {
                if **text != new {
                    **text = new;
                }
            }
        };
        match *part {
            MirrorPart::Dark => paint(background, Color::BLACK.with_alpha(scene.darkness())),
            MirrorPart::Edges => {
                if let Some(mut image) = image {
                    image.color = Color::BLACK.with_alpha(0.75);
                }
            }
            MirrorPart::List => node.left = Val::Px(26.0 - 60.0 * (1.0 - scene.list())),
            MirrorPart::Hints => node.bottom = Val::Px(14.0 - 30.0 * (1.0 - scene.list())),
            MirrorPart::Row(piece) => {
                let alpha = if piece == scene.row { 0.82 } else { 0.62 };
                paint(background, Color::srgba(0.02, 0.02, 0.03, alpha));
            }
            MirrorPart::Bar(piece) => {
                paint(background, if piece == scene.row { ORANGE } else { Color::NONE });
            }
            MirrorPart::Name(piece) => {
                say(text, label(progress.hero, progress.clothes, piece).0.into());
                if let Some(mut words) = words {
                    words.set_if_neq(TextColor(if piece == scene.row { PALE } else { DIM }));
                }
            }
            MirrorPart::Worn(piece) => {
                say(text, label(progress.hero, progress.clothes, piece).1);
                if let Some(mut words) = words {
                    words.set_if_neq(TextColor(if piece == scene.row { PALE } else { DIM }));
                }
            }
            MirrorPart::Arrow(piece, way) => {
                // The one that was pressed hops.
                let (since, went) = scene.changed[piece];
                let hop = if went == way { 5.0 * (1.0 - ease(since, 0.0, 0.25)) } else { 0.0 };
                if let Some(mut turn) = turn {
                    turn.translation = Val2::px(hop * way as f32, 0.0);
                }
                if let Some(mut words) = words {
                    let colour = if piece == scene.row { ORANGE } else { ORANGE.with_alpha(0.5) };
                    words.set_if_neq(TextColor(colour));
                }
            }
            MirrorPart::Swatch(piece) => {
                let Some(mut image) = image else { continue };
                let (.., picture) = label(progress.hero, progress.clothes, piece);
                let colour = if picture.is_some() { Color::WHITE } else { Color::NONE };
                if image.color != colour {
                    image.color = colour;
                }
                if let Some((name, part)) = picture {
                    let picture = assets.load(format!("textures/{name}.png"));
                    if image.image != picture || image.rect != Some(part) {
                        (image.image, image.rect) = (picture, Some(part));
                    }
                }
            }
        }
    }
}

/// Run condition: the player stands in front of the mirror.
pub fn is_open(wardrobe: Res<Wardrobe>) -> bool {
    wardrobe.scene.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_stands_where_there_is_room() {
        // A wall close behind to the east, open to all other sides.
        let (view, distance) = best_view(Vec2::ZERO, 0.0, |point| point.x > 20.0);
        assert!(distance > 60.0 && (45.0..=315.0).contains(&view), "{view} {distance}");
        // Room everywhere: they need not even turn around.
        let (view, distance) = best_view(Vec2::ZERO, 90.0, |_| false);
        assert_eq!((view, distance > 60.0), (90.0, true));
        // A cupboard has none at all.
        assert_eq!(best_view(Vec2::ZERO, 0.0, |_| true).1, NEAR);
    }

    #[test]
    fn it_is_dark_whenever_something_jumps() {
        let mut scene = Scene {
            stage: Stage::Entering,
            clock: DARKENS,
            view: 0.0,
            distance: FAR,
            turning: 0.0,
            age: 0.0,
            before: (0.0, 0.0, 0.0),
            held: None,
            row: 0,
            changed: [(9.0, 1); PIECES],
        };
        assert_eq!(scene.darkness(), 1.0);
        scene.enter(Stage::Dressing);
        assert_eq!((scene.darkness(), scene.list()), (1.0, 0.0));
        scene.clock = 2.0;
        assert_eq!((scene.darkness(), scene.list()), (0.0, 1.0));
        scene.enter(Stage::Leaving);
        assert_eq!((scene.darkness(), scene.list()), (0.0, 1.0));
        scene.clock = DARKENS;
        assert_eq!((scene.darkness(), scene.list()), (1.0, 0.0));
        scene.enter(Stage::Back);
        assert_eq!(scene.darkness(), 1.0);
        scene.clock = LIGHTENS;
        assert_eq!(scene.darkness(), 0.0);
    }

    #[test]
    fn everything_in_the_wardrobe_has_a_picture() {
        let textures = crate::modelfmt::asset_root().join("textures");
        for hero in Hero::ALL {
            for piece in 0..PIECES {
                for worn in 0..hero.wardrobe()[piece] {
                    let mut clothes = [0; PIECES];
                    clothes[piece] = worn;
                    let (_, _, picture) = label(hero, clothes, piece);
                    let Some((name, part)) = picture else {
                        assert!(hero != Hero::Franky);
                        assert_eq!((piece, worn), (2, 0), "only a bare head has none");
                        continue;
                    };
                    let file = textures.join(format!("{name}.png"));
                    let size = image::image_dimensions(&file).unwrap_or_else(|error| panic!("{file:?} {error}"));
                    assert!(part.max.x <= size.0 as f32 && part.max.y <= size.1 as f32, "{name} {size:?}");
                }
            }
        }
    }
}
