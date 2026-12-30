//! The black and the grey: shows the ground as bright as it is known, hides what was never seen,
//! and keeps what is out of sight the way it was last seen.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use super::FrameSet;
use crate::sim::{
    defs::VisualId,
    grid::cells_of,
    units::{Footprint, Tile},
    vision::Vision,
};

/// Brightness of explored ground and of things that nobody sees at the moment.
pub const GREY: f32 = 0.32;
/// Brightness gained or lost per second.
const FADE_SPEED: f32 = 4.0;

/// How well a thing is known. Without this component it was never seen.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shade {
    /// It moves and is out of sight, so there is no telling where it is.
    Hidden,
    Grey,
    Clear,
}

/// What a thing looked like when it was last in sight. The model follows this and not the
/// [`VisualId`]: a tree that grows back in the grey stays a stump until somebody looks.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shown(pub VisualId);

/// One texel per cell, multiplied with the ground's own colours.
#[derive(Resource)]
pub struct GroundLight {
    pub image: Handle<Image>,
    pub material: Handle<StandardMaterial>,
    now: Vec<f32>,
}

impl GroundLight {
    pub fn new(image: Handle<Image>, material: Handle<StandardMaterial>, size: IVec2) -> Self {
        Self {
            image,
            material,
            now: vec![0.0; (size.x * size.y) as usize],
        }
    }
}

pub fn light_image(size: IVec2) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: size.x as u32,
            height: size.y as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0; (size.x * size.y * 4) as usize],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    );
    // Smooth between cells: this is what makes the border soft.
    image.sampler = ImageSampler::linear();
    image
}

pub fn plugin(app: &mut App) {
    app.add_systems(Update, light_ground.in_set(FrameSet::Present));
}

fn light_ground(
    time: Res<Time>,
    vision: Res<Vision>,
    mut light: ResMut<GroundLight>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut settled: Local<bool>,
    grid: Res<crate::sim::grid::Grid>,
) {
    if *settled && !vision.is_changed() {
        return;
    }
    let step = FADE_SPEED * time.delta_secs();
    *settled = true;
    for (now, c) in light.now.iter_mut().zip(cells_of(IVec2::ZERO, grid.size())) {
        let goal = match (vision.is_visible(c), vision.is_explored(c)) {
            (true, _) => 1.0,
            (_, true) => GREY,
            _ => 0.0,
        };
        *now += (goal - *now).clamp(-step, step);
        *settled &= *now == goal;
    }
    if let Some(data) = images
        .get_mut(&light.image)
        .and_then(|i| i.into_inner().data.as_mut())
    {
        for (texel, now) in data.as_chunks_mut::<4>().0.iter_mut().zip(&light.now) {
            let v = (now * 255.0) as u8;
            *texel = [v, v, v, 255];
        }
    }
    // The material holds on to the old texture until it is touched as well.
    if let Some(material) = materials.get_mut(&light.material) {
        material.into_inner();
    }
}

/// Runs before the models are put on, so that nothing gets one before it is seen.
pub fn shade_things(
    mut commands: Commands,
    vision: Res<Vision>,
    mut things: Query<(
        Entity,
        &VisualId,
        Option<&Footprint>,
        Option<&Tile>,
        Option<&mut Shade>,
        Option<&mut Shown>,
        &mut Visibility,
    )>,
) {
    for (e, visual, footprint, tile, shade, shown, mut visibility) in &mut things {
        let (visible, known) = match (footprint, tile) {
            (Some(at), _) => (vision.sees_any(at), vision.has_explored_any(at)),
            (_, Some(tile)) => (vision.is_visible(tile.0), false),
            _ => continue,
        };
        let next = match (visible, known) {
            (true, _) => Shade::Clear,
            (_, true) => Shade::Grey,
            _ => Shade::Hidden,
        };
        visibility.set_if_neq(match next {
            Shade::Hidden => Visibility::Hidden,
            _ => Visibility::Inherited,
        });
        match shade {
            Some(mut shade) => {
                shade.set_if_neq(next);
            }
            None => {
                commands.entity(e).insert(next);
            }
        }
        // Known but never dressed: this comes from a saved game.
        if visible || (known && shown.is_none()) {
            match shown {
                Some(mut shown) => {
                    shown.set_if_neq(Shown(*visual));
                }
                None => {
                    commands.entity(e).insert(Shown(*visual));
                }
            }
        }
    }
}

/// The material a mesh has when it is in sight.
#[derive(Component)]
pub struct InSight(Handle<StandardMaterial>);

/// Swaps the materials of things in the grey for darker copies. `T` marks a model that has just
/// been put on and still has its own materials.
pub fn dim_things<T: Component>(
    mut commands: Commands,
    things: Query<(Entity, &Shade), Or<(Changed<Shade>, Changed<T>)>>,
    children: Query<&Children>,
    mut meshes: Query<(&mut MeshMaterial3d<StandardMaterial>, Option<&InSight>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut dark: Local<HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>>>,
) {
    for (thing, shade) in &things {
        for part in children.iter_descendants(thing) {
            let Ok((mut current, in_sight)) = meshes.get_mut(part) else {
                continue;
            };
            match (shade, in_sight) {
                (Shade::Grey, None) => {
                    let own = current.0.clone();
                    let copy = match dark.get(&own.id()) {
                        Some(copy) => copy.clone(),
                        None => {
                            let Some(mut copy) = materials.get(&own).cloned() else {
                                continue;
                            };
                            let c = copy.base_color.to_linear();
                            copy.base_color = LinearRgba::new(
                                c.red * GREY,
                                c.green * GREY,
                                c.blue * GREY,
                                c.alpha,
                            )
                            .into();
                            copy.emissive *= GREY;
                            let copy = materials.add(copy);
                            dark.insert(own.id(), copy.clone());
                            copy
                        }
                    };
                    current.0 = copy;
                    commands.entity(part).insert(InSight(own));
                }
                (Shade::Clear, Some(own)) => {
                    current.0 = own.0.clone();
                    commands.entity(part).remove::<InSight>();
                }
                _ => {}
            }
        }
    }
}
