use bevy::prelude::*;

#[test]
fn sim_plugin_runs_headless() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, osrssg::sim_plugin));

    for _ in 0..10 {
        app.update();
    }
}
