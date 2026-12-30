//! What the explicit chains in `legacy::sim` and `legacy::view` are there for.
//!
//! The whole game is registered on Bevy's own plugins, but with no window, no render backend and
//! no model file, so these run anywhere `cargo test` runs.

use bevy::{
    asset::AssetMetaCheck,
    ecs::schedule::{NodeId, ScheduleLabel},
    input::{mouse::MouseButtonInput, ButtonState},
    log::LogPlugin,
    prelude::*,
    render::{settings::WgpuSettings, RenderPlugin},
    window::{ExitCondition, PrimaryWindow},
    winit::WinitPlugin,
};
use osrssg::legacy::types::{
    Controllable, DragSelection, DragSelectionBox, ResourceNode, StaticObstacle,
};

fn game() -> App {
    // An empty folder: the scene asks for a model, and these tests must not depend on one.
    let no_assets = concat!(env!("CARGO_TARGET_TMPDIR"), "/no-assets");
    std::fs::create_dir_all(no_assets).unwrap();

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(RenderPlugin {
                render_creation: WgpuSettings {
                    backends: None,
                    ..default()
                }
                .into(),
                ..default()
            })
            .set(AssetPlugin {
                file_path: no_assets.into(),
                meta_check: AssetMetaCheck::Never,
                ..default()
            })
            .disable::<WinitPlugin>()
            // The logger is global and can be installed once per process; tests share one.
            .disable::<LogPlugin>(),
    )
    .add_plugins((osrssg::sim_plugin, osrssg::view_plugin));
    app
}

/// The legacy systems of a schedule in the order it runs them, each with its graph node.
fn legacy_systems(app: &App, label: impl ScheduleLabel) -> Vec<(String, NodeId)> {
    let schedule = app.world().resource::<Schedules>().get(label).unwrap();
    schedule
        .systems()
        .unwrap()
        .map(|(key, system)| (system.name().to_string(), NodeId::System(key)))
        .filter(|(name, _)| name.starts_with("osrssg::legacy::"))
        .map(|(name, node)| (name.rsplit("::").next().unwrap().to_string(), node))
        .collect()
}

/// Asserts that `label` holds exactly the systems in `chains`, in that order, and that each
/// system has an explicit "runs after" edge to the one before it in its chain. The edge is what
/// `.chain()` adds: without it the order is not fixed and one system does not see the entities
/// the other spawned.
fn assert_chains(app: &App, label: impl ScheduleLabel + Clone, chains: &[&[&str]]) {
    let systems = legacy_systems(app, label.clone());
    let names: Vec<&str> = systems.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, chains.concat(), "systems registered in {label:?}");

    let schedule = app.world().resource::<Schedules>().get(label).unwrap();
    let edges = schedule.graph().dependency().graph();
    let node = |name: &str| systems.iter().find(|(n, _)| n == name).unwrap().1;
    for chain in chains {
        for pair in chain.windows(2) {
            assert!(
                edges.contains_edge(node(pair[0]), node(pair[1])),
                "{} and {} are registered together but not chained",
                pair[0],
                pair[1]
            );
        }
    }
}

#[test]
fn every_legacy_tuple_is_one_chain() {
    let mut app = game();
    app.update();

    assert_chains(
        &app,
        Startup,
        &[&[
            "setup_scene",
            "setup_animations",
            "setup_minimap",
            "setup_game_ui",
            "spawn_resources",
        ]],
    );
    assert_chains(
        &app,
        Update,
        &[
            &[
                "handle_minimap_drag",
                "handle_double_click_selection",
                "handle_drag_selection_start",
                "handle_drag_selection_update",
                "handle_drag_selection_complete",
                "handle_movement_command",
                "issue_gather_task",
            ],
            &["move_units", "maintain_ground_clearance"],
            &["process_gathering_state_machine"],
            &["camera_movement", "edge_scrolling"],
            &[
                "setup_animation_players",
                "animate_units",
                "update_inventory_ui",
                "update_minimap",
                "toggle_minimap_visibility",
            ],
        ],
    );
}

fn ground_positions<F: bevy::ecs::query::QueryFilter>(app: &mut App) -> Vec<Vec2> {
    let world = app.world_mut();
    let mut query = world.query_filtered::<&Transform, F>();
    query.iter(world).map(|t| t.translation.xz()).collect()
}

/// `spawn_resources` keeps nodes 1.5 away from units and boxes, which it can only do if it runs
/// after `setup_scene` and sees what that spawned. Placement is random, so many starts are
/// checked: without the chain about nine starts in ten break the rule.
#[test]
fn resource_nodes_keep_clear_of_units_and_boxes() {
    for start in 0..25 {
        let mut app = game();
        app.update();

        let units = ground_positions::<With<Controllable>>(&mut app);
        let boxes = ground_positions::<(With<StaticObstacle>, Without<ResourceNode>)>(&mut app);
        let nodes = ground_positions::<With<ResourceNode>>(&mut app);
        assert_eq!((units.len(), boxes.len()), (3, 6), "start {start}");
        assert!(!nodes.is_empty(), "start {start}");

        for node in &nodes {
            for other in units.iter().chain(&boxes) {
                assert!(
                    node.distance(*other) >= 1.5,
                    "start {start}: node at {node} is too close to the unit or box at {other}"
                );
            }
        }
    }
}

fn count<F: bevy::ecs::query::QueryFilter>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query_filtered::<(), F>().iter(world).count()
}

/// A click that goes down and up within one frame: `handle_drag_selection_complete` must see
/// the selection that `handle_drag_selection_start` spawned in that same frame and remove it.
/// Otherwise the rectangle stays on screen until the next click.
#[test]
fn a_press_and_release_in_one_frame_leaves_no_selection_box() {
    let mut app = game();
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    app.update();
    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .set_cursor_position(Some(Vec2::new(300.0, 300.0)));

    // First a press held over a frame, to prove that this setup starts a selection at all.
    let mouse = |app: &mut App, state| {
        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Left,
            state,
            window,
        });
    };
    mouse(&mut app, ButtonState::Pressed);
    app.update();
    assert_eq!(count::<With<DragSelection>>(&mut app), 1);
    assert_eq!(count::<With<DragSelectionBox>>(&mut app), 1);
    mouse(&mut app, ButtonState::Released);
    app.update();
    assert_eq!(count::<With<DragSelection>>(&mut app), 0);
    assert_eq!(count::<With<DragSelectionBox>>(&mut app), 0);

    mouse(&mut app, ButtonState::Pressed);
    mouse(&mut app, ButtonState::Released);
    app.update();
    assert_eq!(count::<With<DragSelection>>(&mut app), 0);
    assert_eq!(count::<With<DragSelectionBox>>(&mut app), 0);
}
