//! Light and the ground: one mesh for the whole map, coloured per cell and darkened by the fog.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use super::fog::{light_image, GroundLight};
use crate::sim::{
    grid::{cells_of, Grid},
    world::yard,
};

pub fn plugin(app: &mut App) {
    app.insert_resource(ClearColor(Color::BLACK))
        .insert_resource(GlobalAmbientLight {
            brightness: 400.0,
            ..default()
        })
        .add_systems(PostStartup, setup);
}

/// A number from 0 to 1 that looks random but is the same for the same cell.
fn speckle(c: IVec2) -> f32 {
    let n = (c.x.wrapping_mul(374_761_393)).wrapping_add(c.y.wrapping_mul(668_265_263));
    let n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0xff) as f32 / 255.0
}

/// A mesh of square tiles, each a little different; `worn` ones are bare earth.
pub fn tiles(size: IVec2, worn: impl Fn(IVec2) -> bool) -> Mesh {
    let grass = Vec3::new(0.36, 0.53, 0.26);
    let earth = Vec3::new(0.52, 0.45, 0.30);

    let (mut positions, mut colours, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    let mut uvs = Vec::new();
    for c in cells_of(IVec2::ZERO, size) {
        let base = if worn(c) { earth } else { grass };
        let shade = base * (0.94 + 0.12 * speckle(c));
        let colour = Color::srgb(shade.x, shade.y, shade.z)
            .to_linear()
            .to_f32_array();
        let first = positions.len() as u32;
        for corner in [IVec2::ZERO, IVec2::Y, IVec2::ONE, IVec2::X] {
            let p = (c + corner).as_vec2();
            positions.push([p.x, 0.0, p.y]);
            uvs.push((p / size.as_vec2()).to_array());
            colours.push(colour);
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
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

fn setup(
    mut commands: Commands,
    grid: Res<Grid>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let middle = grid.size().as_vec2() / 2.0;
    let trodden: std::collections::HashSet<IVec2> = yard(&grid).collect();

    // Bare earth around the house, thinning out with distance.
    let mesh = tiles(grid.size(), |c| {
        let distance = (c.as_vec2() + 0.5 - middle).length();
        trodden.contains(&c) && speckle(c + 91) > (distance - 3.5) / 5.0
    });
    let light = images.add(light_image(grid.size()));
    let material = materials.add(StandardMaterial {
        base_color_texture: Some(light.clone()),
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        ..default()
    });
    commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(material.clone())));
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
