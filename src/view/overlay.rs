//! Things drawn over the world: numbers that float up, health bars, the selection rectangle and
//! the marker where an order went.

use bevy::prelude::*;

use super::{
    camera::MainCamera,
    fog::Shade,
    hud::text,
    pointer::{Drag, OrderGiven},
    visuals::flat_on,
    FrameSet,
};
use crate::sim::{
    combat::Vitals,
    defs::{UnitKind, CHARACTER_NAMES},
    terrain::Terrain,
    units::Character,
    Feedback,
};

const FLOAT_SECONDS: f32 = 1.3;
/// Older ones are dropped first when a crowd fights.
const MAX_FLOATS: usize = 24;
const MARKER_SECONDS: f32 = 0.5;
const BAR_WIDTH: f32 = 40.0;

#[derive(Component)]
struct Float {
    at: Vec3,
    born: f32,
}

#[derive(Component)]
struct HealthBar(Entity);
#[derive(Component)]
struct HealthFill;
#[derive(Component)]
struct DragBox;
#[derive(Component)]
struct Marker {
    born: f32,
}

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, setup).add_systems(
        Update,
        (
            spawn_floats,
            move_floats,
            health_bars,
            drag_box,
            order_marker,
        )
            .chain()
            .in_set(FrameSet::Present),
    );
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        DragBox,
        Node {
            position_type: PositionType::Absolute,
            border: UiRect::all(px(1)),
            ..default()
        },
        BorderColor::all(Color::srgb(1.0, 0.95, 0.55)),
        BackgroundColor(Color::srgba(1.0, 0.95, 0.55, 0.10)),
        Visibility::Hidden,
        Pickable::IGNORE,
    ));
    commands.spawn((
        Marker { born: 0.0 },
        Mesh3d(meshes.add(Annulus::new(0.28, 0.36))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.95, 0.55),
            unlit: true,
            ..default()
        })),
        Transform::from_xyz(0.0, 0.04, 0.0)
            .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
        Visibility::Hidden,
    ));
}

fn spawn_floats(
    mut commands: Commands,
    time: Res<Time>,
    mut heard: MessageReader<Feedback>,
    units: Query<(&Transform, &UnitKind, Option<&Character>)>,
    floats: Query<(Entity, &Float)>,
) {
    let mut new = 0;
    for feedback in heard.read() {
        let (unit, content, size, color) = match *feedback {
            Feedback::Hit { target, amount: 0 } => {
                (target, "miss".into(), 14.0, Color::srgb(0.72, 0.80, 0.95))
            }
            Feedback::Hit { target, amount } => (
                target,
                format!("-{amount}"),
                20.0,
                Color::srgb(1.0, 0.36, 0.28),
            ),
            Feedback::Healed { unit, amount } => (
                unit,
                format!("+{amount}"),
                18.0,
                Color::srgb(0.50, 0.95, 0.42),
            ),
            Feedback::Got { unit, item } => {
                (unit, format!("+{}", item.def().name), 14.0, Color::WHITE)
            }
            Feedback::LevelUp { unit, skill, level } => {
                let name = units.get(unit).ok().and_then(|(.., c)| c);
                let name = name.map_or("", |c| CHARACTER_NAMES[c.index as usize]);
                let line = format!("{name}: {} level {level}!", skill.name());
                (unit, line, 19.0, Color::srgb(1.0, 0.84, 0.36))
            }
            Feedback::Swing { .. }
            | Feedback::PickedUp { .. }
            | Feedback::Banked { .. }
            | Feedback::UsedUp { .. }
            | Feedback::Down { .. }
            | Feedback::Hunted { .. }
            | Feedback::Refused { .. } => continue,
        };
        let Ok((at, kind, _)) = units.get(unit) else {
            continue;
        };
        let above = 2.0 * kind.def().pick_half.y + 0.5 * new as f32 % 1.5;
        new += 1;
        commands.spawn((
            Float {
                at: at.translation + Vec3::Y * above,
                born: time.elapsed_secs(),
            },
            text(content, size, color),
            TextShadow {
                offset: Vec2::ONE,
                color: Color::srgba(0.0, 0.0, 0.0, 0.6),
            },
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            Visibility::Hidden,
        ));
    }
    let extra = (floats.iter().count() + new).saturating_sub(MAX_FLOATS);
    if extra > 0 {
        let mut old: Vec<_> = floats.iter().map(|(e, f)| (f.born, e)).collect();
        old.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, e) in old.into_iter().take(extra) {
            commands.entity(e).try_despawn();
        }
    }
}

fn move_floats(
    mut commands: Commands,
    time: Res<Time>,
    camera: Single<(&Camera, &GlobalTransform), With<MainCamera>>,
    mut floats: Query<(
        Entity,
        &Float,
        &ComputedNode,
        &mut Node,
        &mut TextColor,
        &mut Visibility,
    )>,
) {
    for (e, float, size, mut node, mut color, mut visibility) in &mut floats {
        let age = (time.elapsed_secs() - float.born) / FLOAT_SECONDS;
        if age >= 1.0 {
            commands.entity(e).try_despawn();
            continue;
        }
        let at = float.at + Vec3::Y * 0.9 * age;
        let on_screen = camera.0.world_to_viewport(camera.1, at);
        // The size is known one frame after the text was made; until then it stays hidden.
        if let (Ok(p), true) = (on_screen, size.size.x > 0.0) {
            node.left = px(p.x - size.size.x * size.inverse_scale_factor / 2.0);
            node.top = px(p.y);
            visibility.set_if_neq(Visibility::Inherited);
        }
        color.0.set_alpha((2.0 * (1.0 - age)).min(1.0));
    }
}

/// A bar over everyone in sight who is hurt.
fn health_bars(
    mut commands: Commands,
    camera: Single<(&Camera, &GlobalTransform), With<MainCamera>>,
    units: Query<(Entity, &Transform, &UnitKind, &Shade, &Vitals)>,
    mut bars: Query<(Entity, &HealthBar, &mut Node, &Children), Without<HealthFill>>,
    mut fills: Query<&mut Node, With<HealthFill>>,
) {
    let shows = |s: &Shade, v: &Vitals| *s == Shade::Clear && v.hp > 0 && v.hp < v.max_hp;
    let mut have = Vec::new();
    for (e, bar, mut node, children) in &mut bars {
        let Some((_, at, kind, _, vitals)) = units
            .get(bar.0)
            .ok()
            .filter(|(.., shade, vitals)| shows(shade, vitals))
        else {
            commands.entity(e).try_despawn();
            continue;
        };
        have.push(bar.0);
        let top = at.translation + Vec3::Y * (2.0 * kind.def().pick_half.y + 0.25);
        if let Ok(p) = camera.0.world_to_viewport(camera.1, top) {
            let (left, top) = (px(p.x - BAR_WIDTH / 2.0), px(p.y));
            if (node.left, node.top) != (left, top) {
                (node.left, node.top) = (left, top);
            }
        }
        for child in children {
            if let Ok(mut fill) = fills.get_mut(*child) {
                let width = percent(100.0 * vitals.hp as f32 / vitals.max_hp as f32);
                if fill.width != width {
                    fill.width = width;
                }
            }
        }
    }
    for (e, _, _, shade, vitals) in &units {
        if shows(shade, vitals) && !have.contains(&e) {
            commands
                .spawn((
                    HealthBar(e),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(-1000),
                        width: px(BAR_WIDTH),
                        height: px(6),
                        padding: UiRect::all(px(1)),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.18, 0.05, 0.04)),
                    Pickable::IGNORE,
                ))
                .with_child((
                    HealthFill,
                    Node {
                        height: percent(100),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.42, 0.80, 0.34)),
                    Pickable::IGNORE,
                ));
        }
    }
}

fn drag_box(drag: Res<Drag>, node: Single<(&mut Node, &mut Visibility), With<DragBox>>) {
    let (mut node, mut visibility) = node.into_inner();
    let Some(rect) = drag.0 else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    visibility.set_if_neq(Visibility::Inherited);
    node.left = px(rect.min.x);
    node.top = px(rect.min.y);
    node.width = px(rect.width());
    node.height = px(rect.height());
}

fn order_marker(
    time: Res<Time>,
    terrain: Res<Terrain>,
    mut given: MessageReader<OrderGiven>,
    marker: Single<(&mut Marker, &mut Transform, &mut Visibility)>,
) {
    let (mut marker, mut transform, mut visibility) = marker.into_inner();
    if let Some(order) = given.read().last() {
        marker.born = time.elapsed_secs();
        *transform = flat_on(&terrain, order.at, 0.05);
        visibility.set_if_neq(Visibility::Inherited);
    }
    if *visibility != Visibility::Hidden {
        let age = (time.elapsed_secs() - marker.born) / MARKER_SECONDS;
        transform.scale = Vec3::splat((1.2 - age).max(0.01));
        if age >= 1.0 {
            *visibility = Visibility::Hidden;
        }
    }
}
