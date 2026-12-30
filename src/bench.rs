//! `--bench <n>` natively, `?bench=<n>` in the browser: a larger map with `n` extra characters
//! that walk about all the time. After [`WARM_UP`] seconds it measures [`MEASURE`] seconds of
//! frames, logs one line that starts with `BENCH`, and natively exits.
//!
//! Browsers cap the frame rate at the display's. To see the real cost, start Chrome with
//! `--disable-frame-rate-limit --disable-gpu-vsync` (see web/tools/cdp_run.mjs).

use bevy::prelude::*;
use osrssg::sim::{
    defs::{UnitKind, VisualId},
    grid::Grid,
    nav::{random_free_cell, PathScratch},
    orders::{IssueOrder, Order, UnitOrder},
    skills::Skills,
    world::{spawn_unit, MapSpec},
};
use rand::{rngs::ChaCha8Rng, RngExt, SeedableRng};

const WARM_UP: f32 = 4.0;
const MEASURE: f32 = 10.0;

#[derive(Resource)]
struct Bench {
    units: u32,
    rng: ChaCha8Rng,
}

#[derive(Component)]
struct Walker;

#[cfg(not(target_arch = "wasm32"))]
pub fn units_wanted() -> Option<u32> {
    let mut args = std::env::args().skip_while(|a| a != "--bench").skip(1);
    args.next()?.parse().ok()
}

#[cfg(target_arch = "wasm32")]
pub fn units_wanted() -> Option<u32> {
    let query = web_sys::window()?.location().search().ok()?;
    let mut pairs = query.trim_start_matches('?').split('&');
    pairs.find_map(|p| p.strip_prefix("bench="))?.parse().ok()
}

pub fn plugin(app: &mut App, units: u32) {
    app.insert_resource(MapSpec {
        size: IVec2::splat(96),
        trees: 300,
        rocks_per_kind: 40,
        wolves: 0,
        ..default()
    })
    .insert_resource(Bench {
        units,
        rng: ChaCha8Rng::seed_from_u64(1),
    })
    .add_systems(PostStartup, spawn_walkers)
    .add_systems(FixedUpdate, keep_walking)
    .add_systems(Last, measure);
}

fn spawn_walkers(mut commands: Commands, mut grid: ResMut<Grid>, mut bench: ResMut<Bench>) {
    let size = grid.size();
    for i in 0..bench.units {
        let Some(at) = random_free_cell(&grid, &mut bench.rng, IVec2::ZERO, size) else {
            return;
        };
        let visual = VisualId::Character((i % 2) as u8);
        spawn_unit(&mut commands, &mut grid, UnitKind::Character, visual, at)
            .insert((Walker, Skills::default()));
    }
}

fn keep_walking(
    grid: Res<Grid>,
    mut bench: ResMut<Bench>,
    walkers: Query<(Entity, &UnitOrder), With<Walker>>,
    mut orders: MessageWriter<IssueOrder>,
) {
    let size = grid.size();
    for (e, order) in &walkers {
        if *order == UnitOrder::Idle {
            let to = IVec2::new(
                bench.rng.random_range(0..size.x),
                bench.rng.random_range(0..size.y),
            );
            orders.write(IssueOrder {
                units: vec![e],
                order: Order::Move { to },
            });
        }
    }
}

fn measure(
    time: Res<Time<Real>>,
    bench: Res<Bench>,
    paths: Res<PathScratch>,
    mut frames: Local<Vec<f32>>,
    mut done: Local<bool>,
    mut exit: MessageWriter<AppExit>,
) {
    let t = time.elapsed_secs();
    if t < WARM_UP || *done {
        return;
    }
    if t < WARM_UP + MEASURE {
        frames.push(time.delta_secs() * 1000.0);
        return;
    }
    *done = true;
    frames.sort_by(f32::total_cmp);
    if frames.is_empty() {
        error!("BENCH no frame was drawn during the measurement");
        return;
    }
    let at = |share: f32| frames[((frames.len() - 1) as f32 * share) as usize];
    info!(
        "BENCH units {} frames {} mean {:.2} ms median {:.2} ms p95 {:.2} ms p99 {:.2} ms worst {:.2} ms paths {}",
        bench.units,
        frames.len(),
        frames.iter().sum::<f32>() / frames.len() as f32,
        at(0.5),
        at(0.95),
        at(0.99),
        at(1.0),
        paths.searches,
    );
    if cfg!(not(target_arch = "wasm32")) {
        exit.write(AppExit::Success);
    }
}
