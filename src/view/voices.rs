//! What Emilio and José say when they are chosen or get an order.
//!
//! The clips are the files `voices/<voice>/<line>_<number>.ogg` listed in web/assets.txt, cut from
//! one recording by tools/voices.py. A line may have any number of variations. Without any, the more
//! general line named in [`Line::instead`] is said, or nothing.

use bevy::{audio::PlaybackMode, platform::collections::HashMap, prelude::*};

use super::{
    menu,
    mixer::{Mixer, Preview},
    pointer::Selected,
    storage, FrameSet,
};
use crate::sim::{
    defs::{RecipeId, ToolKind, UnitKind},
    items::GroundItem,
    orders::{IssueOrder, Order},
    units::Character,
    world::{Building, ResourceNode},
    Feedback, Refusal,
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
    Chop,
    Mine,
    Smelt,
    Forge,
    Cook,
    Hunt,
    Bank,
    PickUp,
    NeedsTool,
    BagFull,
    NothingLeft,
    Attacked,
    LevelUp,
}

impl Line {
    const ALL: [Self; 18] = [
        Self::Select,
        Self::Move,
        Self::Work,
        Self::Fight,
        Self::Refuse,
        Self::Chop,
        Self::Mine,
        Self::Smelt,
        Self::Forge,
        Self::Cook,
        Self::Hunt,
        Self::Bank,
        Self::PickUp,
        Self::NeedsTool,
        Self::BagFull,
        Self::NothingLeft,
        Self::Attacked,
        Self::LevelUp,
    ];

    /// What to say while there is no recording of this line.
    fn instead(self) -> Option<Self> {
        match self {
            Self::Chop
            | Self::Mine
            | Self::Smelt
            | Self::Forge
            | Self::Cook
            | Self::Bank
            | Self::PickUp => Some(Self::Work),
            Self::Hunt => Some(Self::Fight),
            Self::NeedsTool | Self::BagFull | Self::NothingLeft => Some(Self::Refuse),
            _ => None,
        }
    }

    fn file(self) -> &'static str {
        match self {
            Self::Select => "select",
            Self::Move => "move",
            Self::Work => "work",
            Self::Fight => "fight",
            Self::Refuse => "refuse",
            Self::Chop => "chop",
            Self::Mine => "mine",
            Self::Smelt => "smelt",
            Self::Forge => "forge",
            Self::Cook => "cook",
            Self::Hunt => "hunt",
            Self::Bank => "bank",
            Self::PickUp => "pickup",
            Self::NeedsTool => "needtool",
            Self::BagFull => "bagfull",
            Self::NothingLeft => "nothingleft",
            Self::Attacked => "attacked",
            Self::LevelUp => "levelup",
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
fn answer(order: &Order, about: impl Fn(Entity) -> Line) -> Option<Line> {
    match order {
        Order::Move { .. } => Some(Line::Move),
        Order::Interact { target } => Some(about(*target)),
        Order::Craft { recipe, .. } => Some(making(*recipe)),
        Order::Store { .. } | Order::Take { .. } => Some(Line::Bank),
        Order::Stop | Order::Eat { .. } => None,
    }
}

fn making(recipe: RecipeId) -> Line {
    match recipe {
        RecipeId::BronzeBar | RecipeId::IronBar => Line::Smelt,
        RecipeId::CookedMeat => Line::Cook,
        RecipeId::BronzeSword
        | RecipeId::IronHatchet
        | RecipeId::IronPickaxe
        | RecipeId::IronSword => Line::Forge,
    }
}

type Thing<'a> = (
    Option<&'a UnitKind>,
    Option<&'a ResourceNode>,
    Option<&'a Building>,
    Has<GroundItem>,
);

/// What is said when sent to this thing.
fn about(
    thing: (
        Option<&UnitKind>,
        Option<&ResourceNode>,
        Option<&Building>,
        bool,
    ),
) -> Line {
    match thing {
        (Some(UnitKind::Character), ..) => Line::Move,
        (Some(UnitKind::Cow), ..) => Line::Hunt,
        (Some(UnitKind::Wolf), ..) => Line::Fight,
        (_, Some(node), ..) => match node.kind.def().tool {
            ToolKind::Hatchet => Line::Chop,
            ToolKind::Pickaxe => Line::Mine,
        },
        (_, _, Some(building), _) => match building.kind.def().recipes.first() {
            Some(recipe) => making(*recipe),
            None => Line::Bank,
        },
        (_, _, _, true) => Line::PickUp,
        _ => Line::Work,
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
    things: Query<Thing>,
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
    let about = |e| things.get(e).map_or(Line::Work, about);
    for IssueOrder { units, order } in orders.read() {
        // Animals get orders too. Of several characters the first one answers.
        let who = units.iter().filter_map(|e| crew.get(*e).ok());
        let who = who.filter(|(_, selected)| *selected).map(|(c, _)| c.index);
        if let (Some(who), Some(line)) = (who.min(), answer(order, about)) {
            *wanted = Some((now + THINKING, who, line));
        }
    }
    let talking = current.filter(|(e, ..)| playing.contains(*e));
    let quiet = talking.is_none() && wanted.is_none();
    for message in feedback.read() {
        let (unit, line) = match message {
            Feedback::Refused { unit, why } => {
                let line = match why {
                    Refusal::NeedsTool(_) => Line::NeedsTool,
                    Refusal::BagFull => Line::BagFull,
                    Refusal::NothingLeft(_) => Line::NothingLeft,
                    _ => Line::Refuse,
                };
                (unit, line)
            }
            // News interrupts nobody.
            Feedback::Hunted { unit } if quiet => (unit, Line::Attacked),
            Feedback::LevelUp { unit, .. } if quiet => (unit, Line::LevelUp),
            _ => continue,
        };
        let news = matches!(line, Line::NothingLeft | Line::Attacked | Line::LevelUp);
        if let Ok((c, selected)) = crew.get(*unit) {
            if selected || news {
                *wanted = Some((now, c.index, line));
            }
        }
    }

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
    let voice = VOICES[usize::from(who) % VOICES.len()];
    let recorded = |line: &Line| {
        let clips = voices.0.get(&(voice, *line));
        clips.is_some_and(|c| !c.variations.is_empty())
    };
    let Some(line) = Some(line).filter(recorded).or(line.instead()) else {
        return;
    };
    if talking.is_some_and(|(_, w, l)| (w, l) == (who, line)) {
        return;
    }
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
    use crate::sim::defs::{BuildingKind, ResourceKind};

    #[test]
    fn everybody_has_two_variations_of_every_line_or_a_replacement() {
        for voice in VOICES {
            for line in Line::ALL {
                let clips = clips_of(voice, line);
                let spare = match line.instead() {
                    Some(other) => clips_of(voice, other).len(),
                    None => 0,
                };
                let optional = matches!(line, Line::Attacked | Line::LevelUp);
                assert!(clips.len().max(spare) >= 2 || optional, "{voice}: {line:?}");
                for clip in clips {
                    assert!(std::path::Path::new("assets").join(clip).is_file());
                }
            }
        }
    }

    #[test]
    fn the_answer_fits_the_order() {
        let mut world = World::new();
        let target = world.spawn_empty().id();
        let tree = ResourceNode::full(ResourceKind::Tree);
        let rock = ResourceNode::full(ResourceKind::CoalRock);
        let building = |kind| Building { kind };
        let (house, fire) = (building(BuildingKind::House), building(BuildingKind::Fire));
        for (thing, line) in [
            ((Some(&UnitKind::Cow), None, None, false), Line::Hunt),
            ((Some(&UnitKind::Wolf), None, None, false), Line::Fight),
            ((None, Some(&tree), None, false), Line::Chop),
            ((None, Some(&rock), None, false), Line::Mine),
            ((None, None, Some(&house), false), Line::Bank),
            ((None, None, Some(&fire), false), Line::Cook),
            ((None, None, None, true), Line::PickUp),
        ] {
            let order = Order::Interact { target };
            assert_eq!(answer(&order, |_| about(thing)), Some(line));
        }
        let answer = |order| answer(&order, |_| Line::Work);
        let recipe = RecipeId::IronSword;
        let forge = Order::Craft {
            station: target,
            recipe,
            count: 1,
        };
        assert_eq!(answer(forge), Some(Line::Forge));
        assert_eq!(answer(Order::Move { to: IVec2::ONE }), Some(Line::Move));
        assert_eq!(answer(Order::Stop), None);
    }
}
