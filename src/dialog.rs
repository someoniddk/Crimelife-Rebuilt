//! Conversations, yes-or-no questions and menus. The game stands still while
//! one of them is open, as it does behind the original's message boxes.

use bevy::prelude::*;
use std::collections::VecDeque;

use crate::audio::{GameAudio, Sfx};
use crate::controls::Doing;
use crate::settings::Settings;
use crate::steps::Presses;

/// Whatever the game may ask the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    SkipIntro,
    RetryMission,
    StartRace,
    RetryRace,
    StartJob,
    CancelJob,
    BuyHouse(usize),
    /// Torina City's second house.
    BuySecondHouse,
    BuyWeapon(usize),
    /// A ware picked from the dealer's list.
    OrderWeapon(usize),
    BuyBurger,
    BuyCar(usize),
    Save,
    Dress,
    Bowl,
    BowlAgain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    Achievements,
    Computer,
    CarShop,
    Wardrobe,
    /// What the dealer of Weapon-Nation sells.
    GunShop,
}

#[derive(Clone, Default)]
pub struct Row {
    pub picture: Option<String>,
    pub title: String,
    pub detail: String,
}

pub struct Menu {
    pub kind: MenuKind,
    pub title: String,
    pub rows: Vec<Row>,
    pub cursor: usize,
}

/// What the player did in a menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Picked(usize),
    /// Left or right on a row.
    Turned(usize, i32),
    Closed,
}

enum Page {
    Message(String),
    Question(Question, String),
}

#[derive(Resource, Default)]
pub struct Dialogs {
    pages: VecDeque<Page>,
    answers: Vec<(Question, bool)>,
    menu: Option<Menu>,
    choices: Vec<(MenuKind, Choice)>,
    /// The big map covers the screen; see `townmap.rs`.
    pub map: bool,
    /// The main menu covers everything; see `menu.rs`.
    main_menu: bool,
}

impl Dialogs {
    pub fn say(&mut self, text: impl Into<String>) {
        self.pages.push_back(Page::Message(text.into()));
    }

    pub fn ask(&mut self, question: Question, text: impl Into<String>) {
        self.pages.push_back(Page::Question(question, text.into()));
    }

    pub fn open(&mut self, menu: Menu) {
        self.menu = Some(menu);
    }

    /// The menu on screen, to change what its rows say.
    pub fn menu(&mut self, kind: MenuKind) -> Option<&mut Menu> {
        self.menu.as_mut().filter(|menu| menu.kind == kind)
    }

    pub fn showing(&self, kind: MenuKind) -> bool {
        self.menu.as_ref().is_some_and(|menu| menu.kind == kind)
    }

    /// The answer to a question, once.
    pub fn answer(&mut self, question: Question) -> Option<bool> {
        let index = self.answers.iter().position(|answer| answer.0 == question)?;
        Some(self.answers.remove(index).1)
    }

    /// The answer to any question of a kind, with the question.
    pub fn answer_to<T>(&mut self, pick: impl Fn(Question) -> Option<T>) -> Option<(T, bool)> {
        let index = self.answers.iter().position(|answer| pick(answer.0).is_some())?;
        let (question, yes) = self.answers.remove(index);
        Some((pick(question)?, yes))
    }

    pub fn choice(&mut self, kind: MenuKind) -> Option<Choice> {
        let index = self.choices.iter().position(|choice| choice.0 == kind)?;
        Some(self.choices.remove(index).1)
    }

    pub fn busy(&self) -> bool {
        !self.pages.is_empty() || self.menu.is_some() || self.map || self.main_menu
    }

    /// Whether the main menu is on, or was until this frame.
    pub fn menu_open(&self) -> bool {
        self.main_menu
    }

    pub fn set_menu_open(&mut self, open: bool) {
        self.main_menu = open;
    }

    fn confirm(&mut self, yes: bool) {
        match self.pages.front() {
            Some(Page::Question(question, _)) => {
                self.answers.push((*question, yes));
                self.pages.pop_front();
            }
            Some(Page::Message(_)) if yes => {
                self.pages.pop_front();
            }
            _ => {}
        }
    }
}

/// Run condition for everything that stands still behind a dialog.
pub fn playing(dialogs: Res<Dialogs>) -> bool {
    !dialogs.busy()
}

/// Keys that belong to an open dialog. Runs before anything else sees them.
pub fn read_keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut doing: ResMut<Doing>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut presses: ResMut<Presses>,
    audio: Res<GameAudio>,
    mut dialogs: ResMut<Dialogs>,
) {
    if !dialogs.busy() {
        return;
    }
    *presses = Presses::default();
    if dialogs.map || dialogs.main_menu {
        return;
    }
    let pressed = |choices: &[KeyCode]| choices.iter().any(|key| keys.just_pressed(*key));
    let yes = pressed(&[KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::KeyY]);
    let on = yes || pressed(&[KeyCode::KeyE, KeyCode::Space]);
    let no = pressed(&[KeyCode::KeyN, KeyCode::Backspace]);
    let leave = no || pressed(&[KeyCode::KeyF]);
    let up = pressed(&[KeyCode::KeyW, KeyCode::ArrowUp]);
    let down = pressed(&[KeyCode::KeyS, KeyCode::ArrowDown]);
    let left = pressed(&[KeyCode::KeyA, KeyCode::ArrowLeft]);
    let right = pressed(&[KeyCode::KeyD, KeyCode::ArrowRight]);
    let clicked = mouse.just_pressed(MouseButton::Left);

    let message = matches!(dialogs.pages.front(), Some(Page::Message(_)));
    let mut heard = None;
    if message && (on || clicked) {
        heard = Some(Sfx::MenuPick);
        dialogs.confirm(true);
    } else if !message && !dialogs.pages.is_empty() {
        if yes || no {
            heard = Some(if yes { Sfx::MenuPick } else { Sfx::MenuLeave });
            dialogs.confirm(yes);
        }
    } else if let Some(menu) = &mut dialogs.menu {
        let (kind, rows) = (menu.kind, menu.rows.len().max(1));
        if up {
            menu.cursor = (menu.cursor + rows - 1) % rows;
        }
        if down {
            menu.cursor = (menu.cursor + 1) % rows;
        }
        let cursor = menu.cursor;
        if up || down || left || right {
            heard = Some(Sfx::MenuMove);
        }
        if left || right {
            let way = if right { 1 } else { -1 };
            dialogs.choices.push((kind, Choice::Turned(cursor, way)));
        }
        if leave {
            heard = Some(Sfx::MenuLeave);
            dialogs.menu = None;
            dialogs.choices.push((kind, Choice::Closed));
        } else if on {
            heard = Some(Sfx::MenuPick);
            dialogs.choices.push((kind, Choice::Picked(cursor)));
        }
    }
    if let Some(sound) = heard {
        audio.play(sound);
    }
    // Nobody jumps or shoots because of a key that closed a dialog.
    doing.clear();
    mouse.clear_just_pressed(MouseButton::Left);
}

/// Closes a menu from outside, for example after a purchase.
pub fn close(dialogs: &mut Dialogs) {
    dialogs.menu = None;
}

const VISIBLE_ROWS: usize = 6;

#[derive(Component, Clone, Copy)]
pub(crate) enum DialogPart {
    Box,
    Text,
    Keys,
    MenuBox,
    MenuTitle,
    MenuKeys,
    Row(usize),
    Picture(usize),
    Title(usize),
    Detail(usize),
}

pub fn setup_dialogs(mut commands: Commands) {
    let text = |size: f32, colour: Color| {
        (
            Text::default(),
            TextFont {
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(colour),
        )
    };
    let pale = Color::srgb(1.0, 0.97, 0.86);
    let gold = Color::srgb(1.0, 0.80, 0.25);
    let dim = Color::srgb(0.62, 0.62, 0.66);
    let panel = |width: f32| Node {
        width: Val::Px(width),
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(8.0),
        padding: UiRect::all(Val::Px(14.0)),
        border: UiRect::all(Val::Px(1.0)),
        ..default()
    };
    let colours = (
        BackgroundColor(Color::srgba(0.03, 0.03, 0.05, 0.94)),
        BorderColor::all(Color::srgba(1.0, 0.80, 0.25, 0.55)),
    );

    // The panel sits in the middle of a strip along the lower edge.
    commands
        .spawn((
            ZIndex(20),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                bottom: Val::Px(38.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|strip| {
            strip
                .spawn((DialogPart::Box, Visibility::Hidden, panel(430.0), colours))
                .with_children(|panel| {
                    panel.spawn((DialogPart::Text, text(14.0, pale)));
                    panel.spawn((DialogPart::Keys, text(10.0, gold)));
                });
        });

    commands
        .spawn((
            DialogPart::MenuBox,
            Visibility::Hidden,
            ZIndex(19),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(20.0),
                top: Val::Px(30.0),
                ..panel(390.0)
            },
            colours,
        ))
        .with_children(|panel| {
            panel.spawn((DialogPart::MenuTitle, text(18.0, gold)));
            for slot in 0..VISIBLE_ROWS {
                panel
                    .spawn((
                        DialogPart::Row(slot),
                        BackgroundColor(Color::NONE),
                        Node {
                            width: Val::Percent(100.0),
                            column_gap: Val::Px(10.0),
                            padding: UiRect::all(Val::Px(4.0)),
                            align_items: AlignItems::Center,
                            ..default()
                        },
                    ))
                    .with_children(|row| {
                        row.spawn((DialogPart::Picture(slot), ImageNode::default(), Node {
                            height: Val::Px(40.0),
                            ..default()
                        }));
                        row.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            flex_shrink: 1.0,
                            ..default()
                        })
                        .with_children(|words| {
                            words.spawn((DialogPart::Title(slot), text(13.0, pale)));
                            words.spawn((DialogPart::Detail(slot), text(10.5, dim)));
                        });
                    });
            }
            panel.spawn((DialogPart::MenuKeys, text(10.0, gold)));
        });
}

/// First row on screen so that the cursor is visible.
fn first_row(cursor: usize, rows: usize) -> usize {
    cursor
        .saturating_sub(VISIBLE_ROWS / 2)
        .min(rows.saturating_sub(VISIBLE_ROWS))
}

#[allow(clippy::type_complexity)]
pub fn show_dialogs(
    dialogs: Res<Dialogs>,
    settings: Res<Settings>,
    server: Res<AssetServer>,
    mut parts: Query<(
        &DialogPart,
        &mut Node,
        &mut Visibility,
        Option<&mut Text>,
        Option<&mut ImageNode>,
        Option<&mut BackgroundColor>,
    )>,
) {
    if !dialogs.is_changed() && !settings.is_changed() {
        return;
    }
    let page = dialogs.pages.front();
    let menu = dialogs.menu.as_ref();
    let first = menu.map_or(0, |menu| first_row(menu.cursor, menu.rows.len()));
    let row = |slot: usize| menu.and_then(|menu| menu.rows.get(first + slot));
    for (part, mut node, mut visibility, text, image, background) in &mut parts {
        let say = |message: String| {
            if let Some(mut text) = text {
                if **text != message {
                    **text = message;
                }
            }
        };
        let show = |visible| if visible { Visibility::Inherited } else { Visibility::Hidden };
        let mut fold = |visible| {
            let display = if visible { Display::Flex } else { Display::None };
            if node.display != display {
                node.display = display;
            }
        };
        match *part {
            DialogPart::Box => {
                visibility.set_if_neq(show(page.is_some()));
            }
            DialogPart::Text => say(match page {
                Some(Page::Message(text) | Page::Question(_, text)) => settings.fill(text),
                None => String::new(),
            }),
            DialogPart::Keys => say(match page {
                Some(Page::Question(..)) => settings.fill("{yes}  Yes      {no}  No"),
                _ => settings.fill("{ok}  Continue"),
            }),
            DialogPart::MenuBox => {
                // The wardrobe leaves the mirror free.
                let narrow = menu.is_some_and(|menu| menu.kind == MenuKind::Wardrobe);
                let width = Val::Px(if narrow { 210.0 } else { 390.0 });
                if node.width != width {
                    node.width = width;
                }
                visibility.set_if_neq(show(menu.is_some()));
            }
            DialogPart::MenuTitle => say(menu.map_or(String::new(), |menu| menu.title.clone())),
            DialogPart::MenuKeys => say(settings.fill(match menu.map(|menu| menu.kind) {
                Some(MenuKind::Wardrobe) => "UP / DOWN  Choose\nLEFT / RIGHT  Change\n{leave}  Done",
                Some(MenuKind::Achievements) => "UP / DOWN  Scroll    {leave}  Close",
                _ => "UP / DOWN  Choose    {ok}  Select    {leave}  Leave",
            })),
            DialogPart::Row(slot) => {
                fold(row(slot).is_some());
                if let Some(mut background) = background {
                    let chosen = menu.is_some_and(|menu| menu.cursor == first + slot);
                    let colour = Color::srgba(1.0, 0.80, 0.25, if chosen { 0.22 } else { 0.0 });
                    if background.0 != colour {
                        background.0 = colour;
                    }
                }
            }
            DialogPart::Picture(slot) => {
                let picture = row(slot).and_then(|row| row.picture.as_ref());
                fold(picture.is_some());
                if let (Some(mut image), Some(name)) = (image, picture) {
                    let picture = server.load(format!("textures/{name}.png"));
                    if image.image != picture {
                        image.image = picture;
                    }
                }
            }
            DialogPart::Title(slot) => {
                say(row(slot).map_or(String::new(), |row| row.title.clone()));
            }
            DialogPart::Detail(slot) => {
                fold(row(slot).is_some_and(|row| !row.detail.is_empty()));
                say(row(slot).map_or(String::new(), |row| row.detail.clone()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_come_in_order_and_answers_only_once() {
        let mut dialogs = Dialogs::default();
        dialogs.say("Hello");
        dialogs.ask(Question::StartRace, "Race?");
        assert!(dialogs.busy());
        dialogs.confirm(false);
        assert_eq!(dialogs.pages.len(), 2, "a message cannot be refused");
        dialogs.confirm(true);
        assert_eq!(dialogs.answer(Question::StartRace), None);
        dialogs.confirm(false);
        assert!(!dialogs.busy());
        assert_eq!(dialogs.answer(Question::Save), None);
        assert_eq!(dialogs.answer(Question::StartRace), Some(false));
        assert_eq!(dialogs.answer(Question::StartRace), None);
    }

    #[test]
    fn the_cursor_is_always_on_screen() {
        for rows in 1..20 {
            for cursor in 0..rows {
                let first = first_row(cursor, rows);
                assert!((first..first + VISIBLE_ROWS).contains(&cursor));
                assert!(first == 0 || first + VISIBLE_ROWS <= rows);
            }
        }
    }
}
