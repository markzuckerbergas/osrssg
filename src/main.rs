use bevy::{app::PluginGroupBuilder, asset::AssetMetaCheck, prelude::*, window::PresentMode};
use osrssg::view::menu::Screen;

mod bench;
#[cfg(not(target_arch = "wasm32"))]
mod shot;

fn main() -> AppExit {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(path) = shot::path_from_args() {
        let mut app = game(shot::engine());
        app.insert_resource(Screen::Game);
        shot::plugin(&mut app, path);
        return app.run();
    }

    let bench = bench::units_wanted();
    let mut app = game(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            // The canvas in web/index.html. Without it winit appends a canvas of its own.
            canvas: Some("#game".into()),
            fit_canvas_to_parent: true,
            present_mode: match bench {
                Some(_) => PresentMode::AutoNoVsync,
                None => PresentMode::AutoVsync,
            },
            ..default()
        }),
        ..default()
    }));
    if let Some(units) = bench {
        app.insert_resource(Screen::Game);
        bench::plugin(&mut app, units);
    }
    app.run()
}

/// The game on top of Bevy's own plugins: `DefaultPlugins` with a window, or without one for
/// `--shot`.
fn game(engine: PluginGroupBuilder) -> App {
    let mut app = App::new();

    #[cfg(not(debug_assertions))]
    app.set_error_handler(warn_unless_panic);

    app.add_plugins(engine.set(AssetPlugin {
        // No .meta files are shipped, so asking for one costs a 404 per asset on the web.
        meta_check: AssetMetaCheck::Never,
        ..default()
    }))
    .add_plugins((osrssg::sim::sim_plugin, osrssg::view::view_plugin));

    #[cfg(target_arch = "wasm32")]
    app.add_systems(Update, mark_first_update.run_if(run_once));

    app
}

/// Release builds log an error returned by a system and keep running. A panic that Bevy caught
/// and passed here stays a panic: logging it would let the game run on with half-applied state.
#[cfg(any(test, not(debug_assertions)))]
fn warn_unless_panic(mut err: BevyError, ctx: bevy::ecs::error::ErrorContext) {
    if let Some(payload) = err.take_payload() {
        std::panic::resume_unwind(payload);
    }
    bevy::ecs::error::warn(err, ctx);
}

/// web/index.html keeps its loading line on screen until it sees this mark.
#[cfg(target_arch = "wasm32")]
fn mark_first_update() {
    if let Some(performance) = web_sys::window().and_then(|window| window.performance()) {
        let _ = performance.mark("game:first-update");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Resource, Default)]
    struct Runs(u32);

    #[test]
    fn a_returned_error_does_not_stop_the_app() {
        let mut app = App::new();
        app.set_error_handler(warn_unless_panic)
            .init_resource::<Runs>()
            .add_systems(
                Update,
                (
                    || -> Result { Err("expected by the test".into()) },
                    |mut runs: ResMut<Runs>| runs.0 += 1,
                )
                    .chain(),
            );

        app.update();
        app.update();

        assert_eq!(app.world().resource::<Runs>().0, 2);
    }

    #[test]
    #[should_panic(expected = "expected by the test")]
    fn a_panic_in_a_system_stays_a_panic() {
        let mut app = App::new();
        app.set_error_handler(warn_unless_panic)
            .add_systems(Update, || panic!("expected by the test"));

        app.update();
    }
}
