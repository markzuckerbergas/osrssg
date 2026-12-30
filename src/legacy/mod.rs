//! The systems the game started with, registered in explicit chains.
//! Later stages replace them piece by piece and then delete this module.
#![allow(clippy::all)]

pub mod animation;
pub mod camera;
pub mod gathering;
pub mod input;
pub mod minimap;
pub mod movement;
pub mod setup;
pub mod spawn_resources;
pub mod types;
pub mod ui;

use bevy::prelude::*;

use crate::{FrameSet, SimSet, SIM};

/// Legacy systems that run without a window.
pub fn sim(app: &mut App) {
    app.add_message::<types::InventoryChanged>()
        .add_systems(
            SIM,
            (movement::move_units, movement::maintain_ground_clearance)
                .chain()
                .in_set(SimSet::Move),
        )
        .add_systems(
            SIM,
            gathering::process_gathering_state_machine.in_set(SimSet::Economy),
        );
}

/// Legacy systems that need a window, input or render assets. Needs [`sim`] as well.
pub fn view(app: &mut App) {
    app.add_message::<types::GatherEvent>()
        .add_message::<types::SelectionChanged>()
        .init_resource::<types::CameraSettings>()
        .init_resource::<types::MinimapSettings>()
        .init_resource::<types::MinimapDragState>()
        .init_resource::<types::GatheringConfig>()
        .add_systems(
            Startup,
            (
                setup::setup_scene,
                animation::setup_animations,
                minimap::setup_minimap,
                ui::setup_game_ui,
                spawn_resources::spawn_resources,
            )
                .chain(),
        )
        .add_systems(
            Update,
            (
                minimap::handle_minimap_drag,
                input::handle_double_click_selection,
                input::handle_drag_selection_start,
                input::handle_drag_selection_update,
                input::handle_drag_selection_complete,
                input::handle_movement_command,
                gathering::issue_gather_task,
            )
                .chain()
                .in_set(FrameSet::Input),
        )
        .add_systems(
            Update,
            (camera::camera_movement, camera::edge_scrolling)
                .chain()
                .in_set(FrameSet::Camera),
        )
        .add_systems(
            Update,
            (
                animation::setup_animation_players,
                animation::animate_units,
                ui::update_inventory_ui,
                minimap::update_minimap,
                minimap::toggle_minimap_visibility,
            )
                .chain()
                .in_set(FrameSet::Present),
        );
}
