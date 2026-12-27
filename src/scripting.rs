//! Mods' scripts, written in Rhai (<https://rhai.rs>). The game calls a
//! mod's `on_start`, `on_new_game`, `on_step`, `on_key`, `on_enter_vehicle`,
//! `on_exit_vehicle` and `on_wasted` if its `main.rhai` has them; they call
//! back into the game through the functions registered in `register`.
//! `MODDING.md` lists them all.
//!
//! A script sees the game as it was at the start of the call (`View`) and
//! changes it through orders that are carried out after the call. Scripts
//! cannot reach files or the network, and each call has a limit on its work:
//! a script that breaks or runs too long is turned off, and the game goes on.

use std::sync::{Arc, Mutex, MutexGuard};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use rand::Rng;
use rhai::{CallFnOptions, Dynamic, Engine, Map, Scope, AST};

use crate::cities::City;
use crate::clock::Clock;
use crate::crime::{Crime, FULL_HEALTH};
use crate::dialog::Dialogs;
use crate::hud::Notices;
use crate::interiors::Place;
use crate::intro::Intro;
use crate::library::Library;
use crate::menu::MainMenu;
use crate::modelfmt::ModelCache;
use crate::player::{solid_at, CameraRig, Player, PlayerState};
use crate::progress::{Began, Progress};
use crate::steps::Stepped;
use crate::trainer::{put_player, summon, Near, Trainer};
use crate::vehicles::{DrivingState, Summoned, Vehicle, VehicleSpec};
use crate::weapons::WeaponState;
use crate::world::CollisionWorld;

/// Work allowed in one call; a loop that never ends stops here.
pub const OPERATIONS: u64 = 500_000;
const CALL_LEVELS: usize = 48;
const EXPRESSION_DEPTH: usize = 64;
const FUNCTION_EXPRESSION_DEPTH: usize = 32;
const STRING_SIZE: usize = 64 * 1024;
const ARRAY_SIZE: usize = 10_000;
const MAP_SIZE: usize = 10_000;
/// A message longer than this is cut short.
const MESSAGE_LENGTH: usize = 120;
/// Orders one call may give; more than this is surely a mistake.
const MOST_ORDERS: usize = 64;

/// The game as a script sees it during a call.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub money: i64,
    pub health: i64,
    pub armor: i64,
    pub wanted: i64,
    pub hour: i64,
    pub minute: i64,
    pub god: bool,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// The trainer's name for what the player drives, or "".
    pub vehicle: String,
    pub city: String,
    pub indoors: bool,
    pub steps: i64,
}

/// What a script asks for that is more than a number to change.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Message(String),
    Teleport(f32, f32),
    Spawn(&'static VehicleSpec),
    Weapons,
}

/// What the registered functions share with the game during a call.
#[derive(Default)]
struct Bridge {
    view: View,
    orders: Vec<Order>,
    /// The variables of the mod whose script runs.
    vars: Map,
}

type Shared = Arc<Mutex<Bridge>>;

fn lock(shared: &Shared) -> MutexGuard<'_, Bridge> {
    // A panic in a call leaves the bridge as it was; it is still fine to use.
    shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// One mod's script.
pub struct Script {
    pub mod_name: String,
    pub folder: String,
    ast: Option<AST>,
    vars: Map,
    /// Why it was turned off.
    pub error: Option<String>,
}

impl Script {
    pub fn running(&self) -> bool {
        self.ast.is_some() && self.error.is_none()
    }

    fn has(&self, name: &str, params: usize) -> bool {
        self.ast
            .as_ref()
            .is_some_and(|ast| ast.iter_functions().any(|function| function.name == name && function.params.len() == params))
    }
}

/// The scripts of all mods that are turned on, and the engine that runs them.
#[derive(Resource)]
pub struct Scripts {
    engine: Engine,
    shared: Shared,
    pub scripts: Vec<Script>,
    /// Messages to show: about scripts that were turned off.
    pub troubles: Vec<String>,
}

impl Default for Scripts {
    fn default() -> Self {
        let shared = Shared::default();
        Self { engine: engine(&shared), shared, scripts: Vec::new(), troubles: Vec::new() }
    }
}

impl Scripts {
    /// The scripts of the mods that are turned on.
    pub fn from_mods() -> Self {
        let mut scripts = Self::default();
        for found in crate::mods::active() {
            if let Some(source) = &found.script {
                scripts.load(&found.name, &found.folder, source);
            }
        }
        scripts
    }

    /// Compiles a script and runs what it does outside its functions.
    pub fn load(&mut self, mod_name: &str, folder: &str, source: &str) {
        let mut script =
            Script { mod_name: mod_name.to_string(), folder: folder.to_string(), ast: None, vars: Map::new(), error: None };
        match self.engine.compile(source) {
            Ok(ast) => script.ast = Some(ast),
            Err(error) => script.error = Some(format!("{error}")),
        }
        self.scripts.push(script);
        let index = self.scripts.len() - 1;
        if self.scripts[index].error.is_some() {
            self.turned_off(index);
            return;
        }
        let ast = self.scripts[index].ast.clone().expect("compiled");
        let vars = std::mem::take(&mut self.scripts[index].vars);
        lock(&self.shared).vars = vars;
        let result = self.engine.run_ast_with_scope(&mut Scope::new(), &ast);
        self.scripts[index].vars = std::mem::take(&mut lock(&self.shared).vars);
        // What it did there waits for the first call, when the game can take it.
        if let Err(error) = result {
            self.scripts[index].error = Some(format!("{error}"));
            self.turned_off(index);
        }
    }

    fn turned_off(&mut self, index: usize) {
        let script = &self.scripts[index];
        let error = script.error.clone().unwrap_or_default();
        error!("mod {} ({}): its script is turned off: {error}", script.mod_name, script.folder);
        crate::mods::report_trouble(&script.folder, &first_line(&error));
        self.troubles.push(format!("MOD {}: SCRIPT ERROR, TURNED OFF", script.mod_name.to_uppercase()));
    }

    /// Calls a function in every running script that has it, with the game as
    /// it is in `view`, and returns the changed view and the orders.
    pub fn call(&mut self, view: View, name: &str, args: Vec<Dynamic>) -> (View, Vec<Order>) {
        let count = args.len();
        {
            let mut bridge = lock(&self.shared);
            bridge.view = view;
            bridge.orders.clear();
        }
        for index in 0..self.scripts.len() {
            if !self.scripts[index].running() || !self.scripts[index].has(name, count) {
                continue;
            }
            let ast = self.scripts[index].ast.clone().expect("running");
            let vars = std::mem::take(&mut self.scripts[index].vars);
            lock(&self.shared).vars = vars;
            let options = CallFnOptions::new().eval_ast(false).rewind_scope(true);
            let result = self.engine.call_fn_with_options::<Dynamic>(
                options,
                &mut Scope::new(),
                &ast,
                name,
                args.clone(),
            );
            self.scripts[index].vars = std::mem::take(&mut lock(&self.shared).vars);
            if let Err(error) = result {
                self.scripts[index].error = Some(format!("{name}: {error}"));
                self.turned_off(index);
            }
        }
        let mut bridge = lock(&self.shared);
        (std::mem::take(&mut bridge.view), std::mem::take(&mut bridge.orders))
    }

    pub fn any(&self) -> bool {
        self.scripts.iter().any(Script::running)
    }
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or("").trim().to_string()
}

/// The key's name for scripts: "K", "5", "F5", "SPACE", "NUMPAD1", "LEFT".
pub fn key_name(key: KeyCode) -> String {
    let name = format!("{key:?}");
    let name = name
        .strip_prefix("Key")
        .or_else(|| name.strip_prefix("Digit"))
        .or_else(|| name.strip_prefix("Arrow"))
        .unwrap_or(&name);
    name.to_uppercase()
}

fn engine(shared: &Shared) -> Engine {
    let mut engine = Engine::new();
    engine
        .set_max_operations(OPERATIONS)
        .set_max_call_levels(CALL_LEVELS)
        .set_max_expr_depths(EXPRESSION_DEPTH, FUNCTION_EXPRESSION_DEPTH)
        .set_max_string_size(STRING_SIZE)
        .set_max_array_size(ARRAY_SIZE)
        .set_max_map_size(MAP_SIZE)
        .set_max_modules(0)
        .set_module_resolver(rhai::module_resolvers::DummyModuleResolver::new());
    engine.disable_symbol("eval");
    engine.on_print(|text| info!("[mod script] {text}"));
    engine.on_debug(|text, source, at| info!("[mod script] {} {at:?}: {text}", source.unwrap_or("")));
    register(&mut engine, shared);
    engine
}

/// The game's functions for scripts.
fn register(engine: &mut Engine, shared: &Shared) {
    macro_rules! with {
        (|$bridge:ident $(, $arg:ident : $ty:ty)*| $body:expr) => {{
            let shared = shared.clone();
            move |$($arg: $ty),*| {
                let mut $bridge = lock(&shared);
                #[allow(unused_mut)]
                let $bridge = &mut *$bridge;
                $body
            }
        }};
    }
    fn order(bridge: &mut Bridge, order: Order) {
        if bridge.orders.len() < MOST_ORDERS {
            bridge.orders.push(order);
        }
    }
    let clamp_money = |amount: i64| amount.clamp(0, u32::MAX as i64);
    let clamp_life = |amount: f64| (amount.clamp(0.0, FULL_HEALTH as f64)).round() as i64;

    engine.register_fn("message", with!(|bridge, text: &str| {
        let text: String = text.chars().take(MESSAGE_LENGTH).collect();
        order(bridge, Order::Message(text));
    }));

    engine.register_fn("money", with!(|bridge| bridge.view.money));
    engine.register_fn("set_money", with!(|bridge, amount: i64| bridge.view.money = clamp_money(amount)));
    engine.register_fn("set_money", with!(|bridge, amount: f64| bridge.view.money = clamp_money(amount as i64)));
    engine.register_fn("give_money", with!(|bridge, amount: i64| {
        bridge.view.money = clamp_money(bridge.view.money.saturating_add(amount));
    }));
    engine.register_fn("give_money", with!(|bridge, amount: f64| {
        bridge.view.money = clamp_money(bridge.view.money.saturating_add(amount as i64));
    }));

    engine.register_fn("health", with!(|bridge| bridge.view.health));
    engine.register_fn("set_health", with!(|bridge, amount: i64| bridge.view.health = clamp_life(amount as f64)));
    engine.register_fn("set_health", with!(|bridge, amount: f64| bridge.view.health = clamp_life(amount)));
    engine.register_fn("armor", with!(|bridge| bridge.view.armor));
    engine.register_fn("set_armor", with!(|bridge, amount: i64| bridge.view.armor = clamp_life(amount as f64)));
    engine.register_fn("set_armor", with!(|bridge, amount: f64| bridge.view.armor = clamp_life(amount)));

    engine.register_fn("wanted", with!(|bridge| bridge.view.wanted));
    engine.register_fn("set_wanted", with!(|bridge, stars: i64| bridge.view.wanted = stars.clamp(0, crate::crime::MAYHEM as i64)));

    engine.register_fn("hour", with!(|bridge| bridge.view.hour));
    engine.register_fn("minute", with!(|bridge| bridge.view.minute));
    engine.register_fn("set_time", with!(|bridge, hour: i64, minute: i64| {
        bridge.view.hour = hour.rem_euclid(24);
        bridge.view.minute = minute.rem_euclid(60);
    }));

    engine.register_fn("god", with!(|bridge| bridge.view.god));
    engine.register_fn("set_god", with!(|bridge, on: bool| bridge.view.god = on));

    engine.register_fn("player_x", with!(|bridge| bridge.view.x));
    engine.register_fn("player_y", with!(|bridge| bridge.view.y));
    engine.register_fn("player_z", with!(|bridge| bridge.view.z));
    engine.register_fn("city", with!(|bridge| bridge.view.city.clone()));
    engine.register_fn("indoors", with!(|bridge| bridge.view.indoors));
    engine.register_fn("vehicle", with!(|bridge| bridge.view.vehicle.clone()));
    engine.register_fn("steps", with!(|bridge| bridge.view.steps));

    engine.register_fn("teleport", with!(|bridge, x: f64, y: f64| teleport(bridge, x, y)));
    engine.register_fn("teleport", with!(|bridge, x: i64, y: i64| teleport(bridge, x as f64, y as f64)));
    fn teleport(bridge: &mut Bridge, x: f64, y: f64) -> bool {
        let at = Vec2::new(x as f32, y as f32);
        let here = Vec2::new(bridge.view.x as f32, bridge.view.y as f32);
        let [low, high] = City::at(here).bounds();
        let inside = at.is_finite() && at.cmpge(low).all() && at.cmple(high).all();
        let allowed = bridge.view.vehicle.is_empty() && !bridge.view.indoors && inside;
        if allowed {
            order(bridge, Order::Teleport(at.x, at.y));
            (bridge.view.x, bridge.view.y) = (x, y);
        }
        allowed
    }

    engine.register_fn("spawn_vehicle", with!(|bridge, name: &str| {
        match VehicleSpec::named(name) {
            Some(spec) if !bridge.view.indoors => {
                order(bridge, Order::Spawn(spec));
                true
            }
            _ => false,
        }
    }));
    engine.register_fn("give_all_weapons", with!(|bridge| order(bridge, Order::Weapons)));

    engine.register_fn("set_var", with!(|bridge, key: &str, value: Dynamic| {
        if bridge.vars.len() < MAP_SIZE || bridge.vars.contains_key(key) {
            bridge.vars.insert(key.into(), value);
        }
    }));
    engine.register_fn("get_var", with!(|bridge, key: &str| bridge.vars.get(key).cloned().unwrap_or(Dynamic::UNIT)));
    engine.register_fn("has_var", with!(|bridge, key: &str| bridge.vars.contains_key(key)));

    engine.register_fn("random", |low: i64, high: i64| {
        let (low, high) = (low.min(high), low.max(high));
        rand::thread_rng().gen_range(low..=high)
    });
    engine.register_fn("random_float", || rand::thread_rng().gen_range(0.0..1.0f64));
}

/// What the scripts are waiting for.
#[derive(Resource, Default)]
pub struct ScriptState {
    /// `Began::count` of the game they last saw start.
    started: u64,
    keys: Vec<String>,
    /// What the player drove in the last step, and whether they were alive.
    driving: Option<String>,
    alive: bool,
    steps: i64,
}

/// Keys pressed while playing wait here for the next step.
pub fn collect_keys(
    keys: Res<ButtonInput<KeyCode>>,
    scripts: Res<Scripts>,
    dialogs: Res<Dialogs>,
    menu: Res<MainMenu>,
    intro: Res<Intro>,
    mut state: ResMut<ScriptState>,
) {
    if !scripts.any() || dialogs.busy() || menu.is_open() || !intro.is_over() {
        return;
    }
    for key in keys.get_just_pressed() {
        if state.keys.len() < 32 {
            state.keys.push(key_name(*key));
        }
    }
}

#[derive(SystemParam)]
pub struct Game<'w, 's> {
    commands: Commands<'w, 's>,
    library: Library<'w>,
    cache: Res<'w, ModelCache>,
    collision: Res<'w, CollisionWorld>,
    place: Res<'w, Place>,
    progress: Res<'w, Progress>,
    clock: ResMut<'w, Clock>,
    crime: ResMut<'w, Crime>,
    weapons: ResMut<'w, WeaponState>,
    player: ResMut<'w, PlayerState>,
    camera: ResMut<'w, CameraRig>,
    driving: Res<'w, DrivingState>,
    trainer: ResMut<'w, Trainer>,
    notices: ResMut<'w, Notices>,
    vehicles: Query<'w, 's, (Entity, &'static Vehicle, Option<&'static Summoned>)>,
    body: Query<'w, 's, &'static mut Stepped, With<Player>>,
}

impl Game<'_, '_> {
    fn driven(&self) -> Option<String> {
        let active = self.driving.active?;
        self.vehicles.get(active).ok().map(|(_, vehicle, _)| vehicle.spec.label())
    }

    fn view(&self, steps: i64) -> View {
        View {
            money: self.crime.money as i64,
            health: self.crime.health.round() as i64,
            armor: self.crime.armor.round() as i64,
            wanted: self.crime.wanted as i64,
            hour: self.clock.hours as i64,
            minute: self.clock.minutes as i64,
            god: self.crime.god,
            x: self.player.x as f64,
            y: self.player.y as f64,
            z: self.player.z as f64,
            vehicle: self.driven().unwrap_or_default(),
            city: self.progress.city.name().to_string(),
            indoors: self.place.indoors(),
            steps,
        }
    }

    /// Carries out what the scripts changed and asked for.
    fn apply(&mut self, before: &View, after: View, orders: Vec<Order>) {
        if after.money != before.money {
            self.crime.money = after.money.clamp(0, u32::MAX as i64) as u32;
        }
        if after.health != before.health && self.crime.alive() {
            // Setting health to 0 does not kill: that is the game's to do.
            self.crime.health = (after.health.clamp(1, FULL_HEALTH as i64)) as f32;
        }
        if after.armor != before.armor {
            self.crime.armor = after.armor.clamp(0, FULL_HEALTH as i64) as f32;
        }
        if after.wanted != before.wanted {
            self.crime.set_wanted(after.wanted.clamp(0, crate::crime::MAYHEM as i64) as u8);
        }
        if (after.hour, after.minute) != (before.hour, before.minute) {
            self.clock.set(after.hour.rem_euclid(24) as u32, after.minute.rem_euclid(60) as u32);
        }
        if after.god != before.god {
            self.crime.god = after.god;
        }
        for order in orders {
            match order {
                Order::Message(text) => self.notices.message(text),
                Order::Teleport(x, y) => {
                    let at = Vec2::new(x, y);
                    let free = self.driving.active.is_none()
                        && !self.place.indoors()
                        && City::at(at) == City::at(self.player.position())
                        && !solid_at(&self.collision, at.x, at.y, 6.0);
                    if free {
                        let facing = self.player.dir;
                        put_player(&mut self.player, &mut self.camera, &mut self.body, at, facing);
                    } else {
                        warn!("a mod's script cannot teleport the player to {at}: it is not open ground");
                    }
                }
                Order::Spawn(spec) => {
                    let near = Near {
                        collision: &self.collision,
                        indoors: self.place.indoors(),
                        player: &self.player,
                        driving: &self.driving,
                    };
                    let made = summon(
                        &mut self.commands,
                        (&mut self.library, &self.cache),
                        &mut self.trainer,
                        spec,
                        near,
                        &self.vehicles,
                    );
                    if let Err(why) = made {
                        warn!("a mod's script cannot spawn {}: {why}", spec.label());
                    }
                }
                Order::Weapons => self.weapons.arm_fully(),
            }
        }
    }
}

/// One step of every script: the game starting, keys, getting in and out,
/// being wasted, and `on_step`.
pub fn run_scripts(
    mut scripts: ResMut<Scripts>,
    mut state: ResMut<ScriptState>,
    began: Res<Began>,
    intro: Res<Intro>,
    menu: Res<MainMenu>,
    mut game: Game,
) {
    for trouble in std::mem::take(&mut scripts.troubles) {
        game.notices.message(trouble);
    }
    if !scripts.any() || menu.is_open() || !intro.is_over() {
        return;
    }
    state.steps += 1;
    let steps = state.steps;
    let call = |scripts: &mut Scripts, game: &mut Game, name: &str, args: Vec<Dynamic>| {
        let before = game.view(steps);
        let (after, orders) = scripts.call(before.clone(), name, args);
        game.apply(&before, after, orders);
    };
    if state.started != began.count {
        state.started = began.count;
        state.driving = game.driven();
        state.alive = game.crime.alive();
        if began.new {
            call(&mut scripts, &mut game, "on_new_game", vec![]);
        }
        call(&mut scripts, &mut game, "on_start", vec![]);
    }
    for key in std::mem::take(&mut state.keys) {
        call(&mut scripts, &mut game, "on_key", vec![key.into()]);
    }
    let driving = game.driven();
    if driving != state.driving {
        if let Some(old) = state.driving.take() {
            call(&mut scripts, &mut game, "on_exit_vehicle", vec![old.into()]);
        }
        if let Some(new) = driving.clone() {
            call(&mut scripts, &mut game, "on_enter_vehicle", vec![new.into()]);
        }
        state.driving = driving;
    }
    // Not while a friend can still help.
    let alive = game.crime.alive() || game.crime.is_down();
    if state.alive && !alive {
        call(&mut scripts, &mut game, "on_wasted", vec![]);
    }
    state.alive = alive;
    call(&mut scripts, &mut game, "on_step", vec![]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(source: &str) -> Scripts {
        let mut scripts = Scripts::default();
        scripts.load("Test", "test", source);
        scripts
    }

    fn view() -> View {
        View { money: 300, health: 100, hour: 8, x: 100.0, y: 200.0, city: "Seaside City".into(), ..default() }
    }

    #[test]
    fn a_script_gives_money() {
        let mut scripts = host("fn on_start() { give_money(1000); message(`You have $${money()}`); }");
        let (after, orders) = scripts.call(view(), "on_start", vec![]);
        assert_eq!(after.money, 1300);
        assert_eq!(orders, [Order::Message("You have $1300".into())]);
        // Money never goes below nothing.
        let mut scripts = host("fn on_start() { give_money(-5000); }");
        assert_eq!(scripts.call(view(), "on_start", vec![]).0.money, 0);
    }

    #[test]
    fn an_endless_script_is_stopped() {
        let mut scripts = host("fn on_step() { loop { } }\nfn on_start() { set_money(1); }");
        let started = std::time::Instant::now();
        let (after, _) = scripts.call(view(), "on_step", vec![]);
        assert!(started.elapsed().as_secs() < 5);
        assert_eq!(after, view(), "nothing changed");
        assert!(!scripts.scripts[0].running());
        assert!(scripts.scripts[0].error.as_ref().unwrap().contains("on_step"));
        assert_eq!(scripts.troubles, ["MOD TEST: SCRIPT ERROR, TURNED OFF"]);
        // Turned off, it does nothing more.
        assert_eq!(scripts.call(view(), "on_start", vec![]).0.money, 300);
    }

    #[test]
    fn a_broken_script_is_turned_off_and_others_go_on() {
        let mut scripts = Scripts::default();
        scripts.load("Broken", "broken", "fn on_start( {");
        scripts.load("Fine", "fine", "fn on_start() { give_money(1); }");
        scripts.load("Throws", "throws", "fn on_start() { throw \"oops\"; }");
        let (after, _) = scripts.call(view(), "on_start", vec![]);
        assert_eq!(after.money, 301);
        let running: Vec<bool> = scripts.scripts.iter().map(Script::running).collect();
        assert_eq!(running, [false, true, false]);
        assert_eq!(scripts.troubles.len(), 2);
    }

    #[test]
    fn vars_last_between_calls() {
        let mut scripts = host(
            "set_var(\"count\", 10);\n\
             fn on_step() { set_var(\"count\", get_var(\"count\") + 1); }\n\
             fn on_key(key) { if key == \"K\" { set_money(get_var(\"count\")); } }",
        );
        for _ in 0..5 {
            scripts.call(view(), "on_step", vec![]);
        }
        let (after, _) = scripts.call(view(), "on_key", vec!["K".into()]);
        assert_eq!(after.money, 15);
        let (after, _) = scripts.call(view(), "on_key", vec!["J".into()]);
        assert_eq!(after.money, 300);
        // Each mod has its own.
        scripts.load("Other", "other", "fn on_key(key) { give_money(if has_var(\"count\") { 1000 } else { 1 }); }");
        let (after, _) = scripts.call(view(), "on_key", vec!["J".into()]);
        assert_eq!(after.money, 301);
    }

    #[test]
    fn scripts_cannot_reach_files() {
        let scripts = host("import \"secrets\" as s;\nfn on_start() {}");
        assert!(!scripts.scripts[0].running());
        let mut scripts = host("fn on_start() { eval(\"set_money(5)\"); }");
        assert_eq!(scripts.call(view(), "on_start", vec![]).0.money, 300);
        assert!(!scripts.scripts[0].running());
    }

    #[test]
    fn what_scripts_may_ask_for() {
        let mut scripts = host(
            "fn on_start() {\n\
               set_health(250); set_armor(-3); set_wanted(9); set_time(25, 70); set_god(true);\n\
               if !teleport(150, 250) { throw \"refused\"; }\n\
               if teleport(-30000.0, 250.0) { throw \"another town\"; }\n\
               if !spawn_vehicle(\"mustang (cl3)\") { throw \"no Mustang\"; }\n\
               if spawn_vehicle(\"Flying Saucer\") { throw \"a saucer\"; }\n\
               give_all_weapons();\n\
               let r = random(5, 1); if r < 1 || r > 5 { throw \"random\"; }\n\
               if player_x() != 150.0 { throw \"moved\"; }\n\
             }",
        );
        let (after, orders) = scripts.call(view(), "on_start", vec![]);
        assert!(scripts.scripts[0].running(), "{:?}", scripts.scripts[0].error);
        assert_eq!((after.health, after.armor, after.wanted), (100, 0, 6));
        assert_eq!((after.hour, after.minute, after.god), (1, 10, true));
        assert_eq!(
            orders,
            [Order::Teleport(150.0, 250.0), Order::Spawn(&crate::vehicles::MUSTANG), Order::Weapons]
        );
        // At the wheel there is no teleporting; indoors, no vehicles.
        let mut scripts = host("fn on_start() { if teleport(1, 1) || spawn_vehicle(\"Lowrider\") { throw \"no\"; } }");
        let driving = View { vehicle: "Lowrider".into(), indoors: true, ..view() };
        scripts.call(driving, "on_start", vec![]);
        assert!(scripts.scripts[0].running(), "{:?}", scripts.scripts[0].error);
    }

    #[test]
    fn the_example_mod_works() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/mods");
        let mods = crate::mods::scan(&dir);
        let hello = mods.iter().find(|found| found.folder == "hello").expect("the example mod");
        assert!(hello.problems.is_empty(), "{:?}", hello.problems);
        assert_eq!((hello.name.as_str(), hello.contents().as_str()), ("Hello Mod", "FILES, TUNING, SCRIPT"));
        assert!(hello.tuning[0].0.is(&crate::vehicles::MUSTANG));
        let game = std::path::Path::new("game");
        let paint = crate::mods::find_file(&mods, game, "textures/s_tex_heli1_0.png");
        assert!(paint.starts_with(dir.join("hello")));
        let mut scripts = Scripts::default();
        scripts.load(&hello.name, &hello.folder, hello.script.as_deref().unwrap());
        let (after, _) = scripts.call(view(), "on_new_game", vec![]);
        assert_eq!(after.money, 800);
        let (_, orders) = scripts.call(view(), "on_start", vec![]);
        assert!(matches!(&orders[..], [Order::Message(text)] if text.contains("Seaside City")), "{orders:?}");
        scripts.call(view(), "on_key", vec!["F5".into()]);
        let (after, orders) = scripts.call(view(), "on_key", vec!["F5".into()]);
        assert_eq!(after.money, 1300);
        assert_eq!(orders, [Order::Message("+$1,000 (2 times so far)".into())]);
        let (_, orders) = scripts.call(view(), "on_key", vec!["F6".into()]);
        assert_eq!(orders, [Order::Spawn(&crate::vehicles::HELICOPTER)]);
        let (after, _) = scripts.call(view(), "on_key", vec!["F7".into()]);
        assert_eq!((after.hour, after.minute), (12, 0));
        let (after, _) = scripts.call(view(), "on_wasted", vec![]);
        assert_eq!(after.money, 500);
        assert!(scripts.scripts[0].running(), "{:?}", scripts.scripts[0].error);
    }

    #[test]
    fn key_names() {
        assert_eq!(key_name(KeyCode::KeyK), "K");
        assert_eq!(key_name(KeyCode::Digit5), "5");
        assert_eq!(key_name(KeyCode::F5), "F5");
        assert_eq!(key_name(KeyCode::Space), "SPACE");
        assert_eq!(key_name(KeyCode::Numpad1), "NUMPAD1");
        assert_eq!(key_name(KeyCode::ArrowLeft), "LEFT");
    }
}
