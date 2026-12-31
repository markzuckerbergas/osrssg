//! Quiet tunes, with long pauses between them in the game. tools/music.py makes the files.
//!
//! A tune is only fetched when its turn comes, and never before the first click: browsers keep a
//! page silent until then, and the game itself should not have to wait for music.

use bevy::{audio::Volume, prelude::*};

use super::{menu, mixer::Mixer, storage, FrameSet};
use crate::sim::Paused;

const MENU: &str = "midnight_tale";
const GAME: [&str; 3] = [
    "teller_of_the_tales",
    "village_consort",
    "suonatore_di_liuto",
];
pub const VOLUME: f32 = 0.35;
/// While the game stands still behind the menu.
const PAUSED: f32 = 0.5;
/// Seconds to come or go.
const FADE: f32 = 2.0;
/// Seconds from the start of a game to its first tune, and between two tunes.
const FIRST: f32 = 4.0;
const PAUSE: f32 = 80.0;
const MENU_PAUSE: f32 = 10.0;

#[derive(Resource, Clone, Copy, PartialEq, Eq)]
pub struct Music(pub bool);

#[derive(Component, Clone, Copy)]
struct Tune {
    /// The menu's, not one of the game's.
    menu: bool,
}

pub fn plugin(app: &mut App) {
    app.insert_resource(Music(
        storage::read(storage::MUSIC).as_deref() != Some("off"),
    ))
    .add_systems(
        Update,
        (
            conduct,
            remember.run_if(resource_changed::<Music>.and_then(not(resource_added::<Music>))),
        )
            .in_set(FrameSet::Present),
    );
}

fn path(name: &str) -> String {
    format!("music/{name}.ogg")
}

/// What the conductor remembers from frame to frame.
#[derive(Default)]
struct Programme {
    clicked: bool,
    /// Whether the last tune, or the silence after it, belongs to the menu.
    menu: Option<bool>,
    next_at: f32,
    turn: usize,
    playing: bool,
}

fn conduct(
    mut commands: Commands,
    time: Res<Time<Real>>,
    assets: Res<AssetServer>,
    music: Res<Music>,
    paused: Res<Paused>,
    session: Res<menu::Session>,
    mixer: Res<Mixer>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut tunes: Query<(Entity, &Tune, Option<&mut AudioSink>)>,
    mut p: Local<Programme>,
) {
    let now = time.elapsed_secs();
    p.clicked |=
        mouse.get_just_pressed().next().is_some() || keys.get_just_pressed().next().is_some();
    if !p.clicked {
        return;
    }
    let menu = !menu::started(session);
    if p.menu != Some(menu) {
        p.menu = Some(menu);
        p.next_at = now + if menu { 0.0 } else { FIRST };
    }

    let mut playing = false;
    for (e, tune, sink) in &mut tunes {
        let wanted = music.0 && tune.menu == menu;
        playing |= wanted;
        let Some(mut sink) = sink else {
            // Not begun yet: still on its way from the server.
            if !wanted {
                commands.entity(e).despawn();
            }
            continue;
        };
        let full = mixer.volume("music", VOLUME);
        let goal = match (wanted, paused.0 && !menu) {
            (false, _) => 0.0,
            (_, true) => full * PAUSED,
            _ => full,
        };
        let at = sink.volume().to_linear();
        let step = full.max(VOLUME) * time.delta_secs() / FADE;
        let next = at + (goal - at).clamp(-step, step);
        if !wanted && next <= 0.0 {
            commands.entity(e).despawn();
        } else if next != at {
            sink.set_volume(Volume::Linear(next));
        }
    }
    // One has just come to its end.
    if p.playing && !playing && music.0 && p.next_at <= now {
        p.next_at = now + if menu { MENU_PAUSE } else { PAUSE };
    }
    p.playing = playing;

    if music.0 && !playing && (now >= p.next_at || mixer.holds("music")) {
        let name = if menu {
            MENU
        } else {
            p.turn += 1;
            GAME[(p.turn - 1) % GAME.len()]
        };
        debug!("music: {name}");
        let settings = PlaybackSettings::DESPAWN.with_volume(Volume::Linear(0.0));
        commands.spawn((
            Tune { menu },
            AudioPlayer::new(assets.load(path(name))),
            settings,
        ));
        p.playing = true;
    }
}

fn remember(music: Res<Music>) {
    storage::write(storage::MUSIC, if music.0 { "on" } else { "off" });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tune_is_there_and_credited() {
        let bundle: Vec<&str> = include_str!("../../web/assets.txt").lines().collect();
        let credits = include_str!("../../assets/music/CREDITS.md").to_lowercase();
        for name in GAME.into_iter().chain([MENU]) {
            assert!(std::path::Path::new("assets").join(path(name)).is_file());
            assert!(bundle.contains(&path(name).as_str()), "{name}");
            assert!(
                credits.contains(&format!("\"{}\"", name.replace('_', " "))),
                "{name}"
            );
        }
        // The licence asks that the credits go wherever the music goes.
        assert!(bundle.contains(&"music/CREDITS.md"));
    }
}
