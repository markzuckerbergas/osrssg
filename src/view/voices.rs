//! What Emilio and José say when they are chosen or get an order.
//!
//! The clips are the files `voices/<voice>/<line>_<number>.ogg` listed in web/assets.txt, cut from
//! one recording by tools/voices.py. A line may have any number of variations; without any it is
//! silent.

use bevy::{audio::PlaybackMode, platform::collections::HashMap, prelude::*};

use super::{
    menu,
    mixer::{Mixer, Preview},
    pointer::Selected,
    storage, FrameSet,
};
use crate::sim::{
    defs::UnitKind,
    orders::{IssueOrder, Order},
    units::Character,
    Feedback,
};

/// The voice of each character, by index. Emilio borrows José's until there is a recording.
const VOICES: [&str; 2] = ["jose", "jose"];
/// Leaves room for what else is heard at the same time.
pub const VOLUME: f32 = 0.85;
/// An order is acknowledged this much later, so that a refusal can take its place.
const THINKING: f32 = 0.12;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Line {
    Select,
    Move,
    Work,
    Fight,
    Refuse,
}

impl Line {
    const ALL: [Self; 5] = [
        Self::Select,
        Self::Move,
        Self::Work,
        Self::Fight,
        Self::Refuse,
    ];

    fn file(self) -> &'static str {
        match self {
            Self::Select => "select",
            Self::Move => "move",
            Self::Work => "work",
            Self::Fight => "fight",
            Self::Refuse => "refuse",
        }
    }
}

/// The player chose this character, by whatever means.
#[derive(Message, Clone, Copy)]
pub struct Chosen(pub Entity);

#[derive(Resource, Clone, Copy, PartialEq, Eq)]
pub struct Sound(pub bool);

struct Clips {
    variations: Vec<Handle<AudioSource>>,
    next: usize,
}

#[derive(Resource)]
struct Voices(HashMap<(&'static str, Line), Clips>);

pub fn plugin(app: &mut App) {
    app.insert_resource(Sound(
        storage::read(storage::SOUND).as_deref() != Some("off"),
    ))
    .add_message::<Chosen>()
    .add_systems(Startup, load)
    .add_systems(
        Update,
        (
            speak.run_if(menu::started),
            remember.run_if(resource_changed::<Sound>.and_then(not(resource_added::<Sound>))),
        )
            .in_set(FrameSet::Present),
    );
}

fn clips_of(voice: &str, line: Line) -> Vec<&'static str> {
    let start = format!("voices/{voice}/{}_", line.file());
    include_str!("../../web/assets.txt")
        .lines()
        .filter(|path| path.starts_with(&start))
        .collect()
}

fn load(mut commands: Commands, assets: Res<AssetServer>) {
    let mut voices = HashMap::default();
    for voice in VOICES {
        for line in Line::ALL {
            let variations = clips_of(voice, line)
                .into_iter()
                .map(|path| assets.load(path))
                .collect();
            voices.insert(
                (voice, line),
                Clips {
                    variations,
                    next: 0,
                },
            );
        }
    }
    commands.insert_resource(Voices(voices));
}

/// What is said to an order. Eating and stopping need no answer.
fn answer(order: &Order, is_animal: impl Fn(Entity) -> bool) -> Option<Line> {
    match order {
        Order::Move { .. } => Some(Line::Move),
        Order::Interact { target } if is_animal(*target) => Some(Line::Fight),
        Order::Stop | Order::Eat { .. } => None,
        _ => Some(Line::Work),
    }
}

/// One voice at a time. A new line cuts off the old one, but nobody starts the same kind of line
/// again while still saying it.
fn speak(
    mut commands: Commands,
    time: Res<Time<Real>>,
    sound: Res<Sound>,
    mut mixer: ResMut<Mixer>,
    mut preview: MessageReader<Preview>,
    mut voices: ResMut<Voices>,
    mut chosen: MessageReader<Chosen>,
    mut orders: MessageReader<IssueOrder>,
    mut feedback: MessageReader<Feedback>,
    crew: Query<(&Character, Has<Selected>)>,
    kinds: Query<&UnitKind>,
    playing: Query<(), With<AudioPlayer>>,
    mut current: Local<Option<(Entity, u8, Line)>>,
    mut wanted: Local<Option<(f32, u8, Line)>>,
) {
    let now = time.elapsed_secs();
    for Chosen(who) in chosen.read() {
        if let Ok((c, _)) = crew.get(*who) {
            *wanted = Some((now, c.index, Line::Select));
        }
    }
    if preview.read().any(|p| p.0 == "voices") {
        *wanted = Some((now, 0, Line::Select));
    }
    let is_animal = |e| kinds.get(e).is_ok_and(|k| *k != UnitKind::Character);
    for IssueOrder { units, order } in orders.read() {
        // Animals get orders too. Of several characters the first one answers.
        let who = units.iter().filter_map(|e| crew.get(*e).ok());
        let who = who.filter(|(_, selected)| *selected).map(|(c, _)| c.index);
        if let (Some(who), Some(line)) = (who.min(), answer(order, is_animal)) {
            *wanted = Some((now + THINKING, who, line));
        }
    }
    for message in feedback.read() {
        if let Feedback::Refused { unit, .. } = message {
            if let Ok((c, true)) = crew.get(*unit) {
                *wanted = Some((now, c.index, Line::Refuse));
            }
        }
    }

    let talking = current.filter(|(e, ..)| playing.contains(*e));
    if !sound.0 {
        *wanted = None;
        if let Some((e, ..)) = talking {
            commands.entity(e).despawn();
        }
        return;
    }
    let Some((_, who, line)) = wanted.filter(|(at, ..)| *at <= now) else {
        return;
    };
    *wanted = None;
    if talking.is_some_and(|(_, w, l)| (w, l) == (who, line)) {
        return;
    }
    let voice = VOICES[usize::from(who) % VOICES.len()];
    let Some(clips) = voices.0.get_mut(&(voice, line)) else {
        return;
    };
    // Taking turns: never the same one twice in a row.
    let Some(clip) = clips.variations.get(clips.next).cloned() else {
        return;
    };
    clips.next = (clips.next + 1) % clips.variations.len();
    if let Some((e, ..)) = talking {
        commands.entity(e).despawn();
    }
    let settings = PlaybackSettings {
        mode: PlaybackMode::Despawn,
        volume: bevy::audio::Volume::Linear(mixer.volume("voices", VOLUME)),
        ..default()
    };
    mixer.note("voices");
    debug!("voice {who}: {line:?}");
    let e = commands.spawn((AudioPlayer(clip), settings)).id();
    *current = Some((e, who, line));
}

fn remember(sound: Res<Sound>) {
    storage::write(storage::SOUND, if sound.0 { "on" } else { "off" });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everybody_has_two_variations_of_every_line() {
        for voice in VOICES {
            for line in Line::ALL {
                let clips = clips_of(voice, line);
                assert!(clips.len() >= 2, "{voice}: {line:?}");
                for clip in clips {
                    assert!(std::path::Path::new("assets").join(clip).is_file());
                }
            }
        }
    }

    #[test]
    fn the_answer_fits_the_order() {
        let mut world = World::new();
        let (cow, tree) = (world.spawn_empty().id(), world.spawn_empty().id());
        let answer = |order| answer(&order, |e| e == cow);
        assert_eq!(answer(Order::Interact { target: cow }), Some(Line::Fight));
        assert_eq!(answer(Order::Interact { target: tree }), Some(Line::Work));
        assert_eq!(answer(Order::Move { to: IVec2::ONE }), Some(Line::Move));
        assert_eq!(answer(Order::Stop), None);
    }
}
