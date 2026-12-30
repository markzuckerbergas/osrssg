//! Mouse and keyboard: selecting, ordering, and which button of the HUD is under the pointer.

use bevy::{picking::hover::HoverMap, prelude::*, window::PrimaryWindow};

use super::{
    camera::{CameraFocus, MainCamera, FORESHORTENING, SCREEN_DOWN, SCREEN_RIGHT},
    fog::Shade,
    menu::{in_game, MenuAction, Session},
    voices::Chosen,
    FrameSet,
};
use crate::sim::{
    defs::{ItemId, RecipeId},
    grid::world_to_cell,
    items::Bag,
    orders::{IssueOrder, Order},
    units::{Activity, Character, PickBox},
    world::Building,
};

/// Pixels the mouse may move between press and release and still count as a click.
const CLICK_SLACK: f32 = 6.0;

#[derive(Component)]
pub struct Selected;

/// What a click on a part of the HUD does.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum HudAction {
    /// Left: eat it, if it is food. Right: put all of that kind into the bank.
    BagSlot(usize),
    /// Left: take one. Right: take as many as fit.
    BankItem(ItemId),
    /// Left: make one. Right: make as many as there is material for.
    Recipe(RecipeId),
    /// Select, or look at the character if it is already the selected one.
    PartyCard(u8),
    Minimap,
    Menu(MenuAction),
}

/// The systems that read the mouse and the keys for the game.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Clicks;

/// What the pointer is over, for hints and highlights.
#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
pub struct Hovered {
    pub thing: Option<Entity>,
    pub button: Option<HudAction>,
    pub ground: Option<Vec2>,
}

/// The station whose list of things to make is on the screen.
#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
pub struct OpenStation(pub Option<Entity>);

/// The rectangle being dragged, in window pixels.
#[derive(Resource, Default)]
pub struct Drag(pub Option<Rect>);

/// Where the last order went, for the marker on the ground.
#[derive(Message)]
pub struct OrderGiven {
    pub at: Vec2,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Hovered>()
        .init_resource::<Drag>()
        .init_resource::<OpenStation>()
        .add_message::<OrderGiven>()
        .add_systems(PostStartup, select_first)
        .add_systems(
            Update,
            (
                look,
                (press_keys, click_world).chain().run_if(in_game),
                click_hud,
                drag_camera.run_if(in_game),
            )
                .chain()
                .in_set(Clicks)
                .in_set(FrameSet::Input),
        );
}

fn select_first(mut commands: Commands, crew: Query<(Entity, &Character)>) {
    for (e, character) in &crew {
        if character.index == 0 {
            commands.entity(e).insert(Selected);
        }
    }
}

/// Distance along the ray to an upright box on the ground, if the ray hits it.
fn hit_distance(ray: Ray3d, at: Vec3, half: Vec3) -> Option<f32> {
    let middle = at + Vec3::Y * half.y;
    let (min, max) = (middle - half, middle + half);
    let inverse = ray.direction.as_vec3().recip();
    let (a, b) = ((min - ray.origin) * inverse, (max - ray.origin) * inverse);
    let (enter, leave) = (a.min(b).max_element(), a.max(b).min_element());
    (enter <= leave && leave >= 0.0).then_some(enter)
}

fn look(
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<MainCamera>>,
    hover: Res<HoverMap>,
    nodes: Query<Option<&HudAction>, With<Node>>,
    things: Query<(
        Entity,
        &GlobalTransform,
        &PickBox,
        &Shade,
        Option<&Activity>,
    )>,
    mut hovered: ResMut<Hovered>,
) {
    let mut next = Hovered::default();
    let mut over_hud = false;
    for e in hover.0.values().flat_map(|hits| hits.keys()) {
        if let Ok(action) = nodes.get(*e) {
            over_hud = true;
            next.button = next.button.or(action.copied());
        }
    }
    let ray = window
        .cursor_position()
        .filter(|_| !over_hud)
        .and_then(|p| camera.0.viewport_to_world(camera.1, p).ok());
    if let Some(ray) = ray {
        next.thing = things
            .iter()
            .filter(|(.., shade, activity)| {
                *shade != &Shade::Hidden && *activity != Some(&Activity::Down)
            })
            .filter_map(|(e, at, volume, ..)| {
                Some((hit_distance(ray, at.translation(), volume.0)?, e))
            })
            .min_by(|(a, _), (b, _)| a.total_cmp(b))
            .map(|(_, e)| e);
        let t = -ray.origin.y / ray.direction.y;
        let ground = ray.origin + ray.direction * t;
        next.ground = Some(ground.xz());
    }
    hovered.set_if_neq(next);
}

fn press_keys(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    crew: Crew,
    mut focus: ResMut<CameraFocus>,
    mut orders: MessageWriter<IssueOrder>,
    mut chosen: MessageWriter<Chosen>,
) {
    for (key, index) in [(KeyCode::Digit1, 0), (KeyCode::Digit2, 1)] {
        if keys.just_pressed(key) {
            select_or_centre(&mut commands, &crew, &mut focus, &mut chosen, index);
        }
    }
    if keys.just_pressed(KeyCode::KeyA) {
        for (e, ..) in &crew {
            commands.entity(e).insert(Selected);
        }
        chosen.write_batch(first(&crew, |_| true).map(Chosen));
    }
    if keys.just_pressed(KeyCode::Space) {
        if let Some((_, _, at, _)) = crew.iter().find(|(.., selected)| *selected) {
            focus.at = at.translation.xz();
        }
    }
    if keys.just_pressed(KeyCode::KeyS) {
        orders.write(IssueOrder {
            units: selection(&crew),
            order: Order::Stop,
        });
    }
}

type Crew<'w, 's, 'a> = Query<'w, 's, (Entity, &'a Character, &'a Transform, Has<Selected>)>;

fn selection(crew: &Crew) -> Vec<Entity> {
    crew.iter()
        .filter(|(.., selected)| *selected)
        .map(|(e, ..)| e)
        .collect()
}

/// The one with the lowest number.
fn first(crew: &Crew, among: impl Fn(Entity) -> bool) -> Option<Entity> {
    crew.iter()
        .filter(|(e, ..)| among(*e))
        .min_by_key(|(_, c, ..)| c.index)
        .map(|(e, ..)| e)
}

fn select_or_centre(
    commands: &mut Commands,
    crew: &Crew,
    focus: &mut CameraFocus,
    chosen: &mut MessageWriter<Chosen>,
    index: u8,
) {
    let only = selection(crew).len() == 1;
    for (e, character, at, selected) in crew {
        if character.index == index {
            chosen.write(Chosen(e));
        }
        if character.index != index {
            commands.entity(e).remove::<Selected>();
        } else if selected && only {
            focus.at = at.translation.xz();
        } else {
            commands.entity(e).insert(Selected);
        }
    }
}

fn click_world(
    mut commands: Commands,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<MainCamera>>,
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    hovered: Res<Hovered>,
    crew: Crew,
    buildings: Query<&Building>,
    mut open: ResMut<OpenStation>,
    mut start: Local<Option<Vec2>>,
    mut drag: ResMut<Drag>,
    mut orders: MessageWriter<IssueOrder>,
    mut given: MessageWriter<OrderGiven>,
    mut chosen: MessageWriter<Chosen>,
) {
    let cursor = window.cursor_position();
    if hovered.ground.is_some() && buttons.any_just_pressed([MouseButton::Left, MouseButton::Right])
    {
        open.set_if_neq(OpenStation(None));
    }
    if buttons.just_pressed(MouseButton::Left) {
        *start = cursor.filter(|_| hovered.ground.is_some());
    }
    let rect = start
        .zip(cursor)
        .map(|(a, b)| Rect::from_corners(a, b))
        .filter(|r| r.size().max_element() > CLICK_SLACK);
    // Asking for "not pressed" and not for "just released" also ends a drag whose release
    // happened outside the window.
    if start.is_some() && !buttons.pressed(MouseButton::Left) {
        *start = None;
        let add = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        let hit: Vec<Entity> = match drag.0.take() {
            Some(rect) => crew
                .iter()
                .filter(|(_, _, at, _)| {
                    let middle = at.translation + Vec3::Y * 0.8;
                    let on_screen = camera.0.world_to_viewport(camera.1, middle);
                    on_screen.is_ok_and(|p| rect.contains(p))
                })
                .map(|(e, ..)| e)
                .collect(),
            None => hovered
                .thing
                .into_iter()
                .filter(|e| crew.contains(*e))
                .collect(),
        };
        // A click on nothing keeps the selection: losing it by accident is worse.
        if !hit.is_empty() {
            chosen.write_batch(first(&crew, |e| hit.contains(&e)).map(Chosen));
            for (e, _, _, selected) in &crew {
                if hit.contains(&e) {
                    commands.entity(e).insert(Selected);
                } else if selected && !add {
                    commands.entity(e).remove::<Selected>();
                }
            }
        }
    } else if start.is_some() || drag.0.is_some() {
        drag.0 = rect;
    }

    if let (true, Some(ground)) = (buttons.just_pressed(MouseButton::Right), hovered.ground) {
        let units = selection(&crew);
        if units.is_empty() {
            return;
        }
        let choice = |e: &Entity| {
            let station = buildings.get(*e);
            station.is_ok_and(|b| b.kind.def().recipes.len() > 1)
        };
        if let Some(station) = hovered.thing.filter(choice) {
            open.0 = Some(station);
            return;
        }
        let order = match hovered.thing {
            Some(target) => Order::Interact { target },
            None => Order::Move {
                to: world_to_cell(ground),
            },
        };
        orders.write(IssueOrder { units, order });
        given.write(OrderGiven { at: ground });
    }
}

fn click_hud(
    mut commands: Commands,
    buttons: Res<ButtonInput<MouseButton>>,
    hovered: Res<Hovered>,
    crew: Crew,
    bags: Query<&Bag>,
    mut session: ResMut<Session>,
    open: Res<OpenStation>,
    mut focus: ResMut<CameraFocus>,
    mut orders: MessageWriter<IssueOrder>,
    mut chosen: MessageWriter<Chosen>,
) {
    let left = buttons.just_pressed(MouseButton::Left);
    let right = buttons.just_pressed(MouseButton::Right);
    let Some(action) = hovered.button.filter(|_| left || right) else {
        return;
    };
    // The panel shows the first of the selected, so that is the one it acts for.
    let shown = shown_character(crew.iter().map(|(e, c, _, s)| (e, *c, s)));
    let order = match action {
        HudAction::PartyCard(index) => {
            select_or_centre(&mut commands, &crew, &mut focus, &mut chosen, index);
            None
        }
        HudAction::Menu(action) => {
            if left {
                session.wanted = Some(action);
            }
            None
        }
        HudAction::Minimap => None, // handled where the map is drawn
        HudAction::Recipe(recipe) => {
            // Work at a station is for everybody selected, like a click on the station itself.
            if let Some(station) = open.0 {
                orders.write(IssueOrder {
                    units: selection(&crew),
                    order: Order::Craft {
                        station,
                        recipe,
                        count: if left { 1 } else { u32::MAX },
                    },
                });
            }
            None
        }
        HudAction::BankItem(item) => Some(Order::Take {
            item,
            count: if left { 1 } else { u32::MAX },
        }),
        HudAction::BagSlot(slot) => shown
            .and_then(|e| bags.get(e).ok())
            .and_then(|bag| bag.slot(slot))
            .map(|item| {
                if left {
                    Order::Eat { item }
                } else {
                    Order::Store { item }
                }
            }),
    };
    if let (Some(unit), Some(order)) = (shown, order) {
        orders.write(IssueOrder {
            units: vec![unit],
            order,
        });
    }
}

/// The selected character with the lowest number.
pub fn shown_character(crew: impl Iterator<Item = (Entity, Character, bool)>) -> Option<Entity> {
    crew.filter(|(_, _, selected)| *selected)
        .min_by_key(|(_, c, _)| c.index)
        .map(|(e, ..)| e)
}

/// The middle button drags the ground along.
fn drag_camera(
    window: Single<&Window, With<PrimaryWindow>>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut last: Local<Option<Vec2>>,
    mut focus: ResMut<CameraFocus>,
) {
    let cursor = window
        .cursor_position()
        .filter(|_| buttons.pressed(MouseButton::Middle));
    if let (Some(from), Some(to)) = (*last, cursor) {
        let moved = (to - from) * focus.height / window.height();
        if moved != Vec2::ZERO {
            focus.at -= SCREEN_RIGHT * moved.x + SCREEN_DOWN * moved.y / FORESHORTENING;
        }
    }
    *last = cursor;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ray_hits_the_box_it_points_at() {
        let ray = Ray3d::new(Vec3::splat(10.0), Dir3::new(Vec3::NEG_ONE).unwrap());
        let half = Vec3::new(0.5, 1.0, 0.5);
        assert!(hit_distance(ray, Vec3::ZERO, half).is_some());
        assert!(hit_distance(ray, Vec3::new(3.0, 0.0, 0.0), half).is_none());
        let near = hit_distance(ray, Vec3::new(4.0, 3.5, 4.0), half).unwrap();
        assert!(near < hit_distance(ray, Vec3::ZERO, half).unwrap());
    }
}
