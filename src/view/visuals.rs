//! Models and animations. To give something a new look, change its file in [`model`]; a rigged
//! model needs the clip names used in [`animate`] and a node called `hand_r`.

use std::{collections::HashMap, time::Duration};

use bevy::{gltf::Gltf, prelude::*, world_serialization::WorldInstanceReady};

use super::{
    fog::{dim_things, shade_things, Shown},
    ground::speckle,
    pointer::Selected,
    FrameSet,
};
use crate::sim::{
    defs::{ItemId, ItemUse, ResourceKind, VisualId},
    terrain::Terrain,
    units::{Activity, Character, Footprint, Held, Mover, PickBox, Tile},
    Feedback, Paused,
};

const FADE: Duration = Duration::from_millis(120);
/// Radians per second.
const TURN_SPEED: f32 = 14.0;
/// Seconds one loop of the chopping and mining clips lasts at normal speed.
const SWING_CLIP: f32 = 1.2;
/// Ground covered per second by the walking clips at normal speed.
const CHARACTER_STRIDE: f32 = 2.0;
const COW_STRIDE: f32 = 1.0;
const WOLF_STRIDE: f32 = 2.0;

fn model(visual: VisualId) -> &'static str {
    match visual {
        VisualId::Character(0) => "character_a",
        VisualId::Character(_) => "character_b",
        VisualId::Cow => "cow",
        VisualId::Wolf => "wolf",
        VisualId::Tree => "tree",
        VisualId::Stump => "tree_stump",
        VisualId::RockCopper => "rock_copper",
        VisualId::RockTin => "rock_tin",
        VisualId::RockIron => "rock_iron",
        VisualId::RockCoal => "rock_coal",
        VisualId::RockDepleted => "rock_depleted",
        VisualId::House => "bank_house",
        VisualId::Furnace => "furnace",
        VisualId::Anvil => "anvil",
        VisualId::Fire => "cooking_fire",
        VisualId::Item(item) => item.def().file,
    }
}

fn held_model(item: ItemId) -> Option<&'static str> {
    match item {
        ItemId::Hatchet => Some("hatchet_held"),
        ItemId::Pickaxe => Some("pickaxe_held"),
        ItemId::BronzeSword => Some("bronze_sword_held"),
        ItemId::IronHatchet => Some("iron_hatchet_held"),
        ItemId::IronPickaxe => Some("iron_pickaxe_held"),
        ItemId::IronSword => Some("iron_sword_held"),
        _ => None,
    }
}

/// Every file the game can ask for, so that all are loaded before they are needed.
pub fn all_models() -> Vec<&'static str> {
    let fixed = [
        VisualId::Character(0),
        VisualId::Character(1),
        VisualId::Cow,
        VisualId::Wolf,
        VisualId::Tree,
        VisualId::Stump,
        VisualId::RockCopper,
        VisualId::RockTin,
        VisualId::RockIron,
        VisualId::RockCoal,
        VisualId::RockDepleted,
        VisualId::House,
        VisualId::Furnace,
        VisualId::Anvil,
        VisualId::Fire,
    ];
    fixed
        .into_iter()
        .chain(ItemId::ALL.map(VisualId::Item))
        .map(model)
        .chain(ItemId::ALL.into_iter().filter_map(held_model))
        .collect()
}

pub fn model_path(name: &str) -> String {
    format!("models/{name}.glb")
}

struct ModelAsset {
    gltf: Handle<Gltf>,
    scene: Handle<bevy::world_serialization::WorldAsset>,
    clips: Option<Clips>,
}

#[derive(Clone)]
struct Clips {
    graph: Handle<AnimationGraph>,
    nodes: HashMap<Box<str>, AnimationNodeIndex>,
}

#[derive(Resource)]
struct Library(HashMap<&'static str, ModelAsset>);

/// The child that shows the model.
#[derive(Component)]
struct ModelChild(Entity);

/// Put on the unit when its model's nodes exist.
#[derive(Component)]
struct ModelReady;

#[derive(Component)]
struct Rig {
    player: Entity,
    hand: Option<Entity>,
    clips: Clips,
    playing: Option<&'static str>,
    /// Plays to its end before the loop for the current activity comes back.
    once_until: f32,
    /// How far into the clip it was a frame ago, in seconds of the clip.
    clip_at: f32,
    in_hand: Option<Entity>,
}

/// A character's tool or foot comes down right now.
#[derive(Message, Clone, Copy)]
pub struct Beat {
    pub unit: Entity,
    pub clip: &'static str,
}

/// When that happens in the repeating clips, in seconds of the clip. The same times stand as
/// `events` in tools/modelgen/models/character.py.
fn beats(clip: &str) -> &'static [f32] {
    match clip {
        "Chop" | "Mine" => &[0.6],
        "Work" => &[0.4],
        "Walk" => &[0.0, 0.3],
        _ => &[],
    }
}

/// Did a repeating clip that went from `last` to `now` pass `beat`?
fn passed(beat: f32, last: f32, now: f32) -> bool {
    if last <= now {
        last < beat && beat <= now
    } else {
        last < beat || beat <= now
    }
}

#[derive(Component)]
struct SelectionRing(Entity);

pub fn plugin(app: &mut App) {
    app.add_message::<Beat>()
        .add_systems(Startup, load)
        .add_systems(
            Update,
            (
                settle,
                shade_things,
                dress,
                dim_things::<ModelReady>,
                attach_rigs,
                place_units.run_if(|paused: Res<Paused>| !paused.0),
                animate,
                report_beats,
                show_held,
                add_rings,
                show_rings,
            )
                .chain()
                .in_set(FrameSet::Present),
        );
}

fn load(mut commands: Commands, assets: Res<AssetServer>) {
    let library = all_models()
        .into_iter()
        .map(|name| {
            let path = model_path(name);
            let scene = GltfAssetLabel::Scene(0).from_asset(path.clone());
            let asset = ModelAsset {
                gltf: assets.load(path),
                scene: assets.load(scene),
                clips: None,
            };
            (name, asset)
        })
        .collect();
    commands.insert_resource(Library(library));
}

/// A ring or disc lying on the ground, whatever its slope.
pub fn flat_on(terrain: &Terrain, at: Vec2, above: f32) -> Transform {
    let up = Quat::from_rotation_arc(Vec3::Y, terrain.normal(at));
    Transform::from_xyz(at.x, terrain.height(at) + above, at.y)
        .with_rotation(up * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
}

/// Lifts everything new to the height of the ground, which the simulation does not care about.
fn settle(
    terrain: Res<Terrain>,
    mut things: Query<(&mut Transform, Option<&Footprint>), Or<(Added<Footprint>, Added<Tile>)>>,
) {
    for (mut transform, footprint) in &mut things {
        let at = transform.translation.xz();
        transform.translation.y = terrain.height(at);
        if let Some(Footprint { min, size }) = footprint {
            // On a slope a little into the ground, so that no side hangs in the air.
            let corners = [IVec2::ZERO, IVec2::X, IVec2::Y, IVec2::ONE];
            let lowest = corners.map(|c| terrain.corner(min + c * size));
            let lowest = lowest.into_iter().fold(f32::MAX, f32::min);
            transform.translation.y = transform.translation.y.midpoint(lowest);
        }
    }
}

/// Trees of one wood are not all the same.
fn growth(at: Vec3) -> (f32, f32) {
    let c = at.xz().as_ivec2();
    (
        std::f32::consts::TAU * speckle(c),
        0.85 + 0.35 * speckle(c + 37),
    )
}

/// Gives each thing the model for what was last seen of it. Until the file has arrived, or if it is
/// missing, a plain box of the right size stands in.
fn dress(
    mut commands: Commands,
    assets: Res<AssetServer>,
    library: Res<Library>,
    things: Query<(Entity, &Shown, &PickBox, &Transform, Option<&ModelChild>), Changed<Shown>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut stand_in: Local<Option<(Handle<Mesh>, Handle<StandardMaterial>)>>,
) {
    for (thing, Shown(visual), volume, at, old) in &things {
        if let Some(old) = old {
            commands.entity(old.0).try_despawn();
        }
        let asset = &library.0[model(*visual)];
        let (turn, scale) = match visual {
            VisualId::Anvil => (std::f32::consts::FRAC_PI_4, 1.0),
            VisualId::Tree | VisualId::Stump => growth(at.translation),
            _ => (0.0, 1.0),
        };
        let child = commands
            .spawn((
                WorldAssetRoot(asset.scene.clone()),
                Transform::from_rotation(Quat::from_rotation_y(turn))
                    .with_scale(Vec3::splat(scale)),
                Visibility::default(),
                ChildOf(thing),
            ))
            .id();
        let mut boxed = None;
        if !assets.is_loaded_with_dependencies(&asset.gltf) {
            let (mesh, material) = stand_in.get_or_insert_with(|| {
                (
                    meshes.add(Cuboid::from_length(1.0)),
                    materials.add(Color::srgb(0.62, 0.60, 0.55)),
                )
            });
            let size = volume.0 * 2.0;
            let id = commands
                .spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_xyz(0.0, volume.0.y, 0.0).with_scale(size),
                    ChildOf(thing),
                ))
                .id();
            boxed = Some(id);
        }
        commands
            .entity(child)
            .observe(move |_: On<WorldInstanceReady>, mut commands: Commands| {
                if let Some(id) = boxed {
                    commands.entity(id).try_despawn();
                }
                commands.entity(thing).try_insert(ModelReady);
            });
        commands.entity(thing).insert(ModelChild(child));
    }
}

fn attach_rigs(
    mut commands: Commands,
    units: Query<
        (Entity, &VisualId, &ModelChild),
        (With<ModelReady>, With<Activity>, Without<Rig>),
    >,
    children: Query<&Children>,
    names: Query<&Name>,
    players: Query<(), With<AnimationPlayer>>,
    gltfs: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    mut library: ResMut<Library>,
) {
    for (unit, visual, model_child) in &units {
        let Some(asset) = library.0.get_mut(model(*visual)) else {
            continue;
        };
        if asset.clips.is_none() {
            asset.clips = gltfs.get(&asset.gltf).map(|gltf| {
                let mut graph = AnimationGraph::new();
                let root = graph.root;
                let nodes = gltf
                    .named_animations
                    .iter()
                    .map(|(name, clip)| (name.clone(), graph.add_clip(clip.clone(), 1.0, root)))
                    .collect();
                Clips {
                    graph: graphs.add(graph),
                    nodes,
                }
            });
        }
        let Some(clips) = asset.clips.clone() else {
            continue;
        };
        let mut parts = children.iter_descendants(model_child.0);
        let Some(player) = parts.find(|e| players.contains(*e)) else {
            continue;
        };
        let hand = children
            .iter_descendants(model_child.0)
            .find(|e| names.get(*e).is_ok_and(|n| n.as_str() == "hand_r"));
        commands.entity(player).insert((
            AnimationGraphHandle(clips.graph.clone()),
            AnimationTransitions::new(),
        ));
        commands.entity(unit).insert(Rig {
            player,
            hand,
            clips,
            playing: None,
            once_until: 0.0,
            clip_at: 0.0,
            in_hand: None,
        });
    }
}

/// Blends between the last two ticks, so that motion is smooth at any frame rate.
fn place_units(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    terrain: Res<Terrain>,
    mut units: Query<(&Mover, &mut Transform)>,
) {
    let blend = fixed.overstep_fraction();
    let turn = 1.0 - (-TURN_SPEED * time.delta_secs()).exp();
    for (mover, mut transform) in &mut units {
        let at = mover.prev.lerp(mover.curr, blend);
        let translation = Vec3::new(at.x, terrain.height(at), at.y);
        if transform.translation != translation {
            transform.translation = translation;
        }
        let moved = mover.curr - mover.prev;
        let look = if moved == Vec2::ZERO {
            mover.face.map(|face| face - mover.curr)
        } else {
            Some(moved)
        };
        if let Some(look) = look.filter(|l| l.length_squared() > 1e-6) {
            let rotation = Quat::from_rotation_y(look.x.atan2(look.y));
            if transform.rotation.angle_between(rotation) > 0.01 {
                transform.rotation = transform.rotation.slerp(rotation, turn);
            }
        }
    }
}

fn animate(
    time: Res<Time>,
    mut heard: MessageReader<Feedback>,
    paused: Res<Paused>,
    mut units: Query<(&mut Rig, &Activity, &Held, &VisualId, Has<Mover>)>,
    mut players: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
) {
    let now = time.elapsed_secs();
    for feedback in heard.read() {
        let (unit, hurt) = match *feedback {
            Feedback::Swing { unit } => (unit, false),
            Feedback::Hit { target, amount } if amount > 0 => (target, true),
            _ => continue,
        };
        let Ok((mut rig, activity, held, visual, _)) = units.get_mut(unit) else {
            continue;
        };
        // A flinch never cuts off a swing or a step.
        if hurt && (now < rig.once_until || !matches!(activity, Activity::Idle | Activity::Fight)) {
            continue;
        }
        let weapon = held
            .0
            .is_some_and(|item| matches!(item.def().usage, ItemUse::Weapon { .. }));
        let (clip, seconds) = match (hurt, visual, weapon) {
            (true, ..) => ("Hurt", 0.3),
            (_, VisualId::Cow | VisualId::Wolf, _) => ("Attack", 0.7),
            (_, _, true) => ("Slash", 0.6),
            _ => ("Punch", 0.6),
        };
        rig.playing = None;
        rig.play(&mut players, clip, 1.0, false);
        rig.once_until = now + seconds;
    }

    for (mut rig, activity, _, visual, on_map) in &mut units {
        // Nobody walks on the spot behind the menu.
        let activity = match activity {
            Activity::Walk if paused.0 && on_map => &Activity::Idle,
            other => other,
        };
        let swing = |kind: ResourceKind| SWING_CLIP * 20.0 / kind.def().swing_ticks as f32;
        let (clip, speed, repeat) = match activity {
            Activity::Idle | Activity::Fight => ("Idle", 1.0, true),
            Activity::Walk => {
                let speed = match visual {
                    VisualId::Cow => 1.0 / COW_STRIDE,
                    VisualId::Wolf => 2.2 / WOLF_STRIDE,
                    _ => 2.5 / CHARACTER_STRIDE,
                };
                ("Walk", speed, true)
            }
            Activity::Chop => ("Chop", swing(ResourceKind::Tree), true),
            Activity::Mine => ("Mine", swing(ResourceKind::CopperRock), true),
            Activity::Work => ("Work", 1.0, true),
            Activity::Eat => ("Eat", 1.0, false),
            Activity::Down => ("Die", 1.0, false),
        };
        let busy = now < rig.once_until && matches!(activity, Activity::Idle | Activity::Fight);
        if !busy && rig.playing != Some(clip) {
            rig.play(&mut players, clip, speed, repeat);
        }
    }
}

impl Rig {
    fn play(
        &mut self,
        players: &mut Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
        clip: &'static str,
        speed: f32,
        repeat: bool,
    ) {
        // Marked as playing even if the model lacks the clip, so it is not looked up every frame.
        let known = self.clips.nodes.get(clip);
        let Ok((mut player, mut transitions)) = players.get_mut(self.player) else {
            return;
        };
        self.playing = Some(clip);
        self.clip_at = 0.0;
        if let Some(node) = known {
            let active = transitions.play(&mut player, *node, FADE);
            active.set_speed(speed).replay();
            if repeat {
                active.repeat();
            }
        }
    }
}

fn report_beats(
    paused: Res<Paused>,
    mut units: Query<(Entity, &mut Rig), (With<Character>, With<Mover>)>,
    players: Query<&AnimationPlayer>,
    mut beat: MessageWriter<Beat>,
) {
    for (unit, mut rig) in &mut units {
        let Some(clip) = rig.playing.filter(|clip| !beats(clip).is_empty()) else {
            continue;
        };
        let active = rig.clips.nodes.get(clip).and_then(|node| {
            let player = players.get(rig.player).ok()?;
            player.animation(*node)
        });
        let Some(now) = active.map(|a| a.seek_time()) else {
            continue;
        };
        let last = std::mem::replace(&mut rig.clip_at, now);
        if !paused.0 && beats(clip).iter().any(|b| passed(*b, last, now)) {
            beat.write(Beat { unit, clip });
        }
    }
}

fn show_held(
    mut commands: Commands,
    library: Res<Library>,
    mut units: Query<(&Held, &mut Rig), Or<(Changed<Held>, Added<Rig>)>>,
) {
    for (held, mut rig) in &mut units {
        if let Some(old) = rig.in_hand.take() {
            commands.entity(old).try_despawn();
        }
        if let (Some(hand), Some(name)) = (rig.hand, held.0.and_then(held_model)) {
            let scene = library.0[name].scene.clone();
            let id = commands
                .spawn((
                    WorldAssetRoot(scene),
                    Transform::default(),
                    Visibility::default(),
                    ChildOf(hand),
                ))
                .id();
            rig.in_hand = Some(id);
        }
    }
}

fn add_rings(
    mut commands: Commands,
    new: Query<(Entity, &Character), Added<Character>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (unit, _) in &new {
        commands.spawn((
            SelectionRing(unit),
            Mesh3d(meshes.add(Annulus::new(0.44, 0.52))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::srgb(1.0, 0.95, 0.55),
                unlit: true,
                ..default()
            })),
            Transform::from_xyz(0.0, 0.03, 0.0)
                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
            Visibility::Hidden,
            ChildOf(unit),
        ));
    }
}

fn show_rings(
    terrain: Res<Terrain>,
    selected: Query<&Transform, (With<Selected>, Without<SelectionRing>)>,
    mut rings: Query<(&SelectionRing, &mut Transform, &mut Visibility)>,
) {
    for (ring, mut transform, mut visibility) in &mut rings {
        let Ok(unit) = selected.get(ring.0) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        // The unit stands upright and turns; its ring lies on the slope and does not.
        let flat = flat_on(&terrain, unit.translation.xz(), 0.05);
        transform.set_if_neq(Transform {
            translation: Vec3::Y * 0.05,
            rotation: unit.rotation.inverse() * flat.rotation,
            ..*transform
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_is_in_the_repository_and_in_the_web_bundle() {
        let bundle = include_str!("../../web/assets.txt");
        for name in all_models() {
            let path = model_path(name);
            assert!(
                std::path::Path::new("assets").join(&path).is_file(),
                "{path}"
            );
            assert!(bundle.lines().any(|line| line == path), "{path}");
        }
    }

    #[test]
    fn a_beat_is_heard_once_per_round() {
        assert!(passed(0.6, 0.58, 0.61));
        assert!(!passed(0.6, 0.61, 0.63));
        // The clip starts over between two frames.
        assert!(passed(0.0, 0.59, 0.01));
        assert!(passed(0.6, 0.59, 0.01));
        assert!(!passed(0.3, 0.59, 0.01));
    }

    /// A clip that is missing or misspelled would only show as a figure that does not move.
    #[test]
    fn rigged_models_have_every_clip_the_game_plays() {
        let character: &[&str] = &[
            "Idle", "Walk", "Chop", "Mine", "Work", "Punch", "Slash", "Eat", "Hurt", "Die",
            "hand_r",
        ];
        let animal: &[&str] = &["Idle", "Walk", "Attack", "Hurt", "Die"];
        for (name, wanted) in [
            ("character_a", character),
            ("character_b", character),
            ("cow", animal),
            ("wolf", animal),
        ] {
            let file =
                std::fs::read(std::path::Path::new("assets").join(model_path(name))).unwrap();
            let json: String = String::from_utf8_lossy(&file).split_whitespace().collect();
            for part in wanted {
                assert!(
                    json.contains(&format!("\"name\":\"{part}\"")),
                    "{name}: {part}"
                );
            }
        }
    }
}
