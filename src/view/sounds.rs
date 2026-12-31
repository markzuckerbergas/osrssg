//! Everything that is heard except the voices: tools, fights, animals, stations, the weather.
//!
//! The files are `sounds/<name>_<number>.ogg`, variations that take turns, and `sounds/<name>.ogg`
//! for what goes on and on. tools/sounds.py makes them and lists them in web/assets.txt.

use bevy::{
    audio::{PlaybackMode, Volume},
    platform::collections::HashMap,
    prelude::*,
};

use super::{
    camera::CameraFocus,
    menu,
    mixer::{Mixer, Preview},
    pointer::{Hovered, HudAction},
    visuals::Beat,
    voices::Sound,
    FrameSet,
};
use crate::sim::{
    defs::{BuildingKind, ItemUse, ResourceKind, UnitKind},
    grid::world_to_cell,
    orders::{CraftPhase, UnitOrder},
    units::{Character, Held, Tile},
    vision::Vision,
    world::{Building, ResourceNode},
    Feedback, Paused,
};

/// No more than this many at once, the background aside.
const MOST: usize = 14;
/// Of everything here, so that a voice stands out and the sum of all does not distort.
const MASTER: f32 = 0.75;
/// Up or down by this part, so that one does not hear the same axe twice.
const PITCH: f32 = 0.06;
/// Seconds the background takes to come or go.
const FADE: f32 = 0.7;
/// Seconds between two moos, at least and at most.
const MOO: (f32, f32) = (7.0, 18.0);
/// A cow in sight is heard this much from anywhere, so that it can be found.
const FAR_COW: f32 = 0.18;

#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Effect {
    Chop,
    Pick,
    Anvil,
    Punch,
    Slash,
    Miss,
    Fall,
    Timber,
    Item,
    Bite,
    Bank,
    Growl,
    Moo,
    Step,
    Level,
    Down,
    Ignite,
    Click,
}

impl Effect {
    const ALL: [Self; 18] = [
        Self::Chop,
        Self::Pick,
        Self::Anvil,
        Self::Punch,
        Self::Slash,
        Self::Miss,
        Self::Fall,
        Self::Timber,
        Self::Item,
        Self::Bite,
        Self::Bank,
        Self::Growl,
        Self::Moo,
        Self::Step,
        Self::Level,
        Self::Down,
        Self::Ignite,
        Self::Click,
    ];

    /// File name, volume, and the seconds that must pass before it is played again.
    fn def(self) -> (&'static str, f32, f32) {
        match self {
            Self::Chop => ("chop", 0.55, 0.05),
            Self::Pick => ("pick", 0.5, 0.05),
            Self::Anvil => ("anvil", 0.35, 0.05),
            Self::Punch => ("punch", 0.55, 0.05),
            Self::Slash => ("slash", 0.55, 0.05),
            Self::Miss => ("miss", 0.3, 0.05),
            Self::Fall => ("fall", 0.5, 0.1),
            Self::Timber => ("timber", 0.55, 0.2),
            Self::Item => ("item", 0.3, 0.1),
            Self::Bite => ("bite", 0.45, 0.2),
            Self::Bank => ("bank", 0.4, 0.4),
            Self::Growl => ("growl", 0.7, 2.5),
            Self::Moo => ("moo", 0.4, 1.0),
            Self::Step => ("step", 0.1, 0.1),
            // Attack and strength often rise with the same blow.
            Self::Level => ("level", 0.35, 1.0),
            Self::Down => ("down", 0.5, 1.0),
            Self::Ignite => ("ignite", 0.35, 1.0),
            Self::Click => ("click", 0.4, 0.05),
        }
    }

    /// Tunes keep their pitch.
    fn varies(self) -> bool {
        !matches!(self, Self::Level | Self::Down | Self::Click)
    }
}

/// What sounds without an end while its cause lasts.
#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Background {
    Fire,
    Sizzle,
    Furnace,
    Birds,
    Wind,
}

impl Background {
    const ALL: [Self; 5] = [
        Self::Fire,
        Self::Sizzle,
        Self::Furnace,
        Self::Birds,
        Self::Wind,
    ];

    fn def(self) -> (&'static str, f32) {
        match self {
            Self::Fire => ("fire", 0.4),
            Self::Sizzle => ("sizzle", 0.45),
            Self::Furnace => ("furnace", 0.6),
            Self::Birds => ("birds", 0.3),
            Self::Wind => ("wind", 0.15),
        }
    }
}

struct Clips {
    variations: Vec<Handle<AudioSource>>,
    next: usize,
    /// When it was last played.
    last: f32,
}

struct Due {
    at: f32,
    effect: Effect,
    volume: f32,
}

#[derive(Resource, Default)]
struct Sounds {
    clips: HashMap<Effect, Clips>,
    background: HashMap<Background, Handle<AudioSource>>,
    due: Vec<Due>,
    dice: u32,
}

impl Sounds {
    /// Even steps through 0..1 that never repeat. Good enough for pitch and cows.
    fn roll(&mut self) -> f32 {
        self.dice = self.dice.wrapping_add(1);
        (f64::from(self.dice) * 0.618_033_988_75).fract() as f32
    }

    fn play(&mut self, effect: Effect, at: f32, volume: f32) {
        if volume > 0.01 {
            self.due.push(Due { at, effect, volume });
        }
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Sounds>()
        .add_systems(Startup, load)
        .add_systems(
            Update,
            (
                (beats, events, cows.run_if(|paused: Res<Paused>| !paused.0)).run_if(menu::started),
                background,
                clicks,
                preview,
                play,
            )
                .chain()
                .in_set(FrameSet::Present),
        );
}

/// Name, volume, and whether it goes on without an end.
pub fn volumes() -> impl Iterator<Item = (&'static str, f32, bool)> {
    let effects = Effect::ALL.map(|e| (e.def().0, e.def().1, false));
    let backgrounds = Background::ALL.map(|b| (b.def().0, b.def().1, true));
    std::iter::once(("master", MASTER, false))
        .chain(effects)
        .chain(backgrounds)
}

fn clips_of(effect: Effect) -> Vec<&'static str> {
    let start = format!("sounds/{}_", effect.def().0);
    include_str!("../../web/assets.txt")
        .lines()
        .filter(|path| path.starts_with(&start))
        .collect()
}

fn background_path(background: Background) -> String {
    format!("sounds/{}.ogg", background.def().0)
}

fn load(mut sounds: ResMut<Sounds>, assets: Res<AssetServer>) {
    for effect in Effect::ALL {
        let variations = clips_of(effect).into_iter().map(|p| assets.load(p));
        let clips = Clips {
            variations: variations.collect(),
            next: 0,
            last: f32::MIN,
        };
        sounds.clips.insert(effect, clips);
    }
    for b in Background::ALL {
        sounds.background.insert(b, assets.load(background_path(b)));
    }
}

/// 1 around the middle of the screen, a little at its edges, 0 beyond, and less from high up.
fn loudness(focus: &CameraFocus, at: Vec2) -> f32 {
    let screens = focus.at.distance(at) / focus.height;
    let near = (1.0 - (screens - 0.4) / 1.1).clamp(0.0, 1.0);
    near * near * (15.0 / focus.height).clamp(0.5, 1.2)
}

fn ground(at: &GlobalTransform) -> Vec2 {
    at.translation().xz()
}

fn beats(
    time: Res<Time<Real>>,
    focus: Res<CameraFocus>,
    mut heard: MessageReader<Beat>,
    units: Query<(&GlobalTransform, &UnitOrder)>,
    stations: Query<&Building>,
    mut sounds: ResMut<Sounds>,
) {
    for Beat { unit, clip } in heard.read() {
        let Ok((at, order)) = units.get(*unit) else {
            continue;
        };
        let effect = match *clip {
            "Chop" => Effect::Chop,
            "Mine" => Effect::Pick,
            "Walk" => Effect::Step,
            // The furnace and the fire have a sound of their own.
            "Work" if station_of(order, &stations) == Some(BuildingKind::Anvil) => Effect::Anvil,
            _ => continue,
        };
        sounds.play(effect, time.elapsed_secs(), loudness(&focus, ground(at)));
    }
}

/// Where this unit is making something right now.
fn station_of(order: &UnitOrder, stations: &Query<&Building>) -> Option<BuildingKind> {
    match order {
        UnitOrder::Craft {
            station,
            phase: CraftPhase::Work { .. },
            ..
        } => stations.get(*station).ok().map(|b| b.kind),
        _ => None,
    }
}

fn events(
    time: Res<Time<Real>>,
    focus: Res<CameraFocus>,
    vision: Res<Vision>,
    mut feedback: MessageReader<Feedback>,
    things: Query<(&GlobalTransform, Has<Character>, Option<&Held>)>,
    nodes: Query<&ResourceNode>,
    mut sounds: ResMut<Sounds>,
    mut attacker: Local<Option<Entity>>,
) {
    let now = time.elapsed_secs();
    for message in feedback.read() {
        // The lessons use these messages too, on a stage far away from the camera.
        let near = |e: Entity| {
            things.get(e).map_or(0.0, |(at, ..)| {
                let at = ground(at);
                if vision.is_visible(world_to_cell(at)) {
                    loudness(&focus, at)
                } else {
                    0.0
                }
            })
        };
        let person = |e: Entity| things.get(e).is_ok_and(|(_, c, _)| c);
        // How long the arm takes from the start of the swing: the clips' `hit` events, less the
        // time a blade is heard before it lands.
        let (effect, delay, volume) = match *message {
            Feedback::Swing { unit } => {
                *attacker = Some(unit);
                continue;
            }
            Feedback::Hit { target, amount } => {
                let held = attacker.and_then(|e| things.get(e).ok()?.2?.0);
                let armed = held.is_some_and(|i| matches!(i.def().usage, ItemUse::Weapon { .. }));
                let (effect, delay) = match (amount, armed) {
                    (0, true) => (Effect::Miss, 0.2),
                    (0, false) => (Effect::Miss, 0.1),
                    (_, true) => (Effect::Slash, 0.22),
                    _ if attacker.is_some_and(person) => (Effect::Punch, 0.2),
                    _ => (Effect::Punch, 0.32),
                };
                (effect, delay, near(target))
            }
            Feedback::Healed { unit, .. } => (Effect::Bite, 0.2, near(unit)),
            Feedback::Got { unit, .. } | Feedback::PickedUp { unit } => {
                (Effect::Item, 0.1, near(unit))
            }
            Feedback::Banked { unit } => (Effect::Bank, 0.0, near(unit)),
            Feedback::UsedUp { node } => match nodes.get(node) {
                Ok(node_is) if node_is.kind == ResourceKind::Tree => {
                    (Effect::Timber, 0.0, near(node))
                }
                _ => continue,
            },
            // News, wherever the camera is.
            Feedback::LevelUp { .. } => (Effect::Level, 0.0, 1.0),
            Feedback::Hunted { .. } => (Effect::Growl, 0.0, 1.0),
            Feedback::Down { unit } if person(unit) => (Effect::Down, 0.3, 1.0),
            Feedback::Down { unit } => (Effect::Fall, 0.5, near(unit)),
            Feedback::Refused { .. } => continue, // see voices.rs
        };
        sounds.play(effect, now + delay, volume);
    }
}

fn cows(
    time: Res<Time<Real>>,
    focus: Res<CameraFocus>,
    vision: Res<Vision>,
    herd: Query<(&UnitKind, &Tile, &UnitOrder, &GlobalTransform)>,
    mut sounds: ResMut<Sounds>,
    mut next: Local<f32>,
) {
    let now = time.elapsed_secs();
    if now < *next {
        return;
    }
    *next = now + MOO.0 + (MOO.1 - MOO.0) * sounds.roll();
    let awake = |(kind, tile, order, _): &(&UnitKind, &Tile, &UnitOrder, &GlobalTransform)| {
        **kind == UnitKind::Cow
            && vision.is_visible(tile.0)
            && !matches!(order, UnitOrder::Downed { .. })
    };
    let count = herd.iter().filter(awake).count();
    let which = (sounds.roll() * count as f32) as usize;
    if let Some((.., at)) = herd.iter().filter(awake).nth(which) {
        let volume = loudness(&focus, ground(at)).max(FAR_COW);
        sounds.play(Effect::Moo, now, volume);
    }
}

fn clicks(
    time: Res<Time<Real>>,
    mouse: Res<ButtonInput<MouseButton>>,
    hovered: Res<Hovered>,
    mut sounds: ResMut<Sounds>,
) {
    let does_something = match hovered.button {
        None | Some(HudAction::Minimap) => false,
        Some(HudAction::Menu(_)) => mouse.just_pressed(MouseButton::Left),
        Some(_) => mouse.any_just_pressed([MouseButton::Left, MouseButton::Right]),
    };
    if does_something {
        sounds.play(Effect::Click, time.elapsed_secs(), 1.0);
    }
}

fn preview(time: Res<Time<Real>>, mut wanted: MessageReader<Preview>, mut sounds: ResMut<Sounds>) {
    for Preview(name) in wanted.read() {
        if let Some(effect) = Effect::ALL.into_iter().find(|e| e.def().0 == name) {
            if let Some(clips) = sounds.clips.get_mut(&effect) {
                clips.last = f32::MIN;
            }
            sounds.play(effect, time.elapsed_secs(), 1.0);
        }
    }
}

/// Starts what is due.
fn play(
    mut commands: Commands,
    time: Res<Time<Real>>,
    sound: Res<Sound>,
    mut mixer: ResMut<Mixer>,
    mut sounds: ResMut<Sounds>,
    playing: Query<Entity, With<Effect>>,
) {
    if !sound.0 {
        sounds.due.clear();
        for e in &playing {
            commands.entity(e).despawn();
        }
        return;
    }
    if sounds.due.is_empty() {
        return;
    }
    let now = time.elapsed_secs();
    let mut room = MOST.saturating_sub(playing.iter().count());
    let (ready, later) = std::mem::take(&mut sounds.due)
        .into_iter()
        .partition::<Vec<_>, _>(|due| due.at <= now);
    sounds.due = later;
    for Due { effect, volume, .. } in ready {
        let pitch = match effect.varies() {
            true => 1.0 + PITCH * (2.0 * sounds.roll() - 1.0),
            false => 1.0,
        };
        let (name, own, gap) = effect.def();
        let Some(clips) = sounds.clips.get_mut(&effect) else {
            continue;
        };
        if room == 0 || now - clips.last < gap {
            continue;
        }
        let Some(clip) = clips.variations.get(clips.next).cloned() else {
            continue;
        };
        clips.next = (clips.next + 1) % clips.variations.len();
        clips.last = now;
        room -= 1;
        mixer.note(name);
        let own = mixer.volume(name, own) * mixer.volume("master", MASTER);
        debug!("sound: {effect:?} at {volume:.2}");
        let settings = PlaybackSettings {
            mode: PlaybackMode::Despawn,
            volume: Volume::Linear(own * volume),
            speed: pitch,
            ..default()
        };
        commands.spawn((effect, AudioPlayer(clip), settings));
    }
}

fn background(
    mut commands: Commands,
    time: Res<Time<Real>>,
    sound: Res<Sound>,
    paused: Res<Paused>,
    session: Res<menu::Session>,
    mixer: Res<Mixer>,
    focus: Res<CameraFocus>,
    vision: Res<Vision>,
    crew: Query<(&UnitOrder, &GlobalTransform), With<Character>>,
    stations: Query<&Building>,
    fires: Query<(&Building, &GlobalTransform)>,
    mut playing: Query<(Entity, &Background, Option<&mut AudioSink>)>,
    mut sounds: ResMut<Sounds>,
    mut burning: Local<bool>,
) {
    let working = |kind| {
        crew.iter()
            .filter(|(order, _)| station_of(order, &stations) == Some(kind))
            .map(|(_, at)| loudness(&focus, ground(at)))
            .fold(0.0, f32::max)
    };
    let silent = paused.0 || !menu::started(session) || !sound.0;
    let smelting = !silent && working(BuildingKind::Furnace) > 0.0;
    if smelting && !std::mem::replace(&mut *burning, smelting) {
        let volume = working(BuildingKind::Furnace);
        sounds.play(Effect::Ignite, time.elapsed_secs(), volume);
    }
    *burning = smelting;

    let goal = |b: Background| {
        let (name, own) = b.def();
        let volume = match b {
            _ if sound.0 && mixer.holds(name) => 1.0,
            _ if silent => 0.0,
            Background::Fire => fires
                .iter()
                .filter(|(b, _)| b.kind == BuildingKind::Fire)
                .map(|(_, at)| ground(at))
                .filter(|at| vision.is_explored(world_to_cell(*at)))
                .map(|at| loudness(&focus, at))
                .fold(0.0, f32::max),
            Background::Sizzle => working(BuildingKind::Fire),
            Background::Furnace => working(BuildingKind::Furnace),
            Background::Birds | Background::Wind => 1.0,
        };
        volume * mixer.volume(name, own) * mixer.volume("master", MASTER)
    };
    let mut there = [false; Background::ALL.len()];
    for (e, b, sink) in &mut playing {
        there[*b as usize] = true;
        let Some(mut sink) = sink else {
            continue;
        };
        let (goal, now) = (goal(*b), sink.volume().to_linear());
        let step = b.def().1.max(goal) * time.delta_secs() / FADE;
        let next = now + (goal - now).clamp(-step, step);
        if goal == 0.0 && (next <= 0.0 || !sound.0) {
            commands.entity(e).despawn();
        } else if next != now {
            sink.set_volume(Volume::Linear(next));
        }
    }
    for b in Background::ALL {
        if !there[b as usize] && goal(b) > 0.0 {
            debug!("sound: {b:?} at {:.2}", goal(b));
            let settings = PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0));
            commands.spawn((b, AudioPlayer(sounds.background[&b].clone()), settings));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_has_its_files() {
        let bundle = include_str!("../../web/assets.txt");
        let mut files: Vec<String> = Background::ALL.map(background_path).into();
        for effect in Effect::ALL {
            let clips = clips_of(effect);
            assert!(!clips.is_empty(), "{effect:?}");
            files.extend(clips.into_iter().map(String::from));
        }
        for file in &files {
            assert!(bundle.lines().any(|line| line == file), "{file}");
            assert!(std::path::Path::new("assets").join(file).is_file());
        }
        // And nothing is downloaded for no use.
        let listed = bundle.lines().filter(|l| l.starts_with("sounds/")).count();
        assert_eq!(listed, files.len());
    }

    #[test]
    fn far_away_is_quiet() {
        let focus = |height| CameraFocus {
            at: Vec2::ZERO,
            height,
        };
        let at = |x| loudness(&focus(15.0), Vec2::new(x, 0.0));
        assert_eq!(at(0.0), 1.0);
        assert!(at(10.0) < at(5.0) && at(10.0) > 0.0);
        assert_eq!(at(30.0), 0.0);
        assert!(loudness(&focus(30.0), Vec2::ZERO) < at(0.0));
    }
}
