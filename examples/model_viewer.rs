//! Off-screen model viewer: loads a glTF/GLB, poses it with a named animation
//! clip at chosen times, renders PNG frames, then exits by itself.
//!
//! No window is created. The update loop is pumped by hand a bounded number of
//! times, every wait for the GPU has a timeout, and the whole run has a
//! wall-clock deadline, so the program always terminates. It needs a GPU (or a
//! software adapter) and produces stills, not video: use `--fps` to get a
//! flipbook of evenly timed frames for judging motion.
//!
//! Usage:
//!
//! ```text
//! cargo run --example model_viewer -- <model.glb> [options]
//!
//!   --clip NAME        animation clip to pose the model with (looked up by NAME
//!                      in Gltf::named_animations). Omit for the rest pose.
//!   --times a,b,c      sample times in seconds
//!   --phases N         N evenly spaced times over one cycle: i/N * duration
//!                      (default 8, used when --times and --fps are absent)
//!   --fps F            one cycle at F frames per second (times k/F), plus one
//!                      `..._flipbook.html` per view that plays the frames in a
//!                      loop in any browser
//!   --views a,b        any of side, iso, front, back, top (default side,iso)
//!   --out DIR          output directory (default ./model_viewer_out)
//!   --prefix NAME      file name prefix (default: the model's file stem)
//!   --size N           frame size in pixels, square (default 512)
//!   --scale S          uniform scale on the model root (default 1.0)
//!   --frame-height H   world height the camera frames (default: fitted to the model)
//!   --sheet            also write one contact sheet per view with every sample
//!   --culling          keep frustum culling on, with the bounds the loader gave
//!                      the meshes, to see whether a model would be culled in the
//!                      game (by default the viewer always draws everything)
//!   --list             print clip names and durations, render nothing
//! ```
//!
//! Views (the model contract says characters face +Z, stand on y = 0):
//!   side  orthographic, camera on the model's right (-X), so +Z points screen-right
//!   front orthographic, camera at +Z looking back at the model's face
//!   back  orthographic, camera at -Z
//!   top   orthographic, straight down, +Z points screen-up
//!   iso   the game camera: orthographic at (5, 5, 5) looking at the origin
//!
//! Output files: `<prefix>_<clip|rest>_<view>_<index>.png`, with --sheet
//! `<prefix>_<clip|rest>_<view>_sheet.png`, with --fps
//! `<prefix>_<clip|rest>_<view>_flipbook.html`.

use std::{
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use bevy::{
    app::SubApps,
    asset::RenderAssetUsages,
    camera::{primitives::Aabb, visibility::NoFrustumCulling, RenderTarget, ScalingMode},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    gltf::{Gltf, GltfSceneExtras},
    prelude::*,
    render::{
        render_resource::{Extent3d, PollType, TextureDimension, TextureFormat},
        renderer::RenderDevice,
        view::screenshot::{Screenshot, ScreenshotCaptured},
        RenderPlugin,
    },
    window::ExitCondition,
    winit::WinitPlugin,
};

/// Hard limit for the whole run. The viewer exits with an error when it is hit.
const DEADLINE: Duration = Duration::from_secs(60);
/// Longest wait for the GPU to finish one frame. A frame of this scene takes
/// milliseconds; a wait this long means the device is stuck.
const GPU_TIMEOUT: Duration = Duration::from_secs(5);

struct Args {
    model: PathBuf,
    clip: Option<String>,
    times: Option<Vec<f32>>,
    phases: usize,
    fps: Option<f32>,
    views: Vec<String>,
    out: PathBuf,
    prefix: Option<String>,
    size: u32,
    scale: f32,
    frame_height: Option<f32>,
    sheet: bool,
    culling: bool,
    list: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        model: PathBuf::new(),
        clip: None,
        times: None,
        phases: 8,
        fps: None,
        views: vec!["side".into(), "iso".into()],
        out: PathBuf::from("model_viewer_out"),
        prefix: None,
        size: 512,
        scale: 1.0,
        frame_height: None,
        sheet: false,
        culling: false,
        list: false,
    };
    let mut model = None;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "--clip" => args.clip = Some(value("--clip")?),
            "--times" => {
                let v = value("--times")?;
                let parsed: Result<Vec<f32>, _> = v.split(',').map(|s| s.trim().parse()).collect();
                args.times = Some(parsed.map_err(|e| format!("--times: {e}"))?);
            }
            "--phases" => {
                args.phases = value("--phases")?
                    .parse()
                    .map_err(|e| format!("--phases: {e}"))?;
            }
            "--fps" => {
                args.fps = Some(value("--fps")?.parse().map_err(|e| format!("--fps: {e}"))?);
            }
            "--views" => {
                args.views = value("--views")?
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .collect();
            }
            "--out" => args.out = PathBuf::from(value("--out")?),
            "--prefix" => args.prefix = Some(value("--prefix")?),
            "--size" => {
                args.size = value("--size")?
                    .parse()
                    .map_err(|e| format!("--size: {e}"))?
            }
            "--scale" => {
                args.scale = value("--scale")?
                    .parse()
                    .map_err(|e| format!("--scale: {e}"))?;
            }
            "--frame-height" => {
                args.frame_height = Some(
                    value("--frame-height")?
                        .parse()
                        .map_err(|e| format!("--frame-height: {e}"))?,
                );
            }
            "--sheet" => args.sheet = true,
            "--culling" => args.culling = true,
            "--list" => args.list = true,
            other if other.starts_with("--") => return Err(format!("unknown option {other}")),
            other => model = Some(PathBuf::from(other)),
        }
    }
    args.model = model.ok_or("missing model path")?;
    if args.phases == 0 {
        return Err("--phases must be at least 1".into());
    }
    if args.fps.is_some_and(|f| !(f > 0.0 && f <= 240.0)) {
        return Err("--fps must be between 0 and 240".into());
    }
    if args.fps.is_some() && args.times.is_some() {
        return Err("--fps and --times cannot be combined".into());
    }
    for v in &args.views {
        if view_direction(v).is_none() {
            return Err(format!("unknown view {v} (side, iso, front, back, top)"));
        }
    }
    Ok(args)
}

/// Direction from the look-at point towards the camera, and the camera's up vector.
fn view_direction(view: &str) -> Option<(Vec3, Vec3)> {
    Some(match view {
        "side" => (Vec3::NEG_X, Vec3::Y),
        "front" => (Vec3::Z, Vec3::Y),
        "back" => (Vec3::NEG_Z, Vec3::Y),
        "top" => (Vec3::Y, Vec3::Z),
        "iso" => (Vec3::new(5.0, 5.0, 5.0).normalize(), Vec3::Y),
        _ => return None,
    })
}

/// Frames captured by the screenshot observers: (file name, image).
#[derive(Resource, Clone, Default)]
struct Captured(Arc<Mutex<Vec<(String, Image)>>>);

#[derive(Component)]
struct ViewerCamera;

struct Viewer {
    apps: SubApps,
    started: Instant,
}

impl Viewer {
    fn new(asset_dir: &Path) -> Self {
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .set(RenderPlugin {
                    // Every pipeline is ready on the first frame that needs it.
                    synchronous_pipeline_compilation: true,
                    ..default()
                })
                .set(AssetPlugin {
                    file_path: asset_dir.to_string_lossy().into_owned(),
                    ..default()
                })
                // No window, no event loop: the loop is pumped by hand below.
                .disable::<WinitPlugin>(),
        )
        .insert_resource(ClearColor(Color::srgb(0.16, 0.18, 0.22)))
        .insert_resource(GlobalAmbientLight {
            color: Color::WHITE,
            brightness: 900.0,
            ..default()
        })
        .init_resource::<Captured>();
        app.finish();
        app.cleanup();
        Self {
            apps: std::mem::take(app.sub_apps_mut()),
            started: Instant::now(),
        }
    }

    fn world(&mut self) -> &mut World {
        self.apps.main.world_mut()
    }

    /// One world update, then wait for the GPU to finish the frame.
    fn update(&mut self) -> Result<(), String> {
        if self.started.elapsed() > DEADLINE {
            return Err(format!("gave up after {} s", DEADLINE.as_secs()));
        }
        self.apps.update();
        self.world()
            .resource::<RenderDevice>()
            .wgpu_device()
            .poll(PollType::Wait {
                submission_index: None,
                timeout: Some(GPU_TIMEOUT),
            })
            .map_err(|e| {
                format!(
                    "the GPU did not finish a frame (waited up to {} s): {e:?}",
                    GPU_TIMEOUT.as_secs()
                )
            })?;
        Ok(())
    }

    fn updates(&mut self, n: usize) -> Result<(), String> {
        for _ in 0..n {
            self.update()?;
        }
        Ok(())
    }
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("model_viewer: {e}");
            eprintln!("usage: model_viewer <model.glb> [--clip NAME] [--times a,b|--phases N|--fps F] [--views side,iso,front,back,top] [--out DIR] [--prefix NAME] [--size N] [--scale S] [--frame-height H] [--sheet] [--culling] [--list]");
            return ExitCode::from(2);
        }
    };
    match run(&args) {
        Ok(files) => {
            for f in files {
                println!("wrote {}", f.display());
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("model_viewer: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &Args) -> Result<Vec<PathBuf>, String> {
    let model =
        std::fs::canonicalize(&args.model).map_err(|e| format!("{}: {e}", args.model.display()))?;
    let asset_dir = model
        .parent()
        .ok_or("model path has no parent")?
        .to_path_buf();
    let file_name = model
        .file_name()
        .ok_or("model path has no file name")?
        .to_string_lossy()
        .into_owned();
    let prefix = args.prefix.clone().unwrap_or_else(|| {
        model
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "model".into())
    });

    let mut viewer = Viewer::new(&asset_dir);

    // ---- load -----------------------------------------------------------
    let gltf_handle: Handle<Gltf> = viewer.world().resource::<AssetServer>().load(file_name);
    loop {
        viewer.update()?;
        let server = viewer.world().resource::<AssetServer>();
        if server.is_loaded_with_dependencies(&gltf_handle) {
            break;
        }
        if let Some(bevy::asset::LoadState::Failed(e)) = server.get_load_state(&gltf_handle) {
            return Err(format!("failed to load {}: {e}", model.display()));
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    let (scene, clips) = {
        let world = viewer.world();
        let gltf = world
            .resource::<Assets<Gltf>>()
            .get(&gltf_handle)
            .ok_or("glTF asset missing after load")?;
        let scene = gltf
            .default_scene
            .clone()
            .or_else(|| gltf.scenes.first().cloned())
            .ok_or("the file has no scene")?;
        let clip_assets = world.resource::<Assets<AnimationClip>>();
        let mut clips: Vec<(String, Handle<AnimationClip>, f32)> = gltf
            .named_animations
            .iter()
            .map(|(name, handle)| {
                let duration = clip_assets.get(handle).map_or(0.0, |c| c.duration());
                (name.to_string(), handle.clone(), duration)
            })
            .collect();
        clips.sort_by(|a, b| a.0.cmp(&b.0));
        (scene, clips)
    };

    println!("model: {}", model.display());
    for (name, _, duration) in &clips {
        println!("clip: {name:?} {duration:.4} s");
    }
    if clips.is_empty() {
        println!("clip: (none)");
    }
    if args.list {
        return Ok(Vec::new());
    }

    let clip = match &args.clip {
        Some(name) => Some(
            clips
                .iter()
                .find(|(n, _, _)| n == name)
                .cloned()
                .ok_or_else(|| {
                    let names: Vec<_> = clips.iter().map(|c| c.0.as_str()).collect();
                    format!("no clip named {name:?}; the file has {names:?}")
                })?,
        ),
        None => None,
    };
    let clip_label = clip.as_ref().map_or("rest".to_string(), |c| c.0.clone());
    let times: Vec<f32> = match (&args.times, &clip, args.fps) {
        (Some(t), _, _) => t.clone(),
        // One cycle at a fixed rate. The frame at t = duration equals the one
        // at t = 0 in a looping clip, so it is left out and the flipbook loops.
        (None, Some((_, _, duration)), Some(fps)) => {
            let count = ((duration * fps).round() as usize).clamp(1, 600);
            (0..count).map(|i| i as f32 / fps).collect()
        }
        (None, Some((_, _, duration)), None) => (0..args.phases)
            .map(|i| i as f32 / args.phases as f32 * duration)
            .collect(),
        (None, None, _) => vec![0.0],
    };

    // ---- scene ----------------------------------------------------------
    let size = args.size.max(16);
    let (root, target) = {
        let world = viewer.world();
        let root = world
            .spawn((
                WorldAssetRoot(scene),
                Transform::from_scale(Vec3::splat(args.scale)),
            ))
            .id();

        // 3 x 3 tiles of 1 world unit, top face on y = 0, as a scale and ground reference.
        let tile = world
            .resource_mut::<Assets<Mesh>>()
            .add(Cuboid::new(1.0, 0.02, 1.0));
        let colours = [Color::srgb(0.30, 0.42, 0.26), Color::srgb(0.24, 0.35, 0.21)];
        let materials: Vec<_> = colours
            .into_iter()
            .map(|c| {
                world
                    .resource_mut::<Assets<StandardMaterial>>()
                    .add(StandardMaterial {
                        base_color: c,
                        perceptual_roughness: 1.0,
                        ..default()
                    })
            })
            .collect();
        for x in -1..=1_i32 {
            for z in -1..=1_i32 {
                world.spawn((
                    Mesh3d(tile.clone()),
                    MeshMaterial3d(materials[(x + z).rem_euclid(2) as usize].clone()),
                    Transform::from_xyz(x as f32, -0.01, z as f32),
                ));
            }
        }

        world.spawn((
            DirectionalLight {
                illuminance: 7000.0,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_xyz(2.0, 6.0, 4.0).looking_at(Vec3::ZERO, Vec3::Y),
        ));

        let mut image = Image::new_target_texture(size, size, TextureFormat::Rgba8UnormSrgb, None);
        image.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let target: RenderTarget = world.resource_mut::<Assets<Image>>().add(image).into();
        world.spawn((
            ViewerCamera,
            Camera3d::default(),
            // As in the game: the build leaves out the tables the default operator needs.
            Tonemapping::None,
            DebandDither::Disabled,
            target.clone(),
            Projection::Orthographic(OrthographicProjection {
                scaling_mode: ScalingMode::FixedVertical {
                    viewport_height: 2.0,
                },
                near: -100.0,
                far: 100.0,
                ..OrthographicProjection::default_3d()
            }),
            Transform::from_xyz(5.0, 5.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
        ));
        (root, target)
    };

    // Wait for the scene instance: meshes (and the animation player, if any) must exist.
    let mut player_entity = None;
    let mut mesh_entities = Vec::new();
    for _ in 0..600 {
        viewer.update()?;
        let world = viewer.world();
        let descendants: Vec<Entity> = {
            let mut q = world.query::<&Children>();
            let mut stack = vec![root];
            let mut out = Vec::new();
            while let Some(e) = stack.pop() {
                if let Ok(children) = q.get(world, e) {
                    for c in children.iter() {
                        out.push(c);
                        stack.push(c);
                    }
                }
            }
            out
        };
        mesh_entities = descendants
            .iter()
            .copied()
            .filter(|e| world.get::<Mesh3d>(*e).is_some() && world.get::<Aabb>(*e).is_some())
            .collect();
        player_entity = descendants
            .iter()
            .copied()
            .find(|e| world.get::<AnimationPlayer>(*e).is_some());
        if !mesh_entities.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    if mesh_entities.is_empty() {
        return Err("the scene spawned no meshes".into());
    }
    println!(
        "spawned: {} mesh entities, animation player: {}",
        mesh_entities.len(),
        if player_entity.is_some() { "yes" } else { "no" }
    );
    // The model contract (tools/README.md) travels in the scene's extras. Say
    // which entity Bevy put them on, counted in steps below the spawned entity.
    {
        let world = viewer.world();
        let mut level = vec![root];
        let mut depth = 0;
        let mut found = false;
        while !level.is_empty() && !found {
            let mut next = Vec::new();
            for e in level {
                if let Some(extras) = world.get::<GltfSceneExtras>(e) {
                    let name = world.get::<Name>(e).map_or("(unnamed)", |n| n.as_str());
                    println!(
                        "scene extras: on entity {name:?}, {depth} level(s) below the spawned entity: {}",
                        extras.value
                    );
                    found = true;
                }
                if let Some(children) = world.get::<Children>(e) {
                    next.extend(children.iter());
                }
            }
            level = next;
            depth += 1;
        }
        if !found {
            println!("scene extras: (none)");
        }
    }

    // Bounds of the bind pose in world space, used to frame the model.
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    {
        let world = viewer.world();
        for e in &mesh_entities {
            if !args.culling {
                world.entity_mut(*e).insert(NoFrustumCulling);
            }
            let aabb = *world.get::<Aabb>(*e).unwrap();
            let transform = *world.get::<GlobalTransform>(*e).unwrap();
            let (c, h) = (Vec3::from(aabb.center), Vec3::from(aabb.half_extents));
            for i in 0..8 {
                let corner = c + h * Vec3::new(
                    if i & 1 == 0 { -1.0 } else { 1.0 },
                    if i & 2 == 0 { -1.0 } else { 1.0 },
                    if i & 4 == 0 { -1.0 } else { 1.0 },
                );
                let p = transform.transform_point(corner);
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
    }
    println!(
        "bounds (bind pose, world): min ({:.3}, {:.3}, {:.3}) max ({:.3}, {:.3}, {:.3})",
        lo.x, lo.y, lo.z, hi.x, hi.y, hi.z
    );
    let centre = (lo + hi) * 0.5;
    // The diagonal covers every view; the margin leaves room for swinging limbs.
    let frame_height = args.frame_height.unwrap_or((hi - lo).length() * 1.15);

    // ---- animation ------------------------------------------------------
    let node = match (&clip, player_entity) {
        (Some((_, handle, _)), Some(player)) => {
            let world = viewer.world();
            let (graph, node) = AnimationGraph::from_clip(handle.clone());
            let graph = world.resource_mut::<Assets<AnimationGraph>>().add(graph);
            world.entity_mut(player).insert(AnimationGraphHandle(graph));
            let mut p = world.get_mut::<AnimationPlayer>(player).unwrap();
            p.play(node).pause();
            Some((player, node))
        }
        (Some(_), None) => {
            return Err("the scene has no AnimationPlayer (no animated nodes)".into())
        }
        _ => None,
    };

    // ---- render ---------------------------------------------------------
    std::fs::create_dir_all(&args.out).map_err(|e| format!("{}: {e}", args.out.display()))?;
    let captured = viewer.world().resource::<Captured>().clone();
    let mut expected = 0;
    for (index, time) in times.iter().enumerate() {
        if let Some((player, node)) = node {
            let world = viewer.world();
            let mut p = world.get_mut::<AnimationPlayer>(player).unwrap();
            if let Some(active) = p.animation_mut(node) {
                active.seek_to(*time);
            }
        }
        for view in &args.views {
            let (direction, up) = view_direction(view).unwrap();
            {
                let world = viewer.world();
                let mut q =
                    world.query_filtered::<(&mut Transform, &mut Projection), With<ViewerCamera>>();
                let (mut transform, mut projection) =
                    q.single_mut(world).map_err(|e| e.to_string())?;
                *transform =
                    Transform::from_translation(centre + direction * 20.0).looking_at(centre, up);
                if let Projection::Orthographic(o) = projection.as_mut() {
                    o.scaling_mode = ScalingMode::FixedVertical {
                        viewport_height: frame_height,
                    };
                }
            }
            // Pose and camera settle (animation -> transform propagation -> extraction).
            viewer.updates(3)?;
            let name = format!("{prefix}_{clip_label}_{view}_{index:02}.png");
            let sink = captured.clone();
            let image_handle = target
                .as_image()
                .ok_or("render target is not an image")?
                .clone();
            viewer
                .world()
                .spawn(Screenshot::image(image_handle))
                .observe(move |shot: On<ScreenshotCaptured>| {
                    sink.0
                        .lock()
                        .unwrap()
                        .push((name.clone(), shot.image.clone()));
                });
            expected += 1;
            // The readback arrives a frame or two later.
            for _ in 0..200 {
                viewer.update()?;
                if captured.0.lock().unwrap().len() >= expected {
                    break;
                }
            }
            if captured.0.lock().unwrap().len() < expected {
                return Err(format!("no screenshot came back for {view} at {time} s"));
            }
        }
    }

    // ---- save -----------------------------------------------------------
    let frames = std::mem::take(&mut *captured.0.lock().unwrap());
    let mut written = Vec::new();
    for (name, image) in &frames {
        let path = args.out.join(name);
        save_png(image, &path)?;
        written.push(path);
    }
    if args.sheet {
        for view in &args.views {
            let marker = format!("_{clip_label}_{view}_");
            let tiles: Vec<&Image> = frames
                .iter()
                .filter(|(name, _)| name.contains(&marker))
                .map(|(_, image)| image)
                .collect();
            if tiles.is_empty() {
                continue;
            }
            let path = args
                .out
                .join(format!("{prefix}_{clip_label}_{view}_sheet.png"));
            save_png(&contact_sheet(&tiles, 4)?, &path)?;
            written.push(path);
        }
    }
    if let Some(fps) = args.fps {
        for view in &args.views {
            let marker = format!("_{clip_label}_{view}_");
            let names: Vec<&str> = frames
                .iter()
                .filter(|(name, _)| name.contains(&marker))
                .map(|(name, _)| name.as_str())
                .collect();
            if names.is_empty() {
                continue;
            }
            let path = args
                .out
                .join(format!("{prefix}_{clip_label}_{view}_flipbook.html"));
            std::fs::write(&path, flipbook(&names, fps, size))
                .map_err(|e| format!("{}: {e}", path.display()))?;
            written.push(path);
        }
    }
    println!(
        "samples: {} at times {:?} (clip {clip_label:?}), frame height {frame_height:.3} world units",
        times.len(),
        times
    );
    Ok(written)
}

fn save_png(image: &Image, path: &Path) -> Result<(), String> {
    let dynamic = image
        .clone()
        .try_into_dynamic()
        .map_err(|e| format!("cannot convert frame: {e}"))?;
    // Drop alpha: the render target's alpha is not meaningful for a preview.
    dynamic
        .to_rgb8()
        .save(path)
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// A self-contained page that plays the frames (files next to it) in a loop.
fn flipbook(names: &[&str], fps: f32, size: u32) -> String {
    let list = names
        .iter()
        .map(|n| format!("\"{n}\""))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "<!doctype html><meta charset=\"utf-8\"><title>flipbook</title>\n\
<body style=\"background:#222;color:#ccc;font:14px sans-serif\">\n\
<img id=\"f\" width=\"{size}\" height=\"{size}\"><p id=\"t\"></p>\n\
<p>speed <input id=\"s\" type=\"range\" min=\"0.1\" max=\"2\" step=\"0.1\" value=\"1\"></p>\n\
<script>\n\
const names=[{list}],fps={fps};let i=0;\n\
names.forEach(n=>{{new Image().src=n}});\n\
function tick(){{document.getElementById('f').src=names[i];\n\
document.getElementById('t').textContent='frame '+i+' of '+names.length+', '+(i/fps).toFixed(3)+' s';\n\
i=(i+1)%names.length;setTimeout(tick,1000/fps/document.getElementById('s').value)}}\n\
tick();\n\
</script>\n"
    )
}

/// Lays frames out left to right, top to bottom, `columns` per row.
fn contact_sheet(tiles: &[&Image], columns: usize) -> Result<Image, String> {
    let (w, h) = (tiles[0].width() as usize, tiles[0].height() as usize);
    let columns = columns.min(tiles.len()).max(1);
    let rows = tiles.len().div_ceil(columns);
    let mut data = vec![0u8; columns * w * rows * h * 4];
    for (i, tile) in tiles.iter().enumerate() {
        let bytes = tile.data.as_ref().ok_or("frame has no pixel data")?;
        if bytes.len() != w * h * 4 {
            return Err("frames differ in size or are not 8-bit RGBA".into());
        }
        let (col, row) = (i % columns, i / columns);
        for y in 0..h {
            let dst = ((row * h + y) * columns * w + col * w) * 4;
            data[dst..dst + w * 4].copy_from_slice(&bytes[y * w * 4..(y + 1) * w * 4]);
        }
    }
    Ok(Image::new(
        Extent3d {
            width: (columns * w) as u32,
            height: (rows * h) as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        tiles[0].texture_descriptor.format,
        RenderAssetUsages::default(),
    ))
}
