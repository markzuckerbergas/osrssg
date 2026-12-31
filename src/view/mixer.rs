//! Trying out volumes while the game runs. With `?mix` at the end of the page's address,
//! web/mixer.js shows a slider for every sound. The two talk through the browser's local storage:
//! the game writes which sounds there are and which were heard, the page writes what it wants.
//! Volumes that turn out right belong into `def()` in sounds.rs.

use std::{collections::HashMap, time::Duration};

use bevy::{prelude::*, time::common_conditions::on_real_timer};
use serde::Deserialize;

use super::{music, sounds, storage, voices};

/// What the page asks for.
#[derive(Deserialize, Default, Debug, PartialEq)]
#[serde(default)]
struct Wishes {
    /// Only those that differ from the game's own.
    volumes: HashMap<String, f32>,
    /// Backgrounds that go on although there is no cause for them.
    hold: Vec<String>,
    /// A sound to play once, and a number that changes with every click.
    play: Option<(String, f64)>,
}

#[derive(Resource, Default)]
pub struct Mixer {
    on: bool,
    wishes: Wishes,
    heard: HashMap<&'static str, u32>,
}

impl Mixer {
    /// The volume to use for a sound whose own volume is `own`.
    pub fn volume(&self, name: &str, own: f32) -> f32 {
        let wanted = self.wishes.volumes.get(name).copied();
        wanted.unwrap_or(own).clamp(0.0, 2.0)
    }

    pub fn holds(&self, name: &str) -> bool {
        self.wishes.hold.iter().any(|n| n == name)
    }

    pub fn note(&mut self, name: &'static str) {
        if self.on {
            *self.heard.entry(name).or_default() += 1;
        }
    }
}

/// The page wants to hear this once.
#[derive(Message)]
pub struct Preview(pub String);

pub fn plugin(app: &mut App) {
    app.insert_resource(Mixer {
        on: asked_for(),
        ..default()
    })
    .add_message::<Preview>()
    .add_systems(Startup, offer.run_if(is_on))
    .add_systems(
        Update,
        exchange
            .run_if(is_on)
            .run_if(on_real_timer(Duration::from_millis(80))),
    );
}

fn is_on(mixer: Res<Mixer>) -> bool {
    mixer.on
}

#[cfg(target_arch = "wasm32")]
fn asked_for() -> bool {
    let query = web_sys::window().and_then(|w| w.location().search().ok());
    query.is_some_and(|q| {
        q.trim_start_matches('?')
            .split('&')
            .any(|p| p == "mix" || p.starts_with("mix="))
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn asked_for() -> bool {
    false
}

/// Name, own volume, and whether it goes on without an end.
fn all() -> Vec<(&'static str, f32, bool)> {
    let mut all = vec![
        ("voices", voices::VOLUME, false),
        ("music", music::VOLUME, true),
    ];
    all.extend(sounds::volumes());
    all
}

fn offer() {
    if let Ok(text) = serde_json::to_string(&all()) {
        storage::write("mixer", &text);
    }
}

fn exchange(
    mut mixer: ResMut<Mixer>,
    mut preview: MessageWriter<Preview>,
    mut told: Local<HashMap<&'static str, u32>>,
) {
    let wishes: Option<Wishes> =
        storage::read("mix").and_then(|text| serde_json::from_str(&text).ok());
    if let Some(wishes) = wishes.filter(|w| *w != mixer.wishes) {
        if let Some((name, _)) = wishes
            .play
            .as_ref()
            .filter(|_| wishes.play != mixer.wishes.play)
        {
            preview.write(Preview(name.clone()));
        }
        mixer.wishes = wishes;
    }
    if *told != mixer.heard {
        told.clone_from(&mixer.heard);
        if let Ok(text) = serde_json::to_string(&*told) {
            storage::write("heard", &text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_can_change_a_volume() {
        let text = r#"{"volumes":{"chop":0.8,"moo":9},"hold":["fire"],"play":["chop",3]}"#;
        let mixer = Mixer {
            wishes: serde_json::from_str(text).unwrap(),
            ..default()
        };
        assert_eq!(mixer.volume("chop", 0.5), 0.8);
        assert_eq!(mixer.volume("moo", 0.5), 2.0);
        assert_eq!(mixer.volume("pick", 0.5), 0.5);
        assert!(mixer.holds("fire") && !mixer.holds("wind"));
    }

    #[test]
    fn every_sound_has_a_name_of_its_own() {
        let mut names: Vec<_> = all().into_iter().map(|(name, ..)| name).collect();
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
    }
}
