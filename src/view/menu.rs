//! The title and pause menu, the frame around the lessons, and starting, loading and saving games.

use std::time::Duration;

use bevy::{picking::hover::HoverMap, prelude::*, time::common_conditions::on_real_timer};

use super::{
    camera::{home_focus, CameraFocus},
    hud::{framed, slot_colour, text, HudRoot, FAINT, GOLD, INK},
    lessons::{self, LESSONS},
    music::Music,
    pointer::{HudAction, OpenStation, Selected},
    storage,
    voices::Sound,
    FrameSet,
};
use crate::sim::{
    save::{self, SaveGame},
    units::{Character, Tile},
    world::MapSpec,
    Paused,
};

const TITLE: &str = "Game";
const SAVE_EVERY: Duration = Duration::from_secs(5);

/// What is in front of the player. The game stands still unless it is `Game`. Insert `Game` before
/// the first frame to start without a menu; nothing is saved then.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    #[default]
    Menu,
    Lesson(usize),
    Game,
}

pub fn in_game(screen: Res<Screen>) -> bool {
    *screen == Screen::Game
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuAction {
    /// Start, continue or resume, whichever makes sense.
    Play,
    NewGame,
    Lessons,
    Sound,
    Music,
    Previous,
    Next,
    /// Back to, or out to, the menu.
    Menu,
}

#[derive(Resource)]
pub struct Session {
    /// A game was begun or continued since the page was opened.
    started: bool,
    saved: Option<SaveGame>,
    storage_works: bool,
    /// "New game" was clicked once while there is something to lose.
    sure: bool,
    pub wanted: Option<MenuAction>,
}

/// Not in the benchmark and not in `--shot`.
pub fn started(session: Res<Session>) -> bool {
    session.started
}

#[derive(Component)]
struct Backdrop;
#[derive(Component)]
struct MenuPanel;
#[derive(Component)]
struct LessonPanel;
#[derive(Component)]
struct Label(MenuAction);
#[derive(Component)]
struct SaveNote;
#[derive(Component, Clone, Copy)]
enum LessonText {
    Title,
    Body,
    Page,
}

pub fn plugin(app: &mut App) {
    let (mut saved, text) = (None, storage::read(storage::SAVE));
    if let Some(text) = text {
        match save::parse(&text) {
            Ok(save) => saved = Some(save),
            Err(why) => {
                warn!("the saved game cannot be read and was set aside: {why}");
                storage::write("save.unreadable", &text);
            }
        }
    }
    app.init_resource::<Screen>()
        .insert_resource(Session {
            started: false,
            saved,
            storage_works: true,
            sure: false,
            wanted: None,
        })
        .add_systems(Startup, build)
        .add_systems(PostStartup, pause)
        .add_systems(
            Update,
            (
                (
                    press_keys,
                    act.run_if(|s: Res<Session>| s.wanted.is_some()),
                    pause,
                )
                    .chain()
                    .in_set(FrameSet::Input)
                    .after(super::pointer::Clicks),
                autosave
                    .run_if(on_real_timer(SAVE_EVERY))
                    .run_if(in_game)
                    .after(FrameSet::Input)
                    .before(FrameSet::Camera),
                (show_panels, show_labels, show_lesson)
                    .run_if(
                        resource_changed::<Screen>
                            .or_else(resource_changed::<Session>)
                            .or_else(resource_changed::<Sound>)
                            .or_else(resource_changed::<Music>),
                    )
                    .in_set(FrameSet::Present),
            ),
        );
}

fn button(action: MenuAction, width: f32) -> impl Bundle {
    (
        HudAction::Menu(action),
        Node {
            width: px(width),
            padding: UiRect::axes(px(14), px(9)),
            justify_content: JustifyContent::Center,
            border_radius: BorderRadius::all(px(5)),
            ..default()
        },
        BackgroundColor(slot_colour()),
    )
}

fn build(mut commands: Commands, picture: Res<lessons::Picture>) {
    commands
        .spawn((
            Backdrop,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.03, 0.04, 0.03, 0.78)),
            GlobalZIndex(10),
        ))
        .with_children(|p| {
            p.spawn((
                MenuPanel,
                framed(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(10),
                    padding: UiRect::axes(px(44), px(30)),
                    ..default()
                }),
            ))
            .with_children(|p| {
                p.spawn(text(TITLE, 40.0, GOLD));
                p.spawn((
                    text("Gather, forge, cook, and mind the wolves", 14.0, FAINT),
                    Node {
                        margin: UiRect::bottom(px(14)),
                        ..default()
                    },
                ));
                for action in [
                    MenuAction::Play,
                    MenuAction::Lessons,
                    MenuAction::NewGame,
                    MenuAction::Sound,
                    MenuAction::Music,
                ] {
                    p.spawn(button(action, 300.0))
                        .with_child((Label(action), text("", 17.0, INK)));
                }
                p.spawn((
                    SaveNote,
                    text("", 12.0, FAINT),
                    Node {
                        margin: UiRect::top(px(10)),
                        ..default()
                    },
                ));
                // The licence asks for this; the titles are in assets/music/CREDITS.md.
                p.spawn(text(
                    "Music: Kevin MacLeod (incompetech.com), CC BY 4.0",
                    12.0,
                    FAINT,
                ));
            });

            p.spawn((
                LessonPanel,
                framed(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(14),
                    padding: UiRect::all(px(22)),
                    ..default()
                }),
            ))
            .with_children(|p| {
                p.spawn(Node {
                    column_gap: px(24),
                    ..default()
                })
                .with_children(|p| {
                    p.spawn(Node {
                        width: px(330),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(12),
                        ..default()
                    })
                    .with_children(|p| {
                        p.spawn((LessonText::Title, text("", 22.0, GOLD)));
                        p.spawn((LessonText::Body, text("", 15.0, INK)));
                    });
                    lessons::spawn_box(p, &picture);
                });
                p.spawn(Node {
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|p| {
                    p.spawn(button(MenuAction::Menu, 110.0))
                        .with_child(text("Menu", 15.0, INK));
                    p.spawn((LessonText::Page, text("", 14.0, FAINT)));
                    p.spawn(Node {
                        column_gap: px(8),
                        ..default()
                    })
                    .with_children(|p| {
                        p.spawn(button(MenuAction::Previous, 110.0))
                            .with_child(text("Back", 15.0, INK));
                        p.spawn(button(MenuAction::Next, 110.0))
                            .with_child((Label(MenuAction::Next), text("", 15.0, INK)));
                    });
                });
            });
        });
}

fn press_keys(
    keys: Res<ButtonInput<KeyCode>>,
    screen: Res<Screen>,
    mut open: ResMut<OpenStation>,
    mut session: ResMut<Session>,
) {
    let wanted = match *screen {
        Screen::Game if keys.just_pressed(KeyCode::Escape) => {
            if open.0.take().is_some() {
                None
            } else {
                Some(MenuAction::Menu)
            }
        }
        Screen::Menu if keys.just_pressed(KeyCode::Enter) => Some(MenuAction::Play),
        Screen::Menu if keys.just_pressed(KeyCode::Escape) && session.started => {
            Some(MenuAction::Play)
        }
        Screen::Lesson(_) if keys.just_pressed(KeyCode::Escape) => Some(MenuAction::Menu),
        Screen::Lesson(_) if keys.just_pressed(KeyCode::ArrowLeft) => Some(MenuAction::Previous),
        Screen::Lesson(_) if keys.just_pressed(KeyCode::ArrowRight) => Some(MenuAction::Next),
        _ => None,
    };
    if wanted.is_some() {
        session.wanted = wanted;
    }
}

fn act(world: &mut World) {
    let mut session = world.resource_mut::<Session>();
    let Some(action) = session.wanted.take() else {
        return;
    };
    let started = session.started;
    let sure = std::mem::take(&mut session.sure);
    let screen = *world.resource::<Screen>();
    let next = match (action, screen) {
        (MenuAction::Play, _) => {
            if !started {
                let saved = world.resource_mut::<Session>().saved.take();
                let loaded = saved.is_some();
                if let Some(saved) = saved {
                    save::load(world, saved);
                }
                begin(world, loaded);
            }
            Screen::Game
        }
        (MenuAction::NewGame, _) => {
            let mut session = world.resource_mut::<Session>();
            if !sure && (started || session.saved.is_some()) {
                session.sure = true;
                return;
            }
            session.saved = None;
            save::new_game(world);
            begin(world, false);
            Screen::Game
        }
        (MenuAction::Lessons, _) => Screen::Lesson(0),
        (MenuAction::Sound, _) => {
            let mut sound = world.resource_mut::<Sound>();
            sound.0 = !sound.0;
            return;
        }
        (MenuAction::Music, _) => {
            let mut music = world.resource_mut::<Music>();
            music.0 = !music.0;
            return;
        }
        (MenuAction::Previous, Screen::Lesson(n)) => Screen::Lesson(n.saturating_sub(1)),
        (MenuAction::Next, Screen::Lesson(n)) if n + 1 < LESSONS => Screen::Lesson(n + 1),
        (MenuAction::Menu, Screen::Game) => {
            autosave(world);
            Screen::Menu
        }
        _ => Screen::Menu,
    };
    world.insert_resource(next);
}

/// Points everything the player holds at the world that has just been set up.
fn begin(world: &mut World, loaded: bool) {
    world.resource_mut::<OpenStation>().0 = None;
    let mut crew = world.query::<(Entity, &Character, &Tile)>();
    let first = crew
        .iter(world)
        .find(|(_, c, _)| c.index == 0)
        .map(|(e, _, tile)| (e, tile.0));
    let mut focus = home_focus(world.resource::<MapSpec>());
    if let Some((e, at)) = first {
        world.entity_mut(e).insert(Selected);
        if loaded {
            focus.at = at.as_vec2() + 0.5;
        }
    }
    world.insert_resource::<CameraFocus>(focus);
    world.resource_mut::<Session>().started = true;
    autosave(world);
}

fn autosave(world: &mut World) {
    if !world.resource::<Session>().started {
        return;
    }
    let works = storage::write(storage::SAVE, &save::write(world));
    let mut session = world.resource_mut::<Session>();
    if session.storage_works != works {
        session.storage_works = works;
    }
}

fn pause(screen: Res<Screen>, mut paused: ResMut<Paused>) {
    paused.set_if_neq(Paused(*screen != Screen::Game));
}

fn show_panels(
    screen: Res<Screen>,
    mut nodes: Query<(&mut Node, Has<Backdrop>, Has<MenuPanel>, Has<LessonPanel>)>,
    mut hud: Query<&mut Visibility, With<HudRoot>>,
    mut hover: ResMut<HoverMap>,
) {
    if !screen.is_changed() {
        return;
    }
    for (mut node, backdrop, menu, lesson) in &mut nodes {
        let shown = match (backdrop, menu, lesson) {
            (true, ..) => *screen != Screen::Game,
            (_, true, _) => *screen == Screen::Menu,
            (.., true) => matches!(*screen, Screen::Lesson(_)),
            _ => continue,
        };
        node.display = if shown { Display::Flex } else { Display::None };
    }
    for mut visibility in &mut hud {
        visibility.set_if_neq(match *screen {
            Screen::Game => Visibility::Inherited,
            _ => Visibility::Hidden,
        });
    }
    // What was under the pointer is gone.
    hover.0.clear();
}

fn show_labels(
    session: Res<Session>,
    screen: Res<Screen>,
    sound: Res<Sound>,
    music: Res<Music>,
    mut labels: Query<(&Label, &mut Text), Without<SaveNote>>,
    mut buttons: Query<(&HudAction, &mut Node)>,
    mut note: Single<&mut Text, With<SaveNote>>,
) {
    let to_lose = session.started || session.saved.is_some();
    for (label, mut text) in &mut labels {
        text.0 = match label.0 {
            MenuAction::Play if session.started => "Resume",
            MenuAction::Play if session.saved.is_some() => "Continue",
            MenuAction::Play => "Start",
            MenuAction::NewGame if session.sure => "Erase the saved game?",
            MenuAction::NewGame => "New game",
            MenuAction::Next if *screen == Screen::Lesson(LESSONS - 1) => "Done",
            MenuAction::Next => "Next",
            MenuAction::Sound if sound.0 => "Sound: on",
            MenuAction::Sound => "Sound: off",
            MenuAction::Music if music.0 => "Music: on",
            MenuAction::Music => "Music: off",
            _ => "How to play",
        }
        .into();
    }
    for (action, mut node) in &mut buttons {
        let shown = match action {
            HudAction::Menu(MenuAction::NewGame) => to_lose,
            HudAction::Menu(MenuAction::Previous) => *screen != Screen::Lesson(0),
            _ => continue,
        };
        node.display = if shown { Display::Flex } else { Display::None };
    }
    note.0 = if !session.storage_works {
        "Your game cannot be saved here: it is lost when you close it"
    } else if cfg!(target_arch = "wasm32") {
        "Your game is saved in this browser by itself"
    } else {
        "Your game is saved by itself"
    }
    .into();
}

fn show_lesson(screen: Res<Screen>, mut texts: Query<(&LessonText, &mut Text)>) {
    let Screen::Lesson(n) = *screen else { return };
    let lesson = lessons::lesson(n);
    for (which, mut text) in &mut texts {
        text.0 = match which {
            LessonText::Title => lesson.title.into(),
            LessonText::Body => lesson.text.into(),
            LessonText::Page => format!("{} of {LESSONS}", n + 1),
        };
    }
}
