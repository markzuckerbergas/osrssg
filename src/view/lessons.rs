//! "How to play": short scenes acted out by the game's own models on a stage of their own, far
//! away from the map, together with a mouse that shows what to click.
//!
//! A lesson is data: who is on the stage and what happens when. Nothing here is simulated.

use bevy::{
    asset::RenderAssetUsages,
    camera::{RenderTarget, ScalingMode},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use super::{
    camera::{FORESHORTENING, SCREEN_DOWN, SCREEN_RIGHT},
    fog::Shown,
    ground,
    hud::{text, EDGE, GOLD, INK},
    menu::Screen,
    FrameSet,
};
use crate::sim::{
    defs::{ItemId, UnitKind, VisualId},
    units::{Activity, Held, PickBox},
    Feedback,
};

/// Size of the box on the screen, and pixels of the picture per pixel of the box.
const BOX: Vec2 = Vec2::new(480.0, 300.0);
const SHARPNESS: f32 = 2.0;
/// Out of reach of the game's own camera, and it of this one.
const STAGE: Vec3 = Vec3::new(-300.0, 0.0, 300.0);
const FLOOR: i32 = 24;
/// The mouse sets off this long before it clicks, and shows the button this long.
const GLIDE: f32 = 0.7;
const PRESS: f32 = 0.55;
const ASIDE: Vec2 = Vec2::new(1.5, 1.1);
const LABEL_SECONDS: f32 = 1.3;
/// A swing's blow lands this long after it starts.
const BLOW: f32 = 0.32;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cue {
    LeftClick(Vec2),
    RightClick(Vec2),
    /// The ring goes to this actor.
    Ring(usize),
    Walk(usize, Vec2),
    Face(usize, usize),
    Do(usize, Activity),
    Hold(usize, Option<ItemId>),
    Hide(usize),
    /// Who swings, at whom, and for how much.
    Hit(usize, usize, u32),
    Say(usize, &'static str),
}

pub struct Lesson {
    pub title: &'static str,
    pub text: &'static str,
    /// How much of the stage is in the picture, from top to bottom.
    height: f32,
    seconds: f32,
    actors: Vec<(VisualId, Vec2)>,
    cues: Vec<(f32, Cue)>,
}

pub const LESSONS: usize = 7;

pub fn lesson(n: usize) -> Lesson {
    use Activity::{Chop, Down, Eat, Idle, Mine, Work};
    use Cue::*;
    let at = Vec2::new;
    let emilio = VisualId::Character(0);
    let jose = VisualId::Character(1);
    match n {
        0 => Lesson {
            title: "Give orders",
            text: "Left-click Emilio or José to choose who listens. To choose both, drag a box \
                   around them.\n\nRight-click the ground and they walk there.\n\nMove the view \
                   with the arrow keys or by dragging with the middle mouse button. The wheel \
                   zooms.",
            height: 7.5,
            seconds: 10.0,
            actors: vec![(emilio, at(-1.8, 0.6)), (jose, at(1.6, -1.4))],
            cues: vec![
                (1.2, LeftClick(at(-1.8, 0.6))),
                (1.2, Ring(0)),
                (2.8, RightClick(at(1.2, 2.4))),
                (2.8, Walk(0, at(1.2, 2.4))),
                (5.2, LeftClick(at(1.6, -1.4))),
                (5.2, Ring(1)),
                (6.8, RightClick(at(-1.6, -1.0))),
                (6.8, Walk(1, at(-1.6, -1.0))),
            ],
        },
        1 => Lesson {
            title: "Tools and gathering",
            text: "Right-click a thing to use it. What happens depends on the thing.\n\nPick up \
                   the hatchet to chop trees and the pickaxe to mine rocks. Both lie near the \
                   house when you start.\n\nA character goes on by itself: one click on a tree is \
                   enough for a whole bag of logs.",
            height: 7.5,
            seconds: 12.5,
            actors: vec![
                (emilio, at(-2.8, 2.2)),
                (VisualId::Item(ItemId::Hatchet), at(-0.9, 1.0)),
                (VisualId::Tree, at(1.9, -0.9)),
            ],
            cues: vec![
                (0.0, Ring(0)),
                (1.3, RightClick(at(-0.9, 1.0))),
                (1.3, Walk(0, at(-1.5, 1.5))),
                (2.3, Hide(1)),
                (2.3, Say(0, "+Hatchet")),
                (3.8, RightClick(at(1.9, -0.9))),
                (3.8, Walk(0, at(1.2, -0.3))),
                (5.4, Face(0, 2)),
                (5.4, Hold(0, Some(ItemId::Hatchet))),
                (5.4, Do(0, Chop)),
                (7.4, Say(0, "+Logs")),
                (9.4, Say(0, "+Logs")),
                (11.4, Say(0, "+Logs")),
            ],
        },
        2 => Lesson {
            title: "The house is your bank",
            text: "Right-click the house to store what you carry. Emilio and José share \
                   everything in it.\n\nThe bank shows in the top left corner. Click a thing there \
                   to fetch one, right-click to fetch many. That is also how they pass tools to \
                   each other.\n\nWhoever gathers and has a full bag comes here by itself.",
            height: 9.5,
            seconds: 9.0,
            actors: vec![(jose, at(-2.6, 3.2)), (VisualId::House, at(0.6, -1.4))],
            cues: vec![
                (0.0, Ring(0)),
                (1.6, RightClick(at(1.2, 0.0))),
                (1.6, Walk(0, at(0.0, 1.1))),
                (3.2, Face(0, 1)),
                (3.4, Say(0, "8 copper ore stored")),
                (5.0, Say(0, "8 tin ore stored")),
            ],
        },
        3 => Lesson {
            title: "Smelt and forge",
            text: "Mine copper from orange rocks and tin from pale ones.\n\nRight-click the \
                   furnace and choose a bronze bar: it takes one of each. Then right-click the \
                   anvil and make a sword from two bars.\n\nMaterials in the bank count too. The \
                   best weapon in the bag is used by itself.",
            height: 7.5,
            seconds: 14.0,
            actors: vec![
                (jose, at(0.4, 2.4)),
                (VisualId::Furnace, at(-1.9, -0.9)),
                (VisualId::Anvil, at(2.0, -1.4)),
            ],
            cues: vec![
                (0.0, Ring(0)),
                (1.3, RightClick(at(-1.9, -0.9))),
                (1.3, Walk(0, at(-1.4, 0.0))),
                (2.8, Face(0, 1)),
                (2.8, Do(0, Work)),
                (4.4, Say(0, "+Bronze bar")),
                (6.0, Say(0, "+Bronze bar")),
                (7.0, Do(0, Idle)),
                (7.4, RightClick(at(2.0, -1.4))),
                (7.4, Walk(0, at(1.4, -0.6))),
                (8.8, Face(0, 2)),
                (8.8, Do(0, Work)),
                (11.2, Do(0, Idle)),
                (11.2, Hold(0, Some(ItemId::BronzeSword))),
                (11.2, Say(0, "+Bronze sword")),
            ],
        },
        4 => Lesson {
            title: "Fight",
            text: "Right-click an animal to attack it. Cows graze right behind the house, and \
                   they hit back.\n\nEvery fight trains Attack, Strength and Defence. A sword \
                   makes it much shorter.\n\nWhoever is knocked out wakes up at the house after a \
                   while and keeps the bag.",
            height: 7.0,
            seconds: 12.5,
            actors: vec![(emilio, at(-2.4, 2.2)), (VisualId::Cow, at(1.2, -0.8))],
            cues: vec![
                (0.0, Ring(0)),
                (1.3, RightClick(at(1.2, -0.8))),
                (1.3, Walk(0, at(0.1, 0.3))),
                (3.0, Face(0, 1)),
                (3.0, Face(1, 0)),
                (3.2, Hit(0, 1, 2)),
                (4.4, Hit(1, 0, 1)),
                (5.4, Hit(0, 1, 0)),
                (6.6, Hit(1, 0, 0)),
                (7.4, Hit(0, 1, 2)),
                (8.0, Do(1, Down)),
                (9.4, Hide(1)),
                (9.4, Say(0, "+Raw meat")),
            ],
        },
        5 => Lesson {
            title: "Cook and eat",
            text: "Right-click the cooking fire with raw meat and logs, in the bag or in the \
                   bank.\n\nBeginners burn some of it. With practice that stops.\n\nClick cooked \
                   meat in the bag to eat it and get health back. A badly hurt character eats by \
                   itself, so take some along.",
            height: 7.0,
            seconds: 10.5,
            actors: vec![(emilio, at(-2.2, 2.0)), (VisualId::Fire, at(1.0, -0.8))],
            cues: vec![
                (0.0, Ring(0)),
                (1.3, RightClick(at(1.0, -0.8))),
                (1.3, Walk(0, at(0.2, 0.0))),
                (2.9, Face(0, 1)),
                (2.9, Do(0, Work)),
                (5.4, Do(0, Idle)),
                (5.4, Say(0, "+Cooked meat")),
                (6.8, Do(0, Eat)),
                (7.6, Say(0, "+6 health")),
                (9.0, Do(0, Idle)),
            ],
        },
        _ => Lesson {
            title: "Go far",
            text: "The map is black until somebody has been there. Far from home lie fields of \
                   red iron and black coal, for skilled miners only.\n\nWolves live there and \
                   attack on sight. Go armed, bring food, and go together.\n\nIron makes the best \
                   sword and tools.",
            height: 7.5,
            seconds: 14.5,
            actors: vec![
                (jose, at(-2.8, 2.0)),
                (VisualId::RockIron, at(1.1, -1.6)),
                (VisualId::RockCoal, at(-2.4, -0.2)),
                (VisualId::Wolf, at(1.5, 4.4)),
            ],
            cues: vec![
                (0.0, Ring(0)),
                (0.0, Hold(0, Some(ItemId::BronzeSword))),
                (1.3, RightClick(at(1.1, -1.6))),
                (1.3, Walk(0, at(0.5, -0.8))),
                (1.45, Walk(3, at(0.0, 0.2))),
                (3.5, Face(3, 0)),
                (3.5, Face(0, 3)),
                (3.7, Hit(3, 0, 3)),
                (4.6, Hit(0, 3, 6)),
                (5.7, Hit(3, 0, 0)),
                (6.6, Hit(0, 3, 8)),
                (7.2, Do(3, Down)),
                (8.6, Hide(3)),
                (8.6, Face(0, 1)),
                (8.6, Hold(0, Some(ItemId::Pickaxe))),
                (8.6, Do(0, Mine)),
                (10.6, Say(0, "+Iron ore")),
                (12.8, Say(0, "+Iron ore")),
            ],
        },
    }
}

fn unit(visual: VisualId) -> Option<UnitKind> {
    match visual {
        VisualId::Character(_) => Some(UnitKind::Character),
        VisualId::Cow => Some(UnitKind::Cow),
        VisualId::Wolf => Some(UnitKind::Wolf),
        _ => None,
    }
}

/// Tiles per second, the same as in the game.
fn speed(visual: VisualId) -> f32 {
    unit(visual).map_or(0.0, |k| {
        k.def().speed as f32 * crate::sim::SIM_HZ as f32 / 1000.0
    })
}

/// Where a point of the stage is in the box, `up` above the ground.
fn on_box(at: Vec2, up: f32, height: f32) -> Vec2 {
    let shrink = BOX.y / height;
    let down = at.dot(SCREEN_DOWN) * FORESHORTENING - up * (1.0 - FORESHORTENING.powi(2)).sqrt();
    BOX / 2.0 + Vec2::new(at.dot(SCREEN_RIGHT), down) * shrink
}

/// The texture the stage's camera draws into.
#[derive(Resource)]
pub struct Picture {
    image: Handle<Image>,
    arrow: Handle<Image>,
}

impl FromWorld for Picture {
    fn from_world(world: &mut World) -> Self {
        let mut images = world.resource_mut::<Assets<Image>>();
        let size = (BOX * SHARPNESS).as_uvec2();
        Self {
            image: images.add(Image::new_target_texture(
                size.x,
                size.y,
                TextureFormat::Rgba8UnormSrgb,
                None,
            )),
            arrow: images.add(arrow()),
        }
    }
}

/// The usual pointer, white with a dark rim, drawn here so that no file is needed.
fn arrow() -> Image {
    const N: u32 = 48;
    const SHAPE: [Vec2; 7] = [
        Vec2::new(3.0, 2.0),
        Vec2::new(3.0, 37.0),
        Vec2::new(11.5, 29.5),
        Vec2::new(17.5, 43.0),
        Vec2::new(24.0, 40.0),
        Vec2::new(18.0, 27.0),
        Vec2::new(29.5, 26.0),
    ];
    let edges = || (0..SHAPE.len()).map(|i| (SHAPE[i], SHAPE[(i + 1) % SHAPE.len()]));
    let mut data = Vec::new();
    for i in 0..N * N {
        let p = Vec2::new((i % N) as f32 + 0.5, (i / N) as f32 + 0.5);
        let crossings = edges().filter(|(a, b)| {
            (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
        });
        let inside = crossings.count() % 2 == 1;
        let rim = edges()
            .map(|(a, b)| {
                let along = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
                p.distance(a.lerp(b, along))
            })
            .fold(f32::MAX, f32::min);
        let signed = if inside { rim } else { -rim };
        let white = (255.0 * (signed - 1.0).clamp(0.0, 1.0)) as u8;
        let alpha = (255.0 * (signed + 2.5).clamp(0.0, 1.0)) as u8;
        data.extend([white, white, white, alpha]);
    }
    Image::new(
        Extent3d {
            width: N,
            height: N,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

#[derive(Component)]
struct StageCamera;
#[derive(Component)]
struct StageRing;
#[derive(Component)]
struct PictureBox;
#[derive(Component)]
struct Pointer;
#[derive(Component, PartialEq, Clone, Copy)]
enum MouseButtonLight {
    Left,
    Right,
}
#[derive(Component)]
struct PointerText;

#[derive(Component)]
struct StageLabel {
    actor: usize,
    born: f32,
}

#[derive(Component)]
struct Actor {
    index: usize,
    walk_to: Option<Vec2>,
    look_at: Option<Vec2>,
}

#[derive(Resource, Default)]
struct Play {
    page: Option<usize>,
    clock: f32,
    /// Index of the next cue.
    next: usize,
    actors: Vec<Entity>,
    ring: Option<usize>,
    /// Blows on their way: when they land, who is hit and how hard.
    blows: Vec<(f32, usize, u32)>,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Picture>()
        .init_resource::<Play>()
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (cast, cue, walk, show_ring, show_labels, show_pointer)
                .chain()
                .in_set(FrameSet::Camera),
        );
}

fn setup(
    mut commands: Commands,
    picture: Res<Picture>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        StageCamera,
        Camera3d::default(),
        Camera {
            order: -1,
            is_active: false,
            ..default()
        },
        RenderTarget::from(picture.image.clone()),
        Tonemapping::None,
        DebandDither::Disabled,
        Projection::Orthographic(OrthographicProjection::default_3d()),
        Transform::from_translation(STAGE + Vec3::splat(20.0)).looking_at(STAGE, Vec3::Y),
    ));
    commands.spawn((
        Mesh3d(meshes.add(ground::tiles(
            IVec2::splat(FLOOR),
            |_| ground::GRASS,
            |_| 0.0,
        ))),
        MeshMaterial3d(materials.add(StandardMaterial {
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            ..default()
        })),
        Transform::from_translation(STAGE - Vec3::new(1.0, 0.0, 1.0) * FLOOR as f32 / 2.0),
    ));
    commands.spawn((
        StageRing,
        Mesh3d(meshes.add(Annulus::new(0.44, 0.52))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.95, 0.55),
            unlit: true,
            ..default()
        })),
        Transform::from_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
        Visibility::Hidden,
    ));
}

/// The box with the picture, and the mouse on top of it.
pub fn spawn_box(p: &mut ChildSpawnerCommands, picture: &Picture) {
    p.spawn((
        PictureBox,
        ImageNode::new(picture.image.clone()),
        Node {
            width: px(BOX.x + 2.0),
            height: px(BOX.y + 2.0),
            border: UiRect::all(px(1)),
            overflow: Overflow::clip(),
            ..default()
        },
        BorderColor::all(EDGE),
    ))
    .with_children(|p| {
        p.spawn((
            Pointer,
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            ZIndex(2),
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            p.spawn((
                ImageNode::new(picture.arrow.clone()),
                Node {
                    width: px(28),
                    height: px(28),
                    ..default()
                },
                Pickable::IGNORE,
            ));
            // A small mouse whose buttons light up.
            p.spawn((
                Node {
                    width: px(26),
                    height: px(38),
                    margin: UiRect::top(px(16)),
                    border: UiRect::all(px(2)),
                    border_radius: BorderRadius::all(px(12)),
                    column_gap: px(2),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.93, 0.91, 0.86)),
                BorderColor::all(Color::srgb(0.12, 0.11, 0.10)),
                Pickable::IGNORE,
            ))
            .with_children(|p| {
                for side in [MouseButtonLight::Left, MouseButtonLight::Right] {
                    let radius = match side {
                        MouseButtonLight::Left => BorderRadius::top_left(px(9)),
                        MouseButtonLight::Right => BorderRadius::top_right(px(9)),
                    };
                    p.spawn((
                        side,
                        Node {
                            width: px(10),
                            height: px(15),
                            border_radius: radius,
                            ..default()
                        },
                        BackgroundColor(Color::NONE),
                        Pickable::IGNORE,
                    ));
                }
            });
            p.spawn((
                PointerText,
                text("", 13.0, GOLD),
                shadow(),
                Node {
                    margin: UiRect::new(px(6), px(0), px(26), px(0)),
                    ..default()
                },
            ));
        });
    });
}

fn shadow() -> TextShadow {
    TextShadow {
        offset: Vec2::ONE,
        color: Color::srgba(0.0, 0.0, 0.0, 0.8),
    }
}

/// Puts the actors of the current lesson on the stage, and clears it when the lessons are closed.
fn cast(
    mut commands: Commands,
    screen: Res<Screen>,
    time: Res<Time<Real>>,
    mut play: ResMut<Play>,
    camera: Single<(&mut Camera, &mut Projection), With<StageCamera>>,
    labels: Query<Entity, With<StageLabel>>,
) {
    let page = match *screen {
        Screen::Lesson(n) => Some(n),
        _ => None,
    };
    play.clock += time.delta_secs().min(0.1);
    if page.is_none() && play.page.is_none() {
        return;
    }
    let new_page = page != play.page;
    let over = page.is_some_and(|n| play.clock > lesson(n).seconds);
    if !new_page && !over {
        return;
    }
    for e in play.actors.drain(..) {
        commands.entity(e).despawn();
    }
    for e in &labels {
        commands.entity(e).despawn();
    }
    let (mut camera, mut projection) = camera.into_inner();
    camera.is_active = page.is_some();
    *play = Play { page, ..default() };
    let Some(n) = page else { return };
    let lesson = lesson(n);
    if let Projection::Orthographic(ortho) = &mut *projection {
        ortho.scaling_mode = ScalingMode::FixedVertical {
            viewport_height: lesson.height,
        };
    }
    for (index, (visual, at)) in lesson.actors.iter().enumerate() {
        let mut actor = commands.spawn((
            Actor {
                index,
                walk_to: None,
                look_at: None,
            },
            *visual,
            Shown(*visual),
            Transform::from_translation(STAGE + Vec3::new(at.x, 0.0, at.y)),
            Visibility::default(),
            PickBox(unit(*visual).map_or(Vec3::splat(0.4), |k| k.def().pick_half)),
        ));
        if unit(*visual).is_some() {
            actor.insert((Activity::Idle, Held(None)));
        }
        play.actors.push(actor.id());
    }
}

/// Carries out every cue whose time has come.
fn cue(
    mut commands: Commands,
    mut play: ResMut<Play>,
    mut actors: Query<(
        &mut Actor,
        &Transform,
        &mut Visibility,
        Option<&mut Activity>,
        Option<&mut Held>,
    )>,
    picture: Single<Entity, With<PictureBox>>,
    mut feedback: MessageWriter<Feedback>,
) {
    let Some(n) = play.page else { return };
    let cues = lesson(n).cues;
    let mut labels: Vec<(usize, String, Color)> = Vec::new();
    while let Some((_, cue)) = cues.get(play.next).filter(|(t, _)| *t <= play.clock) {
        play.next += 1;
        let place = |i: usize| actors.get(play.actors[i]).ok().map(|a| ground_of(a.1));
        match *cue {
            Cue::LeftClick(_) | Cue::RightClick(_) => {} // see show_pointer
            Cue::Ring(i) => play.ring = Some(i),
            Cue::Say(i, what) => labels.push((i, what.into(), INK)),
            Cue::Face(i, other) => {
                let other = place(other);
                if let Ok((mut actor, ..)) = actors.get_mut(play.actors[i]) {
                    actor.look_at = other;
                }
            }
            Cue::Walk(i, to) => {
                if let Ok((mut actor, _, _, Some(mut activity), _)) = actors.get_mut(play.actors[i])
                {
                    actor.walk_to = Some(to);
                    actor.look_at = Some(to);
                    *activity = Activity::Walk;
                }
            }
            Cue::Do(i, what) => {
                if let Ok((.., Some(mut activity), _)) = actors.get_mut(play.actors[i]) {
                    *activity = what;
                }
            }
            Cue::Hold(i, item) => {
                if let Ok((.., Some(mut held))) = actors.get_mut(play.actors[i]) {
                    held.0 = item;
                }
            }
            Cue::Hide(i) => {
                if let Ok((_, _, mut visibility, ..)) = actors.get_mut(play.actors[i]) {
                    *visibility = Visibility::Hidden;
                }
            }
            Cue::Hit(by, target, amount) => {
                feedback.write(Feedback::Swing {
                    unit: play.actors[by],
                });
                let lands = play.clock + BLOW;
                play.blows.push((lands, target, amount));
            }
        }
    }
    let clock = play.clock;
    let landed = play.blows.extract_if(.., |(t, ..)| *t <= clock);
    let landed: Vec<_> = landed.collect();
    for (_, target, amount) in landed {
        feedback.write(Feedback::Hit {
            target: play.actors[target],
            amount,
        });
        labels.push(match amount {
            0 => (target, "miss".into(), Color::srgb(0.72, 0.80, 0.95)),
            _ => (target, format!("-{amount}"), Color::srgb(1.0, 0.36, 0.28)),
        });
    }
    for (actor, what, color) in labels {
        commands.spawn((
            StageLabel { actor, born: clock },
            text(what, 16.0, color),
            shadow(),
            Node {
                position_type: PositionType::Absolute,
                left: px(-500),
                ..default()
            },
            ChildOf(*picture),
        ));
    }
}

fn ground_of(at: &Transform) -> Vec2 {
    (at.translation - STAGE).xz()
}

fn walk(
    time: Res<Time<Real>>,
    mut actors: Query<(&mut Actor, &VisualId, &mut Transform, &mut Activity)>,
) {
    let seconds = time.delta_secs().min(0.1);
    for (mut actor, visual, mut transform, mut activity) in &mut actors {
        let here = ground_of(&transform);
        if let Some(look) = actor.look_at.map(|p| p - here) {
            if look.length() > 0.05 {
                let wanted = Quat::from_rotation_y(look.x.atan2(look.y));
                let turn = 1.0 - (-14.0 * seconds).exp();
                transform.rotation = transform.rotation.slerp(wanted, turn);
            }
        }
        if let Some(to) = actor.walk_to {
            let next = here.move_towards(to, speed(*visual) * seconds);
            transform.translation = STAGE + Vec3::new(next.x, 0.0, next.y);
            if next == to {
                actor.walk_to = None;
                actor.look_at = None;
                *activity = Activity::Idle;
            }
        }
    }
}

fn show_ring(
    play: Res<Play>,
    actors: Query<&Transform, (With<Actor>, Without<StageRing>)>,
    ring: Single<(&mut Transform, &mut Visibility), With<StageRing>>,
) {
    let (mut transform, mut visibility) = ring.into_inner();
    let at = play
        .ring
        .and_then(|i| play.actors.get(i))
        .and_then(|e| actors.get(*e).ok());
    visibility.set_if_neq(match at {
        Some(at) => {
            transform.translation = at.translation + Vec3::Y * 0.03;
            Visibility::Inherited
        }
        None => Visibility::Hidden,
    });
}

fn show_labels(
    mut commands: Commands,
    play: Res<Play>,
    actors: Query<(&Actor, &Transform, &VisualId)>,
    mut labels: Query<(
        Entity,
        &StageLabel,
        &ComputedNode,
        &mut Node,
        &mut TextColor,
    )>,
) {
    let Some(n) = play.page else { return };
    let height = lesson(n).height;
    for (e, label, size, mut node, mut color) in &mut labels {
        let age = (play.clock - label.born) / LABEL_SECONDS;
        let actor = actors.iter().find(|(a, ..)| a.index == label.actor);
        let (Some((_, at, visual)), true) = (actor, (0.0..1.0).contains(&age)) else {
            commands.entity(e).try_despawn();
            continue;
        };
        let head = unit(*visual).map_or(1.0, |k| 2.0 * k.def().pick_half.y);
        let p = on_box(ground_of(at), head + 0.25 + 0.7 * age, height);
        // The size is known one frame after the text was made; until then it stays outside.
        if size.size.x > 0.0 {
            node.left = px(p.x - size.size.x * size.inverse_scale_factor / 2.0);
            node.top = px(p.y - 10.0);
        }
        color.0.set_alpha((2.0 * (1.0 - age)).min(1.0));
    }
}

/// Where the mouse is at a time, and the button it is pressing.
fn mouse_at(lesson: &Lesson, clock: f32) -> (Vec2, Option<MouseButtonLight>) {
    let mut at = Vec2::new(3.0, 3.4);
    for (t, cue) in &lesson.cues {
        let (to, button) = match cue {
            Cue::LeftClick(p) => (*p, MouseButtonLight::Left),
            Cue::RightClick(p) => (*p, MouseButtonLight::Right),
            _ => continue,
        };
        if clock < *t {
            let u = ((clock - (t - GLIDE)) / GLIDE).clamp(0.0, 1.0);
            return (at.lerp(to, u * u * (3.0 - 2.0 * u)), None);
        }
        if clock < t + PRESS {
            return (to, Some(button));
        }
        // Out of the way of what happens next.
        at = to + ASIDE * ((clock - t - PRESS) / GLIDE).min(1.0);
    }
    (at, None)
}

fn show_pointer(
    play: Res<Play>,
    mut pointer: Single<&mut Node, With<Pointer>>,
    mut lights: Query<(&MouseButtonLight, &mut BackgroundColor)>,
    mut caption: Single<&mut Text, With<PointerText>>,
) {
    let Some(n) = play.page else { return };
    let lesson = lesson(n);
    let (at, pressed) = mouse_at(&lesson, play.clock);
    let p = on_box(at, 0.35, lesson.height);
    (pointer.left, pointer.top) = (px(p.x), px(p.y));
    for (side, mut color) in &mut lights {
        color.set_if_neq(BackgroundColor(if pressed == Some(*side) {
            Color::srgb(0.95, 0.45, 0.12)
        } else {
            Color::srgb(0.72, 0.69, 0.63)
        }));
    }
    let words = match pressed {
        Some(MouseButtonLight::Left) => "left-click",
        Some(MouseButtonLight::Right) => "right-click",
        None => "",
    };
    if caption.0 != words {
        caption.0 = words.into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cue that comes while its actor is still on the way would tear the walk apart.
    #[test]
    fn every_lesson_can_be_acted_out() {
        for n in 0..LESSONS {
            let lesson = lesson(n);
            let mut free = vec![0.0; lesson.actors.len()];
            let mut at: Vec<Vec2> = lesson.actors.iter().map(|a| a.1).collect();
            let (mut last, mut last_click) = (0.0, 0.0);
            for (t, cue) in &lesson.cues {
                assert!(*t >= last, "lesson {n}: {cue:?} is out of order");
                last = *t;
                let who = match *cue {
                    Cue::LeftClick(p) | Cue::RightClick(p) => {
                        assert!(t - last_click >= GLIDE, "lesson {n}: the mouse is late");
                        last_click = *t;
                        let p = on_box(p, 0.35, lesson.height);
                        assert!(p.cmpgt(Vec2::splat(10.0)).all(), "lesson {n}: {p}");
                        assert!(p.cmplt(BOX - 60.0).all(), "lesson {n}: {p}");
                        continue;
                    }
                    Cue::Ring(_) => continue,
                    Cue::Walk(i, _)
                    | Cue::Face(i, _)
                    | Cue::Do(i, _)
                    | Cue::Hold(i, _)
                    | Cue::Hide(i)
                    | Cue::Hit(i, ..)
                    | Cue::Say(i, _) => i,
                };
                assert!(*t >= free[who], "lesson {n}: {cue:?} comes too early");
                if let Cue::Walk(_, to) = *cue {
                    free[who] = t + at[who].distance(to) / speed(lesson.actors[who].0);
                    at[who] = to;
                }
            }
            assert!(last + LABEL_SECONDS <= lesson.seconds + 0.3, "lesson {n}");
        }
    }
}
