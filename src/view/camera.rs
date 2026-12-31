//! A tilted camera that looks at one point of the ground.

use bevy::{
    camera::ScalingMode,
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    input::mouse::AccumulatedMouseScroll,
    prelude::*,
};

use super::{menu::in_game, FrameSet};
use crate::sim::world::MapSpec;

const DIRECTION: Vec3 = Vec3::new(1.0, 1.0, 1.0);
const DISTANCE: f32 = 60.0;
const ZOOM: std::ops::RangeInclusive<f32> = 8.0..=30.0;
/// Screen heights per second.
const PAN_SPEED: f32 = 0.9;

/// The point of the ground in the middle of the screen, and how much of the world is visible.
#[derive(Resource, Clone, Copy, Debug)]
pub struct CameraFocus {
    pub at: Vec2,
    pub height: f32,
}

/// The camera that shows the map. The lessons have one of their own.
#[derive(Component)]
pub struct MainCamera;

/// The view a new game starts with.
pub fn home_focus(spec: &MapSpec) -> CameraFocus {
    CameraFocus {
        at: spec.size.as_vec2() / 2.0 + Vec2::new(0.5, 2.5),
        height: 15.0,
    }
}

/// Ground directions of "right" and "down" on the screen.
pub const SCREEN_RIGHT: Vec2 = Vec2::new(
    std::f32::consts::FRAC_1_SQRT_2,
    -std::f32::consts::FRAC_1_SQRT_2,
);
pub const SCREEN_DOWN: Vec2 = Vec2::new(
    std::f32::consts::FRAC_1_SQRT_2,
    std::f32::consts::FRAC_1_SQRT_2,
);
/// A stretch of ground looks this much shorter along the screen's vertical: 1 / sqrt(3).
pub const FORESHORTENING: f32 = 0.577_350_3;

/// The point at height 0 that is on the same spot of the screen: what to focus on to see `p` in
/// the middle.
pub fn behind(p: Vec3) -> Vec2 {
    p.xz() - DIRECTION.xz() / DIRECTION.y * p.y
}

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, setup).add_systems(
        Update,
        (steer.run_if(in_game), place)
            .chain()
            .in_set(FrameSet::Camera),
    );
}

fn setup(mut commands: Commands, spec: Res<MapSpec>) {
    let focus = home_focus(&spec);
    commands.insert_resource(focus);
    commands.spawn((
        MainCamera,
        IsDefaultUiCamera,
        Camera3d::default(),
        // The cheapest operator that keeps the models' own colours; the others bring lookup
        // tables into the download.
        Tonemapping::None,
        DebandDither::Disabled,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: focus.height,
            },
            ..OrthographicProjection::default_3d()
        }),
        transform_for(focus.at),
    ));
}

fn transform_for(at: Vec2) -> Transform {
    let target = Vec3::new(at.x, 0.0, at.y);
    Transform::from_translation(target + DIRECTION.normalize() * DISTANCE)
        .looking_at(target, Vec3::Y)
}

fn steer(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    spec: Res<MapSpec>,
    mut focus: ResMut<CameraFocus>,
) {
    let axis = |plus, minus| f32::from(keys.pressed(plus)) - f32::from(keys.pressed(minus));
    let pan = SCREEN_RIGHT * axis(KeyCode::ArrowRight, KeyCode::ArrowLeft)
        + SCREEN_DOWN * axis(KeyCode::ArrowDown, KeyCode::ArrowUp) / FORESHORTENING;
    let mut next = *focus;
    next.at += pan * next.height * PAN_SPEED * time.delta_secs();
    // A wheel notch, a trackpad and every browser report different amounts: use the sign only.
    if scroll.delta.y != 0.0 {
        next.height *= 0.92f32.powf(scroll.delta.y.signum());
    }
    next.height = next.height.clamp(*ZOOM.start(), *ZOOM.end());
    next.at = next.at.clamp(Vec2::ZERO, spec.size.as_vec2());
    if (next.at, next.height) != (focus.at, focus.height) {
        *focus = next;
    }
}

fn place(
    focus: Res<CameraFocus>,
    camera: Single<(&mut Transform, &mut Projection), With<MainCamera>>,
) {
    if !focus.is_changed() {
        return;
    }
    let (mut transform, mut projection) = camera.into_inner();
    *transform = transform_for(focus.at);
    if let Projection::Orthographic(ortho) = &mut *projection {
        ortho.scaling_mode = ScalingMode::FixedVertical {
            viewport_height: focus.height,
        };
    }
}
