//! Everything the player sees and touches. It reads the simulation and answers with
//! [`IssueOrder`](crate::sim::orders::IssueOrder) messages; it never changes the game itself.

pub mod camera;
pub mod fog;
pub mod ground;
pub mod hud;
pub mod lessons;
pub mod menu;
pub mod minimap;
pub mod mixer;
pub mod music;
pub mod overlay;
pub mod pointer;
pub mod sounds;
pub mod storage;
pub mod visuals;
pub mod voices;

use bevy::prelude::*;

/// The order of work inside one frame.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameSet {
    Input,
    Camera,
    Present,
}

pub fn view_plugin(app: &mut App) {
    app.configure_sets(
        Update,
        (FrameSet::Input, FrameSet::Camera, FrameSet::Present).chain(),
    )
    .add_plugins((
        camera::plugin,
        ground::plugin,
        fog::plugin,
        visuals::plugin,
        pointer::plugin,
        hud::plugin,
        overlay::plugin,
        minimap::plugin,
        lessons::plugin,
        menu::plugin,
        (mixer::plugin, music::plugin),
        voices::plugin,
        sounds::plugin,
    ));
}
