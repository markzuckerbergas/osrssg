use bevy::prelude::*;

pub mod legacy;

/// Per rendered frame. Configured in `Update` as `(Input, Camera, Present).chain()`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameSet {
    Input,
    Camera,
    Present,
}

/// Per simulation tick. Configured in [`SIM`] as `(Orders, Plan, Move, Economy, Activity).chain()`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SimSet {
    Orders,
    Plan,
    Move,
    Economy,
    Activity,
}

pub const SIM_HZ: f64 = 20.0;

/// The schedule the simulation runs in. `FixedUpdate` from stage 3.
pub const SIM: Update = Update;

/// Everything a headless test needs.
pub fn sim_plugin(app: &mut App) {
    configure_sim_sets(app);
    legacy::sim(app);
}

/// Everything that needs a window. Add it together with [`sim_plugin`].
pub fn view_plugin(app: &mut App) {
    configure_frame_sets(app);
    legacy::view(app);
}

fn configure_sim_sets(app: &mut App) {
    app.configure_sets(
        SIM,
        (
            SimSet::Orders,
            SimSet::Plan,
            SimSet::Move,
            SimSet::Economy,
            SimSet::Activity,
        )
            .chain(),
    );
}

fn configure_frame_sets(app: &mut App) {
    app.configure_sets(
        Update,
        (FrameSet::Input, FrameSet::Camera, FrameSet::Present).chain(),
    )
    // While SIM is Update the simulation runs inside the frame, between input and camera.
    .configure_sets(SIM, (FrameSet::Input, SimSet::Orders).chain())
    .configure_sets(SIM, (SimSet::Activity, FrameSet::Camera).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Resource, Default)]
    struct Trace(Vec<&'static str>);

    fn probe(name: &'static str) -> impl FnMut(ResMut<Trace>) {
        move |mut trace| trace.0.push(name)
    }

    #[test]
    fn sim_sets_run_in_order_between_input_and_camera() {
        let mut app = App::new();
        app.init_resource::<Trace>();
        configure_sim_sets(&mut app);
        configure_frame_sets(&mut app);
        // Registered in reverse, so registration order cannot produce the expected trace.
        app.add_systems(Update, probe("present").in_set(FrameSet::Present))
            .add_systems(Update, probe("camera").in_set(FrameSet::Camera))
            .add_systems(SIM, probe("activity").in_set(SimSet::Activity))
            .add_systems(SIM, probe("economy").in_set(SimSet::Economy))
            .add_systems(SIM, probe("move").in_set(SimSet::Move))
            .add_systems(SIM, probe("plan").in_set(SimSet::Plan))
            .add_systems(SIM, probe("orders").in_set(SimSet::Orders))
            .add_systems(Update, probe("input").in_set(FrameSet::Input));

        app.update();

        assert_eq!(
            app.world().resource::<Trace>().0,
            ["input", "orders", "plan", "move", "economy", "activity", "camera", "present"]
        );
    }
}
