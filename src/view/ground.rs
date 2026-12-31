//! Light and the ground: one mesh for the whole map, coloured per cell and darkened by the fog.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use super::{
    camera::SCREEN_RIGHT,
    fog::{light_image, GroundLight},
    FrameSet,
};
use crate::sim::{
    defs::ResourceKind,
    grid::{cells_of, Grid},
    terrain::Terrain,
    units::Footprint,
    world::{yard, ResourceNode},
};

pub fn plugin(app: &mut App) {
    app.insert_resource(ClearColor(Color::BLACK))
        .insert_resource(GlobalAmbientLight {
            brightness: 400.0,
            ..default()
        })
        .add_systems(PostStartup, setup)
        .add_systems(
            Update,
            lay.run_if(resource_changed::<Terrain>)
                .in_set(FrameSet::Present),
        );
}

/// A number from 0 to 1 that looks random but is the same for the same cell.
pub fn speckle(c: IVec2) -> f32 {
    let n = (c.x.wrapping_mul(374_761_393)).wrapping_add(c.y.wrapping_mul(668_265_263));
    let n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0xff) as f32 / 255.0
}

pub const GRASS: Vec3 = Vec3::new(0.36, 0.53, 0.26);
const EARTH: Vec3 = Vec3::new(0.52, 0.45, 0.30);
const GRAVEL: Vec3 = Vec3::new(0.47, 0.46, 0.38);
const FOREST_FLOOR: Vec3 = Vec3::new(0.27, 0.42, 0.20);

/// A mesh of square tiles, each a little different. `height` is asked for every corner.
pub fn tiles(size: IVec2, colour: impl Fn(IVec2) -> Vec3, height: impl Fn(IVec2) -> f32) -> Mesh {
    let mut normals = Vec::new();
    let (mut positions, mut colours, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    let mut uvs = Vec::new();
    for c in cells_of(IVec2::ZERO, size) {
        let shade = colour(c) * (0.94 + 0.12 * speckle(c));
        let colour = Color::srgb(shade.x, shade.y, shade.z)
            .to_linear()
            .to_f32_array();
        let first = positions.len() as u32;
        let corners = [IVec2::ZERO, IVec2::Y, IVec2::ONE, IVec2::X].map(|corner| {
            let p = (c + corner).as_vec2();
            Vec3::new(p.x, height(c + corner), p.y)
        });
        // One normal for the whole tile, so that a slope shows as facets.
        let across = (corners[2] - corners[0]).cross(corners[3] - corners[1]);
        normals.extend([across.normalize().to_array(); 4]);
        for at in corners {
            let p = at.xz();
            positions.push(at.to_array());
            uvs.push((p / size.as_vec2()).to_array());
            colours.push(colour);
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
    .with_inserted_indices(Indices::U32(indices))
}

#[derive(Component)]
struct Ground;

fn setup(
    mut commands: Commands,
    grid: Res<Grid>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let light = images.add(light_image(grid.size()));
    let material = materials.add(StandardMaterial {
        base_color_texture: Some(light.clone()),
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        ..default()
    });
    commands.insert_resource(GroundLight::new(light, material, grid.size()));
    commands.spawn((
        DirectionalLight {
            color: Color::srgb(1.0, 0.96, 0.88),
            illuminance: 8000.0,
            ..default()
        },
        Transform::from_xyz(4.0, 10.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

/// Makes the ground anew for every map: at the start, and when a game is loaded or begun.
fn lay(
    mut commands: Commands,
    grid: Res<Grid>,
    terrain: Res<Terrain>,
    light: Res<GroundLight>,
    old: Query<Entity, With<Ground>>,
    nodes: Query<(&ResourceNode, &Footprint)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let size = grid.size();
    let middle = size.as_vec2() / 2.0;
    let mut colours = vec![GRASS; grid.cells()];
    for (node, at) in &nodes {
        let (floor, reach) = match node.kind {
            ResourceKind::Tree => (FOREST_FLOOR, 1),
            _ => (GRAVEL, 2),
        };
        for c in cells_of(at.min - reach, IVec2::splat(2 * reach + 1)) {
            let far = (c - at.min).as_vec2().length() / (reach as f32 + 0.6);
            if grid.in_bounds(c) && far + 0.5 * speckle(c + 53) < 1.1 {
                colours[grid.index(c)] = floor;
            }
        }
    }
    // Bare earth around the house, thinning out with distance.
    for c in yard(&grid) {
        let distance = (c.as_vec2() + 0.5 - middle).length();
        if speckle(c + 91) > (distance - 3.5) / 5.0 {
            colours[grid.index(c)] = EARTH;
        }
    }
    // The sun stands behind the camera and flattens every slope. Painted light from the right of
    // the screen, and paler tops, make a hill look like one.
    let paint = |c: IVec2| {
        let up = terrain.normal(c.as_vec2() + 0.5);
        let side = up.xz().dot(SCREEN_RIGHT);
        // Bright grass soon turns glaring, dark grass does not.
        let side = if side > 0.0 { 0.3 * side } else { 0.95 * side };
        let top = 0.02 * terrain.corner(c);
        colours[grid.index(c)] * (1.0 + side - 0.25 * (1.0 - up.y)) + Vec3::new(top, top, 0.0)
    };
    let mesh = tiles(size, paint, |c| terrain.corner(c));
    for e in &old {
        commands.entity(e).despawn();
    }
    commands.spawn((
        Ground,
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(light.material.clone()),
    ));
}
