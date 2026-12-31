//! The whole map in the corner, turned the same way as the screen. A click moves the camera.

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    window::PrimaryWindow,
};

use super::{
    camera::{behind, CameraFocus, MainCamera, FORESHORTENING, SCREEN_DOWN, SCREEN_RIGHT},
    fog::Shown,
    hud::{HudRoot, PANEL},
    menu::in_game,
    pointer::{Hovered, HudAction},
    FrameSet,
};
use crate::sim::{
    defs::{UnitKind, VisualId},
    grid::{cells_of, gap, Grid},
    terrain::Terrain,
    units::{Character, Footprint, Tile},
    vision::Vision,
    world::{Building, ResourceNode},
};

const PIXELS: usize = 176;
const SIDE: f32 = 176.0;
const MARGIN: f32 = 10.0;
/// Drawn ten times a second; nothing on it moves faster than that shows.
const SECONDS: f32 = 0.1;
const OUTSIDE: [u8; 3] = [32, 44, 34];

#[derive(Component)]
struct Minimap(Handle<Image>);

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, setup)
        .add_systems(
            Update,
            (toggle, click)
                .chain()
                .run_if(in_game)
                .in_set(FrameSet::Input),
        )
        .add_systems(Update, draw.in_set(FrameSet::Present));
}

fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let image = images.add(Image::new(
        Extent3d {
            width: PIXELS as u32,
            height: PIXELS as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0; PIXELS * PIXELS * 4],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    ));
    commands.spawn((
        Minimap(image.clone()),
        HudRoot,
        HudAction::Minimap,
        ImageNode::new(image),
        Node {
            position_type: PositionType::Absolute,
            left: px(MARGIN),
            bottom: px(MARGIN),
            width: px(SIDE),
            height: px(SIDE),
            border_radius: BorderRadius::all(px(6)),
            ..default()
        },
        BackgroundColor(PANEL),
    ));
}

/// Length of the map's diagonal, which is what the picture is wide.
fn span(size: IVec2) -> f32 {
    size.as_vec2().length()
}

/// Ground position of a point of the picture, given from 0 to 1 on both axes.
fn to_ground(p: Vec2, size: IVec2) -> Vec2 {
    let p = (p - 0.5) * span(size);
    size.as_vec2() / 2.0 + SCREEN_RIGHT * p.x + SCREEN_DOWN * p.y
}

fn to_picture(at: Vec2, size: IVec2) -> Vec2 {
    let d = at - size.as_vec2() / 2.0;
    Vec2::new(d.dot(SCREEN_RIGHT), d.dot(SCREEN_DOWN)) / span(size) + 0.5
}

fn toggle(keys: Res<ButtonInput<KeyCode>>, mut map: Single<&mut Node, With<Minimap>>) {
    if keys.just_pressed(KeyCode::KeyM) {
        map.display = match map.display {
            Display::None => Display::Flex,
            _ => Display::None,
        };
    }
}

fn click(
    window: Single<&Window, With<PrimaryWindow>>,
    buttons: Res<ButtonInput<MouseButton>>,
    hovered: Res<Hovered>,
    grid: Res<Grid>,
    terrain: Res<Terrain>,
    mut focus: ResMut<CameraFocus>,
) {
    if hovered.button != Some(HudAction::Minimap) || !buttons.pressed(MouseButton::Left) {
        return;
    }
    if let Some(cursor) = window.cursor_position() {
        let corner = Vec2::new(MARGIN, window.height() - MARGIN - SIDE);
        let at = to_ground((cursor - corner) / SIDE, grid.size());
        focus.at = behind(Vec3::new(at.x, terrain.height(at), at.y));
    }
}

fn draw(
    time: Res<Time>,
    mut next: Local<f32>,
    grid: Res<Grid>,
    terrain: Res<Terrain>,
    focus: Res<CameraFocus>,
    camera: Single<&Camera, With<MainCamera>>,
    map: Single<(&Minimap, &Node)>,
    mut images: ResMut<Assets<Image>>,
    nodes: Query<(&Shown, &Footprint), With<ResourceNode>>,
    buildings: Query<&Footprint, With<Building>>,
    units: Query<(&Tile, &UnitKind, Option<&Character>)>,
    vision: Res<Vision>,
    mut cells: Local<Vec<[u8; 3]>>,
) {
    if time.elapsed_secs() < *next || map.1.display == Display::None {
        return;
    }
    *next = time.elapsed_secs() + SECONDS;
    let size = grid.size();

    cells.clear();
    // Hills are a little lighter than the plain.
    cells.extend(cells_of(IVec2::ZERO, size).map(|c| {
        let up = 1.0 + 0.16 * terrain.corner(c);
        [86.0, 122.0, 62.0].map(|v: f32| (v * up) as u8)
    }));
    for (shown, at) in &nodes {
        cells[grid.index(at.min)] = match shown.0 {
            VisualId::Tree => [38, 84, 40],
            VisualId::RockCopper => [214, 128, 66],
            VisualId::RockTin => [196, 204, 212],
            VisualId::RockIron => [176, 62, 44],
            VisualId::RockCoal => [30, 28, 34],
            _ => [92, 88, 74], // used up
        };
    }
    for at in &buildings {
        for c in cells_of(at.min, at.size) {
            cells[grid.index(c)] = [128, 74, 48];
        }
    }
    for (c, colour) in cells_of(IVec2::ZERO, size).zip(cells.iter_mut()) {
        if !vision.is_explored(c) {
            *colour = [0; 3];
        } else if !vision.is_visible(c) {
            *colour = colour.map(|v| v / 2);
        }
    }

    let Some(mut image) = images.get_mut(&map.0 .0) else {
        return;
    };
    let Some(data) = image.data.as_mut() else {
        return;
    };
    let mut put = |x: usize, y: usize, [r, g, b]: [u8; 3]| {
        let i = (y * PIXELS + x) * 4;
        data[i..i + 4].copy_from_slice(&[r, g, b, 255]);
    };
    for y in 0..PIXELS {
        for x in 0..PIXELS {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / PIXELS as f32;
            let c = to_ground(p, size).floor().as_ivec2();
            if gap(c, IVec2::ZERO, size) == IVec2::ZERO {
                put(x, y, cells[grid.index(c)]);
            } else {
                put(x, y, OUTSIDE);
            }
        }
    }
    let on_picture = |p: Vec2| {
        let p = (p * PIXELS as f32).as_ivec2();
        let inside = p.min_element() >= 2 && p.max_element() < PIXELS as i32 - 2;
        inside.then_some((p.x as usize, p.y as usize))
    };
    for (tile, kind, character) in units.iter().filter(|(t, ..)| vision.is_visible(t.0)) {
        if let Some((x, y)) = on_picture(to_picture(tile.0.as_vec2() + 0.5, size)) {
            let (colour, r) = match character {
                Some(c) if c.index == 0 => ([90, 160, 255], 2),
                Some(_) => ([255, 96, 80], 2),
                None if kind.def().aggro > 0 => ([255, 220, 60], 1),
                None => ([250, 244, 232], 1),
            };
            for y in y - r..=y + r {
                for x in x - r..=x + r {
                    put(x, y, colour);
                }
            }
        }
    }
    // What the camera sees is an upright rectangle, because the picture is turned like it.
    if let Some(view) = camera.logical_viewport_size() {
        let half =
            Vec2::new(view.x / view.y, 1.0 / FORESHORTENING) * focus.height / (2.0 * span(size));
        let centre = to_picture(focus.at, size);
        let (min, max) = (
            ((centre - half) * PIXELS as f32).as_ivec2(),
            ((centre + half) * PIXELS as f32).as_ivec2(),
        );
        for y in min.y.max(0)..=max.y.min(PIXELS as i32 - 1) {
            for x in min.x.max(0)..=max.x.min(PIXELS as i32 - 1) {
                if x == min.x || x == max.x || y == min.y || y == max.y {
                    put(x as usize, y as usize, [255, 255, 255]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_leads_to_the_place_drawn_there() {
        let size = IVec2::new(48, 48);
        for at in [Vec2::ZERO, Vec2::new(10.0, 40.0), Vec2::new(24.0, 24.0)] {
            assert!(to_ground(to_picture(at, size), size).distance(at) < 1e-3);
        }
    }
}
