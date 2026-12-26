//! "MISSION COMPLETE!": the original's banner hits the screen in a golden aura
//! and the reward counts up from nothing. The user's wish; the original only
//! shows the banner.
//!
//! Everything here is a picture of `Scene::clock`; the money itself has been
//! paid by `Scene::pass` before any of it begins.

use std::f32::consts::TAU;

use bevy::prelude::*;
use bevy::ui::widget::NodeImageMode;

use crate::arcade::Arcade;
use crate::audio::{GameAudio, Sfx};
use crate::crime::Crime;
use crate::dialog::Dialogs;
use crate::hud::Notices;
use crate::wasted::{ease, mix};

// Seconds after the mission.
/// The banner hits the screen.
const HIT: f32 = 0.16;
/// The money counts up in between, and arrives with the last notes of the
/// jingle.
const COUNTS: f32 = 0.55;
const PAID: f32 = 1.9;
/// The jingle is over.
const QUIET_ENDS: f32 = 2.6;
const LEAVES: f32 = 3.9;
const END: f32 = 4.5;

const CUES: [(f32, Sfx); 2] = [(0.0, Sfx::MissionComplete), (HIT, Sfx::Impact)];
/// How much of the sound of the town is taken away for the jingle.
const DUCKED: f32 = 0.5;
/// Between two ticks of the counter.
const TICK: f32 = 0.075;

const BANNER: Vec2 = Vec2::new(380.0, 88.0);
/// Its middle, from the top of the screen, and that of the money.
const BANNER_AT: f32 = 178.0;
const MONEY_AT: f32 = 250.0;
const SHINE_FRAMES: usize = 12;
const SPARKS: usize = 72;

/// What is being celebrated.
#[derive(Resource, Default)]
pub struct Triumph(Option<Scene>);

struct Scene {
    clock: f32,
    reward: u32,
    /// Number of `CUES` already played.
    cue: usize,
    ticks: u32,
    chimed: bool,
}

impl Scene {
    fn new(reward: u32) -> Self {
        Self { clock: 0.0, reward, cue: 0, ticks: 0, chimed: false }
    }
}

impl Triumph {
    /// The part of the player's money that has not been counted yet.
    pub fn uncounted(&self) -> u32 {
        self.0.as_ref().map_or(0, |scene| scene.reward - counted(scene.clock, scene.reward))
    }
}

/// How much of the reward is on the counter: quick at first, slower at the end.
fn counted(clock: f32, reward: u32) -> u32 {
    let share = ((clock - COUNTS) / (PAID - COUNTS)).clamp(0.0, 1.0);
    if share >= 1.0 {
        return reward;
    }
    let share = 1.0 - (1.0 - share).powf(2.2);
    ((reward as f64 * share as f64) as u32).min(reward)
}

/// How quiet the town is.
fn quiet(clock: f32) -> f32 {
    DUCKED * (ease(clock, -0.01, 0.12) - ease(clock, QUIET_ENDS, QUIET_ENDS + 0.8))
}

/// 1 at once, and gone soon after.
fn flash(since: f32, fades: f32) -> f32 {
    if since < 0.0 { 0.0 } else { (-since * fades).exp() }
}

/// Everything goes together at the end.
fn shown(clock: f32) -> f32 {
    1.0 - ease(clock, LEAVES, END)
}

/// With a comma after the thousands.
fn dollars(amount: u32) -> String {
    let digits = amount.to_string();
    let mut text = String::from("$");
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// One frame of it. The clock stands still behind a dialog or the menu.
pub fn play(
    real: Res<Time<Real>>,
    dialogs: Res<Dialogs>,
    audio: Res<GameAudio>,
    crime: Res<Crime>,
    mut notices: ResMut<Notices>,
    mut triumph: ResMut<Triumph>,
) {
    if let Some(reward) = notices.take_passed() {
        triumph.0 = Some(Scene::new(reward));
    }
    if !crime.alive() {
        // The screen and the ears belong to `wasted.rs` now.
        triumph.0 = None;
    }
    let busy = dialogs.busy();
    let Some(scene) = triumph.0.as_mut().filter(|_| !busy) else {
        audio.duck(0.0);
        return;
    };
    audio.duck(quiet(scene.clock));
    while let Some((_, sound)) = CUES.get(scene.cue).filter(|(when, _)| *when <= scene.clock) {
        audio.play_clear(*sound);
        scene.cue += 1;
    }
    if scene.reward > 0 {
        let ticks = ((scene.clock.min(PAID) - COUNTS) / TICK).max(0.0) as u32;
        if ticks > scene.ticks {
            scene.ticks = ticks;
            audio.play_clear(Sfx::Tick);
        }
        if scene.clock >= PAID && !scene.chimed {
            scene.chimed = true;
            audio.play_clear(Sfx::Chime);
        }
    }
    // A long frame must not swallow a part of it.
    scene.clock += real.delta_secs().min(0.1);
    if scene.clock >= END {
        triumph.0 = None;
    }
}

#[derive(Component, Clone, Copy)]
pub(crate) enum TriumphPart {
    /// The town goes darker, so that the gold can shine in daylight too.
    Dusk,
    Edges,
    Flash,
    Glow,
    /// Two wheels of rays, turning against each other.
    Rays(f32),
    Ring,
    Banner,
    Shine,
    MoneyGlow,
    Money,
    MoneyShadow,
    Spark(usize),
}

pub fn setup_triumph(mut commands: Commands, assets: Res<AssetServer>) {
    let picture = |name: &str| ImageNode::new(assets.load(format!("textures/{name}.png")));
    let whole = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    };
    // Something of this size with its middle this far below the top.
    let middle = |size: Vec2, at: f32| Node {
        position_type: PositionType::Absolute,
        left: Val::Percent(50.0),
        top: Val::Px(at - size.y / 2.0),
        width: Val::Px(size.x),
        height: Val::Px(size.y),
        margin: UiRect::left(Val::Px(-size.x / 2.0)),
        ..default()
    };
    let mut edges = picture("film_vignette");
    edges.image_mode = NodeImageMode::Stretch;
    let hidden = Visibility::Hidden;
    // These two are behind the rest of the display.
    commands.spawn((TriumphPart::Dusk, hidden, ZIndex(-3), BackgroundColor(Color::NONE), whole.clone()));
    commands.spawn((TriumphPart::Edges, hidden, ZIndex(-2), edges, whole.clone()));
    commands.spawn((TriumphPart::Flash, hidden, ZIndex(3), BackgroundColor(Color::NONE), whole));
    let mut add = |part, order, name: &str, size: Vec2, at| {
        let turn = UiTransform::default();
        commands.spawn((part, hidden, ZIndex(order), picture(name), turn, middle(size, at)));
    };
    add(TriumphPart::Glow, 4, "reward_glow", Vec2::new(620.0, 330.0), BANNER_AT);
    add(TriumphPart::Rays(1.0), 5, "reward_rays", Vec2::splat(560.0), BANNER_AT);
    add(TriumphPart::Rays(-0.6), 5, "reward_rays", Vec2::splat(420.0), BANNER_AT);
    add(TriumphPart::Ring, 6, "reward_ring", Vec2::splat(300.0), BANNER_AT);
    add(TriumphPart::MoneyGlow, 6, "reward_glow", Vec2::new(330.0, 110.0), MONEY_AT);
    for number in 0..SPARKS {
        add(TriumphPart::Spark(number), 7, "reward_spark", Vec2::splat(34.0), BANNER_AT);
    }
    add(TriumphPart::Banner, 8, "s_sprite6545_0", BANNER, BANNER_AT);
    add(TriumphPart::Shine, 9, "reward_shine", BANNER, BANNER_AT);
    for (part, order, aside) in [(TriumphPart::MoneyShadow, 8, 2.0), (TriumphPart::Money, 9, 0.0)] {
        let strip = Node {
            left: Val::Px(-300.0 + aside),
            margin: UiRect::left(Val::Percent(50.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..middle(Vec2::new(600.0, 60.0), MONEY_AT + aside)
        };
        commands.spawn((ZIndex(order), strip)).with_child((
            part,
            hidden,
            Text::default(),
            TextFont { font_size: FontSize::Px(44.0), ..default() },
            TextLayout::new(Justify::Center, LineBreak::NoWrap),
            TextColor(Color::NONE),
            UiTransform::default(),
        ));
    }
}

/// Where a spark is, how large and how bright. Two in three fly from the
/// banner as it hits, the rest from the money as it has been counted.
fn spark(number: usize, clock: f32, paid: bool) -> Option<(Vec2, f32, f32)> {
    // The same number always gives the same spark.
    let any = |salt: f32| (((number as f32 + 1.0) * salt).sin() * 4375.85).rem_euclid(1.0);
    let late = number % 3 == 2;
    if late && !paid {
        return None;
    }
    let since = clock - if late { PAID } else { HIT };
    let life = mix(0.9, 1.9, any(12.99));
    if !(0.0..life).contains(&since) {
        return None;
    }
    let way = Vec2::from_angle(any(78.23) * TAU);
    let start = if late {
        Vec2::new(way.x * 60.0, MONEY_AT - BANNER_AT + way.y * 10.0)
    } else {
        Vec2::new(way.x * 150.0, way.y * 24.0)
    };
    // Thrown out, held back by the air, and falling a little.
    let speed = mix(180.0, 520.0, any(39.43)) * if late { 0.7 } else { 1.0 };
    let flown = speed * (1.0 - (-since * 3.0).exp()) / 3.0;
    let at = start + way * flown * Vec2::new(1.0, 0.7) + Vec2::Y * 45.0 * since * since;
    let left = 1.0 - since / life;
    let twinkle = 0.7 + 0.3 * (clock * 19.0 + number as f32).sin();
    Some((at, mix(0.5, 1.5, any(93.99)) * left.sqrt(), left * twinkle))
}

#[allow(clippy::type_complexity)]
pub fn show(
    triumph: Res<Triumph>,
    arcade: Res<Arcade>,
    mut parts: Query<(
        &TriumphPart,
        &mut Visibility,
        Option<&mut ImageNode>,
        Option<&mut BackgroundColor>,
        Option<(&mut Text, &mut TextColor)>,
        Option<&mut UiTransform>,
    )>,
) {
    let scene = triumph.0.as_ref().filter(|_| !arcade.open());
    let gold = |alpha: f32| Color::srgba(1.0, 0.76, 0.22, alpha.clamp(0.0, 1.0));
    for (part, mut visibility, image, background, words, transform) in &mut parts {
        let Some(Scene { clock, reward, .. }) = scene else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let (clock, reward) = (*clock, *reward);
        let paid = reward > 0;
        let on = shown(clock);
        let hit = flash(clock - HIT, 3.0);
        let count = if paid { flash(clock - PAID, 4.0) } else { 0.0 };
        let breath = 0.5 + 0.5 * (clock * 4.2).sin();
        let mut scale = Vec2::ONE;
        let mut aside = Vec2::ZERO;
        let mut turn = 0.0;
        let colour = match part {
            TriumphPart::Dusk => Color::srgba(0.07, 0.03, 0.0, 0.62 * on * ease(clock, 0.0, 0.25)),
            TriumphPart::Edges => gold(on * ease(clock, 0.0, 0.3) * (0.4 + 0.12 * breath + 0.3 * hit)),
            TriumphPart::Flash => {
                let light = 0.45 * flash(clock - HIT, 9.0) + 0.14 * flash(clock - PAID, 7.0) * f32::from(paid);
                Color::srgba(1.0, 0.9, 0.55, light)
            }
            TriumphPart::Glow => {
                scale = Vec2::splat(ease(clock, 0.0, 0.35) + 0.05 * breath + 0.3 * hit + 0.1 * count);
                gold(on * (0.6 + 0.12 * breath + 0.3 * hit))
            }
            TriumphPart::Rays(speed) => {
                scale = Vec2::splat(mix(0.3, 1.0, ease(clock, HIT - 0.1, 0.6)) + 0.12 * count);
                turn = clock * 0.55 * speed;
                Color::srgba(1.0, 0.86, 0.42, on * ease(clock, HIT - 0.05, 0.45) * (0.62 + 0.1 * breath + 0.28 * count))
            }
            TriumphPart::Ring => {
                let since = clock - HIT;
                scale = Vec2::new(1.0, 0.75) * (0.3 + 2.6 * (1.0 - flash(since, 3.0)));
                gold(if since < 0.0 { 0.0 } else { 0.9 * flash(since, 3.5) })
            }
            TriumphPart::Banner | TriumphPart::Shine => {
                // It hits the screen, trembles, and jumps once more with the money.
                let since = (clock - HIT).max(0.0);
                let near = 1.0 - ease(clock, 0.0, HIT);
                let shake = 6.0 * flash(clock - HIT, 6.0);
                scale = Vec2::splat(1.0 + 2.2 * near + 0.14 * flash(clock - HIT, 9.0) + 0.02 * since + 0.05 * count);
                aside = Vec2::new((clock * 83.0).sin(), (clock * 71.0).cos()) * shake;
                let alpha = on * ease(clock, 0.0, HIT * 0.8);
                Color::WHITE.with_alpha(alpha)
            }
            TriumphPart::MoneyGlow => {
                scale = Vec2::splat(0.8 + 0.4 * count + 0.05 * breath);
                gold(if paid { on * ease(clock, COUNTS - 0.15, COUNTS + 0.2) * (0.55 + 0.45 * count) } else { 0.0 })
            }
            TriumphPart::Money | TriumphPart::MoneyShadow => {
                let growing = ease(clock, COUNTS, PAID);
                scale = Vec2::splat(mix(0.75, 1.0, growing) + 0.45 * count);
                let alpha = if paid { on * ease(clock, COUNTS - 0.2, COUNTS) } else { 0.0 };
                if matches!(part, TriumphPart::Money) {
                    // White hot at the end, then gold.
                    Color::srgba(1.0, mix(0.84, 1.0, count), mix(0.26, 0.9, count), alpha)
                } else {
                    Color::srgba(0.16, 0.07, 0.0, alpha)
                }
            }
            TriumphPart::Spark(number) => match spark(*number, clock, paid) {
                Some((at, size, light)) => {
                    aside = at;
                    scale = Vec2::splat(size);
                    turn = clock * 1.5 + *number as f32;
                    Color::srgba(1.0, 0.9, 0.5, light * on)
                }
                None => Color::NONE,
            },
        };
        visibility.set_if_neq(if colour.alpha() > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(mut transform) = transform {
            transform.scale = scale;
            transform.translation = Val2::px(aside.x, aside.y);
            transform.rotation = Rot2::radians(turn);
        }
        if let Some(mut image) = image {
            image.color = colour;
            if matches!(part, TriumphPart::Shine) {
                // Once after the hit, and once the money is there.
                let since = if clock >= PAID { clock - PAID } else { clock - HIT - 0.25 };
                let frame = (since.max(0.0) / 0.55 * SHINE_FRAMES as f32) as usize;
                let top = frame.min(SHINE_FRAMES - 1) as f32 * BANNER.y;
                image.rect = Some(Rect::new(0.0, top, BANNER.x, top + BANNER.y));
            }
        } else if let Some((mut text, mut words)) = words {
            let amount = dollars(counted(clock, reward));
            if **text != amount {
                **text = amount;
            }
            words.0 = colour;
        } else if let Some(mut background) = background {
            background.0 = colour;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn times() -> impl Iterator<Item = f32> {
        (0..(END * 100.0) as i32 + 20).map(|step| step as f32 / 100.0)
    }

    #[test]
    fn the_money_counts_from_nothing_to_the_reward() {
        for reward in [0, 1, 50, 300, 900, 123_456, u32::MAX] {
            assert_eq!((counted(0.0, reward), counted(COUNTS, reward)), (0, 0));
            assert_eq!((counted(PAID, reward), counted(END, reward)), (reward, reward));
            let all: Vec<u32> = times().map(|at| counted(at, reward)).collect();
            assert!(all.windows(2).all(|pair| pair[0] <= pair[1]), "never back");
        }
        assert!(times().map(|at| counted(at, 900)).collect::<std::collections::HashSet<_>>().len() > 60);
        assert_eq!(dollars(0), "$0");
        assert_eq!(dollars(900), "$900");
        assert_eq!(dollars(1_000), "$1,000");
        assert_eq!(dollars(1_234_567), "$1,234,567");
    }

    #[test]
    fn the_town_is_quieter_only_for_the_jingle() {
        assert!((quiet(0.5) - DUCKED).abs() < 0.001 && (quiet(PAID) - DUCKED).abs() < 0.001);
        assert_eq!((quiet(LEAVES), quiet(END)), (0.0, 0.0));
        assert!(times().all(|at| (0.0..=DUCKED).contains(&quiet(at))));
        assert_eq!((shown(0.0), shown(END)), (1.0, 0.0));
    }

    #[test]
    fn sparks_fly_and_go_out() {
        for number in 0..SPARKS {
            assert!(spark(number, 0.0, true).is_none() && spark(number, END, true).is_none());
            let seen: Vec<_> = times().filter_map(|at| spark(number, at, true)).collect();
            assert!(seen.len() > 50, "{number}");
            assert!(seen.iter().all(|(at, size, light)| {
                at.length() < 500.0 && *size >= 0.0 && (0.0..=1.0).contains(light)
            }));
            assert!(number % 3 != 2 || spark(number, PAID + 0.1, false).is_none(), "no money, no sparks");
        }
        for name in ["rays", "glow", "ring", "spark", "shine"] {
            let file = crate::modelfmt::asset_root().join(format!("textures/reward_{name}.png"));
            assert!(file.is_file(), "{file:?}");
        }
    }

    fn town() -> App {
        let mut app = App::new();
        app.insert_resource(GameAudio::silent())
            .init_resource::<Time<Real>>()
            .init_resource::<Dialogs>()
            .init_resource::<Crime>()
            .init_resource::<Notices>()
            .init_resource::<Triumph>()
            .add_systems(Update, play);
        app
    }

    fn frames(app: &mut App, count: usize) {
        for _ in 0..count {
            app.world_mut().resource_mut::<Time<Real>>().advance_by(std::time::Duration::from_millis(50));
            app.update();
        }
    }

    #[test]
    fn it_waits_for_dialogs_and_ends_with_death() {
        let mut app = town();
        let uncounted = |app: &App| app.world().resource::<Triumph>().uncounted();
        let on = |app: &App| app.world().resource::<Triumph>().0.is_some();
        app.world_mut().resource_mut::<Notices>().pass(500);
        app.world_mut().resource_mut::<Dialogs>().say("Well done.");
        frames(&mut app, 200);
        assert_eq!(uncounted(&app), 500, "it has not begun");
        *app.world_mut().resource_mut::<Dialogs>() = Dialogs::default();
        frames(&mut app, 25);
        assert!((1..500).contains(&uncounted(&app)));
        frames(&mut app, 20);
        assert!(uncounted(&app) == 0 && on(&app));
        frames(&mut app, 60);
        assert!(!on(&app));
        // The next one starts from the beginning.
        app.world_mut().resource_mut::<Notices>().pass(300);
        frames(&mut app, 5);
        assert_eq!(uncounted(&app), 300);
        app.world_mut().resource_mut::<Crime>().health = 0.0;
        frames(&mut app, 1);
        assert!(!on(&app));
    }
}
