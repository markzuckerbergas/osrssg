//! The panels: bank, goals, party, the selected character, and the line of hints.

use bevy::prelude::*;

use super::{
    fog::Shade,
    menu::MenuAction,
    pointer::{shown_character, Hovered, HudAction, OpenStation, Selected},
    FrameSet,
};
use crate::sim::{
    combat::{stats, Vitals},
    defs::{ItemId, ItemUse, RecipeId, UnitKind, CHARACTER_NAMES},
    items::{sets, Bag, Bank, GroundItem, BAG_SLOTS},
    skills::{Skill, Skills},
    units::{Activity, Character},
    world::{Building, ResourceNode},
    Feedback, Milestones, Refusal,
};

pub const PANEL: Color = Color::srgba(0.10, 0.09, 0.08, 0.86);
pub const EDGE: Color = Color::srgb(0.36, 0.31, 0.24);
const SLOT: Color = Color::srgb(0.19, 0.17, 0.15);
const SLOT_HOVER: Color = Color::srgb(0.32, 0.28, 0.22);
pub const INK: Color = Color::srgb(0.93, 0.90, 0.82);
pub const FAINT: Color = Color::srgb(0.68, 0.64, 0.56);
pub const GOLD: Color = Color::srgb(1.0, 0.84, 0.36);
const GREEN: Color = Color::srgb(0.42, 0.74, 0.34);
const WARNING: Color = Color::srgb(1.0, 0.62, 0.42);
/// Seconds a refusal stays before hints return.
const NOTICE_SECONDS: f32 = 3.0;

/// Hidden while a menu is open.
#[derive(Component)]
pub struct HudRoot;
#[derive(Component)]
struct BankCount(ItemId);
#[derive(Component)]
struct BankEmpty;
#[derive(Component)]
struct GoalLine(usize);
#[derive(Component)]
struct CardText(u8);
#[derive(Component)]
struct CardHealth(u8);
#[derive(Component)]
struct CardFrame(u8);
#[derive(Component)]
struct SlotIcon(usize);
#[derive(Component)]
struct SkillText(Skill);
#[derive(Component)]
struct SkillBar(Skill);
#[derive(Component)]
struct PanelTitle;
#[derive(Component)]
struct PanelStats;
#[derive(Component)]
struct StatusLine;
#[derive(Component)]
struct CraftPanel;
#[derive(Component)]
struct CraftTitle;
/// What stands in the way of a recipe, or how many can be made.
#[derive(Component)]
struct RecipeState(RecipeId);

#[derive(Resource)]
struct Icons(Vec<Handle<Image>>);

#[derive(Resource, Default)]
struct Notice {
    text: String,
    until: f32,
}

/// Engine text defaults to a font without accents, which the names need. Built in, so that no
/// text is ever missing while files load.
const FONT: &[u8] = include_bytes!("../../assets/fonts/FiraMono-Medium.ttf");

pub fn icon_path(name: &str) -> String {
    format!("icons/{name}.png")
}

pub fn plugin(app: &mut App) {
    app.world_mut()
        .resource_mut::<Assets<Font>>()
        .insert(AssetId::default(), Font::from_bytes(FONT.to_vec()))
        .expect("the default id is always valid");
    app.init_resource::<Notice>()
        .add_systems(Startup, build)
        .add_systems(
            Update,
            (
                show_bank,
                show_goals,
                show_party,
                show_character,
                show_recipes,
                hear_refusals,
                show_status,
                highlight_buttons,
            )
                .chain()
                .in_set(FrameSet::Present),
        );
}

pub fn text(content: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(content),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
        Pickable::IGNORE,
    )
}

/// A panel fixed to the window.
fn panel(node: Node) -> impl Bundle {
    framed(Node {
        position_type: PositionType::Absolute,
        ..node
    })
}

pub fn slot_colour() -> Color {
    SLOT
}

pub fn framed(node: Node) -> impl Bundle {
    (
        Node {
            padding: if node.padding == UiRect::DEFAULT {
                UiRect::all(px(8))
            } else {
                node.padding
            },
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(6)),
            ..node
        },
        BackgroundColor(PANEL),
        BorderColor::all(EDGE),
    )
}

fn slot(size: f32, action: HudAction) -> impl Bundle {
    (
        action,
        Node {
            width: px(size),
            height: px(size),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border_radius: BorderRadius::all(px(4)),
            ..default()
        },
        BackgroundColor(SLOT),
    )
}

fn icon(image: Handle<Image>, size: f32) -> impl Bundle {
    (
        ImageNode::new(image),
        Node {
            width: px(size),
            height: px(size),
            ..default()
        },
        Pickable::IGNORE,
    )
}

fn bar(width: Val, height: f32) -> impl Bundle {
    (
        Node {
            width,
            height: px(height),
            border_radius: BorderRadius::all(px(2)),
            ..default()
        },
        BackgroundColor(Color::srgb(0.27, 0.10, 0.08)),
        Pickable::IGNORE,
    )
}

fn fill(color: Color) -> impl Bundle {
    (
        Node {
            width: percent(100),
            height: percent(100),
            border_radius: BorderRadius::all(px(2)),
            ..default()
        },
        BackgroundColor(color),
        Pickable::IGNORE,
    )
}

fn build(mut commands: Commands, assets: Res<AssetServer>) {
    let load = |name: &str| assets.load(icon_path(name));
    let icons: Vec<Handle<Image>> = ItemId::ALL.iter().map(|i| load(i.def().file)).collect();

    commands
        .spawn((
            HudRoot,
            panel(Node {
                right: px(10),
                top: px(10),
                flex_direction: FlexDirection::Column,
                row_gap: px(3),
                ..default()
            }),
        ))
        .with_children(|p| {
            p.spawn(text("Goals", 15.0, GOLD));
            p.spawn((GoalLine(0), text("", 13.0, INK)));
            p.spawn((GoalLine(1), text("", 13.0, INK)));
            p.spawn((
                HudAction::Menu(MenuAction::Menu),
                Node {
                    align_self: AlignSelf::FlexEnd,
                    margin: UiRect::top(px(4)),
                    padding: UiRect::axes(px(10), px(3)),
                    border_radius: BorderRadius::all(px(4)),
                    ..default()
                },
                BackgroundColor(SLOT),
            ))
            .with_child(text("Menu (Esc)", 13.0, INK));
        });

    commands
        .spawn((
            HudRoot,
            Node {
                position_type: PositionType::Absolute,
                left: px(10),
                top: px(10),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: px(6),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            p.spawn(framed(Node {
                max_width: px(560),
                flex_wrap: FlexWrap::Wrap,
                row_gap: px(4),
                column_gap: px(4),
                align_items: AlignItems::Center,
                ..default()
            }))
            .with_children(|p| {
                p.spawn(text("Bank", 15.0, GOLD));
                p.spawn((BankEmpty, text("empty", 13.0, FAINT)));
                for item in ItemId::ALL {
                    p.spawn(slot(40.0, HudAction::BankItem(item)))
                        .with_children(|p| {
                            p.spawn(icon(icons[item as usize].clone(), 32.0));
                            p.spawn((
                                BankCount(item),
                                text("", 12.0, INK),
                                Node {
                                    position_type: PositionType::Absolute,
                                    right: px(3),
                                    bottom: px(1),
                                    ..default()
                                },
                            ));
                        });
                }
            });
            for index in 0..CHARACTER_NAMES.len() as u8 {
                p.spawn((
                    HudAction::PartyCard(index),
                    CardFrame(index),
                    Node {
                        width: px(204),
                        padding: UiRect::all(px(6)),
                        column_gap: px(8),
                        align_items: AlignItems::Center,
                        border: UiRect::all(px(2)),
                        border_radius: BorderRadius::all(px(6)),
                        ..default()
                    },
                    BackgroundColor(PANEL),
                    BorderColor::all(EDGE),
                ))
                .with_children(|p| {
                    let portrait = ["character_a", "character_b"][index as usize];
                    p.spawn(icon(load(portrait), 44.0));
                    p.spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            flex_grow: 1.0,
                            row_gap: px(4),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|p| {
                        p.spawn(text(CHARACTER_NAMES[index as usize], 14.0, INK));
                        p.spawn((CardText(index), text("", 12.0, FAINT)));
                        p.spawn(bar(percent(100), 6.0))
                            .with_child((CardHealth(index), fill(GREEN)));
                    });
                });
            }
        });

    commands
        .spawn((
            HudRoot,
            panel(Node {
                right: px(10),
                bottom: px(10),
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
                ..default()
            }),
        ))
        .with_children(|p| {
            p.spawn((PanelTitle, text("", 15.0, GOLD)));
            p.spawn((PanelStats, text("", 12.0, FAINT)));
            p.spawn((
                Node {
                    column_gap: px(12),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|p| {
                p.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        width: px(140),
                        justify_content: JustifyContent::SpaceBetween,
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|p| {
                    for skill in Skill::ALL {
                        p.spawn((
                            Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: px(2),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_children(|p| {
                            p.spawn((SkillText(skill), text("", 12.0, INK)));
                            p.spawn(bar(percent(100), 3.0))
                                .with_child((SkillBar(skill), fill(GOLD)));
                        });
                    }
                });
                p.spawn((
                    Node {
                        display: Display::Grid,
                        grid_template_columns: RepeatedGridTrack::auto(5),
                        row_gap: px(3),
                        column_gap: px(3),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|p| {
                    for i in 0..BAG_SLOTS {
                        p.spawn(slot(42.0, HudAction::BagSlot(i))).with_child((
                            SlotIcon(i),
                            icon(default(), 34.0),
                            Visibility::Hidden,
                        ));
                    }
                });
            });
        });

    commands
        .spawn((
            HudRoot,
            Node {
                position_type: PositionType::Absolute,
                // Between the minimap and the character panel.
                left: px(196),
                right: px(412),
                bottom: px(12),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            p.spawn((
                Node {
                    padding: UiRect::axes(px(10), px(5)),
                    border_radius: BorderRadius::all(px(5)),
                    ..default()
                },
                BackgroundColor(PANEL),
                Pickable::IGNORE,
            ))
            .with_child((StatusLine, text("", 14.0, INK)));
        });

    commands
        .spawn((
            HudRoot,
            CraftPanel,
            // Above the numbers that float over the units.
            GlobalZIndex(1),
            Node {
                position_type: PositionType::Absolute,
                left: px(196),
                right: px(412),
                bottom: px(52),
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            p.spawn(framed(Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
                ..default()
            }))
            .with_children(|p| {
                p.spawn((CraftTitle, text("", 15.0, GOLD)));
                for recipe in RecipeId::ALL {
                    let def = recipe.def();
                    p.spawn((
                        HudAction::Recipe(recipe),
                        Node {
                            width: px(370),
                            padding: UiRect::axes(px(6), px(4)),
                            column_gap: px(8),
                            align_items: AlignItems::Center,
                            border_radius: BorderRadius::all(px(4)),
                            ..default()
                        },
                        BackgroundColor(SLOT),
                    ))
                    .with_children(|p| {
                        p.spawn(icon(icons[def.output as usize].clone(), 36.0));
                        p.spawn((
                            Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: px(2),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_children(|p| {
                            let name = def.output.def().name;
                            p.spawn(text(format!("{name}: {}", def.needs), 13.0, INK));
                            p.spawn((RecipeState(recipe), text("", 12.0, FAINT)));
                        });
                    });
                }
            });
        });

    commands.insert_resource(Icons(icons));
}

/// Writes only when the text differs, because a write lays the text out again.
fn set(text: &mut Mut<Text>, content: String) {
    if text.0 != content {
        text.0 = content;
    }
}

fn set_width(node: &mut Mut<Node>, share: f32) {
    let width = percent(100.0 * share.clamp(0.0, 1.0));
    if node.width != width {
        node.width = width;
    }
}

fn show_bank(
    bank: Res<Bank>,
    mut counts: Query<(&BankCount, &mut Text)>,
    mut chips: Query<(&HudAction, &mut Node), Without<BankEmpty>>,
    mut empty: Single<&mut Node, With<BankEmpty>>,
) {
    if !bank.is_changed() {
        return;
    }
    let shown = |yes| if yes { Display::Flex } else { Display::None };
    for (count, mut text) in &mut counts {
        set(&mut text, bank.count(count.0).to_string());
    }
    for (action, mut node) in &mut chips {
        if let HudAction::BankItem(item) = action {
            node.display = shown(bank.count(*item) > 0);
        }
    }
    empty.display = shown(ItemId::ALL.iter().all(|i| bank.count(*i) == 0));
}

fn show_recipes(
    open: Res<OpenStation>,
    bank: Res<Bank>,
    buildings: Query<&Building>,
    crew: Query<(Entity, &Character, Has<Selected>)>,
    characters: Query<(&Bag, &Skills)>,
    panel: Single<&mut Node, With<CraftPanel>>,
    mut title: Single<&mut Text, (With<CraftTitle>, Without<RecipeState>)>,
    mut rows: Query<(&HudAction, &mut Node), Without<CraftPanel>>,
    mut states: Query<(&RecipeState, &mut Text, &mut TextColor)>,
) {
    let station = open.0.and_then(|e| buildings.get(e).ok());
    if let (None, Display::None) = (station, panel.display) {
        return;
    }
    let mut panel = panel.into_inner();
    let Some(def) = station.map(|b| b.kind.def()) else {
        panel.display = Display::None;
        return;
    };
    if panel.display != Display::Flex {
        panel.display = Display::Flex;
    }
    let shown = shown_character(crew.iter().map(|(e, c, s)| (e, *c, s)));
    let Some((bag, skills)) = shown.and_then(|e| characters.get(e).ok()) else {
        return;
    };
    set(&mut title, format!("{}: what to make?", def.name));
    for (action, mut node) in &mut rows {
        if let HudAction::Recipe(recipe) = action {
            let display = if def.recipes.contains(recipe) {
                Display::Flex
            } else {
                Display::None
            };
            if node.display != display {
                node.display = display;
            }
        }
    }
    for (state, mut text, mut color) in &mut states {
        let recipe = state.0.def();
        let possible = sets(recipe.inputs, |i| bag.count(i) + bank.count(i));
        let level = skills.level(recipe.skill);
        let (line, tint) = if level < recipe.min_level {
            let skill = recipe.skill.name();
            let wanted = recipe.min_level;
            (format!("needs {skill} {wanted}, now {level}"), WARNING)
        } else if possible == 0 {
            ("not enough material".into(), FAINT)
        } else {
            (format!("enough for {possible}"), GREEN)
        };
        set(&mut text, line);
        color.set_if_neq(TextColor(tint));
    }
}

/// The next step of each of the two ways through the game.
pub fn goals(m: &Milestones) -> [&'static str; 2] {
    let smith = if !m.had(ItemId::Pickaxe) {
        "Smith: pick up the pickaxe near the house"
    } else if !m.had(ItemId::CopperOre) {
        "Smith: mine copper ore from an orange rock"
    } else if !m.had(ItemId::TinOre) {
        "Smith: mine tin ore from a pale rock"
    } else if !m.had(ItemId::BronzeBar) {
        "Smith: smelt copper and tin in the furnace"
    } else if !m.had(ItemId::BronzeSword) {
        "Smith: make a sword from 2 bars at the anvil"
    } else if !m.had(ItemId::Coal) {
        "Smith: find coal far from home (Mining 5)"
    } else if !m.had(ItemId::IronOre) {
        "Smith: mine iron from a red rock (Mining 7)"
    } else if !m.had(ItemId::IronBar) {
        "Smith: smelt iron and coal (Smithing 5)"
    } else if !m.had(ItemId::IronSword) {
        "Smith: sword from 3 iron bars (Smithing 7)"
    } else {
        "Smith: done, you have an iron sword!"
    };
    let cook = if !m.had(ItemId::Hatchet) {
        "Cook: pick up the hatchet near the house"
    } else if !m.had(ItemId::Logs) {
        "Cook: chop a tree for logs"
    } else if !m.had(ItemId::RawMeat) {
        "Cook: beat a cow, right behind the house"
    } else if !m.had(ItemId::CookedMeat) {
        "Cook: cook the meat over logs at the fire"
    } else if !m.eaten {
        "Cook: click cooked meat in the bag to eat it"
    } else {
        "Cook: done, a meal well earned!"
    };
    [smith, cook]
}

fn show_goals(milestones: Res<Milestones>, mut lines: Query<(&GoalLine, &mut Text)>) {
    if milestones.is_changed() {
        let goals = goals(&milestones);
        for (line, mut text) in &mut lines {
            set(&mut text, goals[line.0].into());
        }
    }
}

fn show_party(
    crew: Query<(&Character, &Activity, &Vitals, Has<Selected>)>,
    mut texts: Query<(&CardText, &mut Text)>,
    mut bars: Query<(&CardHealth, &mut Node)>,
    mut frames: Query<(&CardFrame, &mut BorderColor)>,
) {
    for (character, activity, vitals, selected) in &crew {
        for (_, mut text) in texts.iter_mut().filter(|(c, _)| c.0 == character.index) {
            let line = format!("{}  {}/{}", activity.text(), vitals.hp, vitals.max_hp);
            set(&mut text, line);
        }
        for (_, mut node) in bars.iter_mut().filter(|(c, _)| c.0 == character.index) {
            set_width(&mut node, vitals.hp as f32 / vitals.max_hp as f32);
        }
        for (_, mut border) in frames.iter_mut().filter(|(c, _)| c.0 == character.index) {
            border.set_if_neq(BorderColor::all(if selected { GOLD } else { EDGE }));
        }
    }
}

fn show_character(
    crew: Query<(Entity, &Character, Has<Selected>)>,
    characters: Query<(&Character, &Bag, &Skills, &Vitals)>,
    icons: Res<Icons>,
    mut slots: Query<(&SlotIcon, &mut ImageNode, &mut Visibility)>,
    mut texts: ParamSet<(
        Query<(&SkillText, &mut Text)>,
        Single<&mut Text, With<PanelTitle>>,
        Single<&mut Text, With<PanelStats>>,
    )>,
    mut bars: Query<(&SkillBar, &mut Node)>,
) {
    let shown = shown_character(crew.iter().map(|(e, c, s)| (e, *c, s)));
    let Some((character, bag, skills, vitals)) = shown.and_then(|e| characters.get(e).ok()) else {
        return;
    };
    let name = CHARACTER_NAMES[character.index as usize];
    let title = format!("{name}   health {}/{}", vitals.hp, vitals.max_hp);
    set(&mut texts.p1(), title);
    let (_, _, hardest) = stats(UnitKind::Character, Some(skills), bag);
    let weapon = bag.weapon().map_or("Bare hands", |w| w.def().name);
    let line = format!(
        "{weapon}, hits up to {hardest}   bag {}/{BAG_SLOTS}",
        bag.used()
    );
    set(&mut texts.p2(), line);
    for (skill, mut text) in &mut texts.p0() {
        let level = skills.level(skill.0);
        set(&mut text, format!("{:<12}{level:>3}", skill.0.name()));
    }
    for (skill, mut node) in &mut bars {
        set_width(&mut node, skills.progress(skill.0));
    }
    for (slot, mut image, mut visibility) in &mut slots {
        let item = bag.slot(slot.0);
        visibility.set_if_neq(if item.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if let Some(wanted) = item.map(|i| &icons.0[i as usize]) {
            if image.image != *wanted {
                image.image = wanted.clone();
            }
        }
    }
}

fn hear_refusals(
    time: Res<Time>,
    mut heard: MessageReader<Feedback>,
    crew: Query<&Character>,
    mut notice: ResMut<Notice>,
) {
    for feedback in heard.read() {
        let (unit, why) = match *feedback {
            Feedback::Refused { unit, why } => (unit, Some(why)),
            Feedback::Hunted { unit } => (unit, None),
            _ => continue,
        };
        let Ok(character) = crew.get(unit) else {
            continue;
        };
        let name = CHARACTER_NAMES[character.index as usize];
        let Some(why) = why else {
            notice.text = format!("A wolf is after {name}!");
            notice.until = time.elapsed_secs() + NOTICE_SECONDS;
            continue;
        };
        notice.text = match why {
            Refusal::NeedsTool(tool) => format!("{name} needs a {} for that", tool.name()),
            Refusal::NeedsLevel(skill, level) => {
                format!("{name} needs {} level {level} for that", skill.name())
            }
            Refusal::NeedsInputs(recipe) => format!(
                "{name} needs {}, in the bag or the bank",
                recipe.def().needs
            ),
            Refusal::BagFull => format!("{name}'s bag is full"),
            Refusal::NotInBank => "There is none left in the bank".into(),
            Refusal::NotFood => format!("{name} cannot eat that"),
            Refusal::StillChewing => format!("{name} is still chewing"),
            Refusal::NoWay => format!("{name} cannot get there"),
            Refusal::NothingLeft(kind) => {
                format!(
                    "{name} knows of no other {} nearby",
                    kind.def().name.to_lowercase()
                )
            }
        };
        notice.until = time.elapsed_secs() + NOTICE_SECONDS;
    }
}

fn hint(
    hovered: &Hovered,
    nodes: &Query<&ResourceNode>,
    buildings: &Query<&Building>,
    items: &Query<&GroundItem>,
    units: &Query<(&UnitKind, Option<&Character>, &Vitals)>,
    shades: &Query<&Shade>,
    bag: Option<&Bag>,
) -> Option<String> {
    if let Some(action) = hovered.button {
        return match action {
            HudAction::BankItem(item) => Some(format!(
                "{}: click to fetch one, right-click to fetch all that fit",
                item.def().name
            )),
            HudAction::BagSlot(slot) => {
                let def = bag?.slot(slot)?.def();
                let eat = match def.usage {
                    ItemUse::Food { heal } => format!("click to eat (+{heal} health), "),
                    _ => String::new(),
                };
                Some(format!("{}: {eat}right-click to bank", def.name))
            }
            HudAction::Recipe(recipe) => Some(format!(
                "Click to {}, right-click to make all you can",
                recipe.def().verb
            )),
            HudAction::PartyCard(_) => Some("Click to select, again to look there".into()),
            HudAction::Minimap => Some("Click to look there".into()),
            HudAction::Menu(_) => Some("Pause, how to play, new game".into()),
        };
    }
    let thing = hovered.thing?;
    if let Ok(node) = nodes.get(thing) {
        let def = node.kind.def();
        if shades.get(thing) == Ok(&Shade::Grey) {
            return Some(format!("{}: out of sight, shown as last seen", def.name));
        }
        return Some(if node.remaining == 0 {
            format!("{}: used up", def.name)
        } else {
            let level = match def.min_level {
                1 => String::new(),
                level => format!(" and {} {level}", def.skill.name()),
            };
            let tool = def.tool.name();
            format!(
                "{}: right-click to gather (needs a {tool}{level})",
                def.name
            )
        });
    }
    if let Ok(building) = buildings.get(thing) {
        let def = building.kind.def();
        return Some(match def.recipes {
            [only] => {
                let r = only.def();
                format!("{}: right-click to {} ({})", def.name, r.verb, r.needs)
            }
            [_, ..] => format!("{}: right-click to choose what to make", def.name),
            [] => format!("{}: right-click to store materials", def.name),
        });
    }
    if let Ok(item) = items.get(thing) {
        return Some(format!("{}: right-click to pick up", item.item.def().name));
    }
    let (kind, character, vitals) = units.get(thing).ok()?;
    Some(match character {
        Some(c) => format!("{}: click to select", CHARACTER_NAMES[c.index as usize]),
        None => format!(
            "{}, {}/{} health: right-click to attack",
            kind.def().name,
            vitals.hp,
            vitals.max_hp
        ),
    })
}

fn show_status(
    time: Res<Time>,
    notice: Res<Notice>,
    hovered: Res<Hovered>,
    nodes: Query<&ResourceNode>,
    buildings: Query<&Building>,
    items: Query<&GroundItem>,
    units: Query<(&UnitKind, Option<&Character>, &Vitals)>,
    crew: Query<(Entity, &Character, Has<Selected>)>,
    bags: Query<&Bag>,
    shades: Query<&Shade>,
    line: Single<(&mut Text, &mut TextColor), With<StatusLine>>,
) {
    let shown = shown_character(crew.iter().map(|(e, c, s)| (e, *c, s)));
    let bag = shown.and_then(|e| bags.get(e).ok());
    let warns = time.elapsed_secs() < notice.until;
    let content = if warns {
        notice.text.clone()
    } else {
        hint(&hovered, &nodes, &buildings, &items, &units, &shades, bag).unwrap_or_else(|| {
            "Right-click: order   1/2/A: select   S: stop   arrows, wheel: camera".into()
        })
    };
    let (mut text, mut color) = line.into_inner();
    set(&mut text, content);
    color.set_if_neq(TextColor(if warns { WARNING } else { INK }));
}

fn highlight_buttons(
    hovered: Res<Hovered>,
    mut buttons: Query<(&HudAction, &mut BackgroundColor)>,
) {
    if !hovered.is_changed() {
        return;
    }
    for (action, mut color) in &mut buttons {
        let (rest, over) = match action {
            HudAction::PartyCard(_) => (PANEL, SLOT_HOVER),
            HudAction::Minimap => continue,
            _ => (SLOT, SLOT_HOVER),
        };
        color.set_if_neq(BackgroundColor(if hovered.button == Some(*action) {
            over
        } else {
            rest
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_in_the_repository_and_in_the_web_bundle() {
        let bundle = include_str!("../../web/assets.txt");
        let names = ItemId::ALL.map(|i| i.def().file);
        for name in names.into_iter().chain(["character_a", "character_b"]) {
            let path = icon_path(name);
            assert!(
                std::path::Path::new("assets").join(&path).is_file(),
                "{path}"
            );
            assert!(bundle.lines().any(|line| line == path), "{path}");
        }
    }

    #[test]
    fn goals_move_on_with_what_was_achieved() {
        let mut m = Milestones::default();
        let mut seen = vec![goals(&m)];
        for item in [
            ItemId::Pickaxe,
            ItemId::Hatchet,
            ItemId::CopperOre,
            ItemId::Logs,
            ItemId::TinOre,
            ItemId::RawMeat,
            ItemId::BronzeBar,
            ItemId::CookedMeat,
            ItemId::BronzeSword,
            ItemId::Coal,
            ItemId::IronOre,
            ItemId::IronBar,
            ItemId::IronSword,
        ] {
            m.note(item);
            let now = goals(&m);
            assert!(!seen.contains(&now), "{item:?} changed nothing");
            seen.push(now);
        }
    }
}
