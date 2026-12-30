//! Everything that is a number or a name per kind of thing. Balance lives here and nowhere else.
//! Durations are in ticks (20 per second), chances in thousandths.

use bevy::prelude::*;

use super::skills::Skill;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ItemId {
    Hatchet,
    Pickaxe,
    BronzeSword,
    Logs,
    CopperOre,
    TinOre,
    BronzeBar,
    RawMeat,
    CookedMeat,
    BurntMeat,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ItemUse {
    Material,
    Tool,
    Weapon { accuracy: i32, power: u32 },
    Food { heal: u32 },
}

pub struct ItemDef {
    pub name: &'static str,
    /// File name of the icon and the model, without the ending.
    pub file: &'static str,
    pub usage: ItemUse,
    /// An automatic visit to the bank leaves this in the bag.
    pub keep: bool,
}

impl ItemId {
    pub const ALL: [Self; 10] = [
        Self::Hatchet,
        Self::Pickaxe,
        Self::BronzeSword,
        Self::Logs,
        Self::CopperOre,
        Self::TinOre,
        Self::BronzeBar,
        Self::RawMeat,
        Self::CookedMeat,
        Self::BurntMeat,
    ];

    pub fn def(self) -> &'static ItemDef {
        const fn item(
            name: &'static str,
            file: &'static str,
            usage: ItemUse,
            keep: bool,
        ) -> ItemDef {
            ItemDef {
                name,
                file,
                usage,
                keep,
            }
        }
        const SWORD: ItemUse = ItemUse::Weapon {
            accuracy: 3,
            power: 9,
        };
        match self {
            Self::Hatchet => &const { item("Hatchet", "hatchet", ItemUse::Tool, true) },
            Self::Pickaxe => &const { item("Pickaxe", "pickaxe", ItemUse::Tool, true) },
            Self::BronzeSword => &const { item("Bronze sword", "bronze_sword", SWORD, true) },
            Self::Logs => &const { item("Logs", "logs", ItemUse::Material, false) },
            Self::CopperOre => {
                &const { item("Copper ore", "copper_ore", ItemUse::Material, false) }
            }
            Self::TinOre => &const { item("Tin ore", "tin_ore", ItemUse::Material, false) },
            Self::BronzeBar => {
                &const { item("Bronze bar", "bronze_bar", ItemUse::Material, false) }
            }
            Self::RawMeat => &const { item("Raw meat", "raw_meat", ItemUse::Material, false) },
            Self::CookedMeat => {
                &const {
                    item(
                        "Cooked meat",
                        "cooked_meat",
                        ItemUse::Food { heal: 6 },
                        true,
                    )
                }
            }
            Self::BurntMeat => {
                &const { item("Burnt meat", "burnt_meat", ItemUse::Food { heal: 1 }, false) }
            }
        }
    }

    pub fn heal(self) -> Option<u32> {
        match self.def().usage {
            ItemUse::Food { heal } => Some(heal),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ResourceKind {
    Tree,
    CopperRock,
    TinRock,
}

pub struct NodeDef {
    pub name: &'static str,
    pub yields: ItemId,
    pub amount: u32,
    pub tool: ItemId,
    pub skill: Skill,
    pub swing_ticks: u32,
    pub base_chance: u32,
    pub chance_per_level: u32,
    pub xp: u32,
    pub regrow_ticks: u64,
    pub pick_half: Vec3,
    pub visual: VisualId,
    pub depleted: VisualId,
}

impl NodeDef {
    /// Chance that one swing yields an item.
    pub fn chance(&self, level: u32) -> u32 {
        (self.base_chance + self.chance_per_level * (level - 1)).min(900)
    }
}

const fn rock(name: &'static str, yields: ItemId, visual: VisualId) -> NodeDef {
    NodeDef {
        name,
        yields,
        amount: 4,
        tool: ItemId::Pickaxe,
        skill: Skill::Mining,
        swing_ticks: 20,
        base_chance: 250,
        chance_per_level: 25,
        xp: 30,
        regrow_ticks: 800,
        pick_half: Vec3::new(0.5, 0.45, 0.5),
        visual,
        depleted: VisualId::RockDepleted,
    }
}

impl ResourceKind {
    pub fn def(self) -> &'static NodeDef {
        match self {
            Self::Tree => {
                &const {
                    NodeDef {
                        name: "Tree",
                        yields: ItemId::Logs,
                        amount: 6,
                        tool: ItemId::Hatchet,
                        skill: Skill::Woodcutting,
                        swing_ticks: 16,
                        base_chance: 300,
                        chance_per_level: 25,
                        xp: 25,
                        regrow_ticks: 600,
                        pick_half: Vec3::new(0.5, 1.4, 0.5),
                        visual: VisualId::Tree,
                        depleted: VisualId::Stump,
                    }
                }
            }
            Self::CopperRock => {
                &const { rock("Copper rock", ItemId::CopperOre, VisualId::RockCopper) }
            }
            Self::TinRock => &const { rock("Tin rock", ItemId::TinOre, VisualId::RockTin) },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BuildingKind {
    House,
    Furnace,
    Anvil,
    Fire,
}

pub struct BuildingDef {
    pub name: &'static str,
    pub size: IVec2,
    /// How many cells away it sees.
    pub sight: i32,
    /// What can be made here. Empty for the house, which is the bank.
    pub recipe: Option<RecipeId>,
    pub pick_half: Vec3,
    pub visual: VisualId,
}

impl BuildingKind {
    pub fn def(self) -> &'static BuildingDef {
        const fn station(
            name: &'static str,
            recipe: RecipeId,
            half_height: f32,
            visual: VisualId,
        ) -> BuildingDef {
            BuildingDef {
                name,
                size: IVec2::ONE,
                sight: 4,
                recipe: Some(recipe),
                pick_half: Vec3::new(0.5, half_height, 0.5),
                visual,
            }
        }
        match self {
            Self::House => {
                &const {
                    BuildingDef {
                        name: "House",
                        size: IVec2::new(4, 4),
                        sight: 8,
                        recipe: None,
                        pick_half: Vec3::new(1.8, 1.4, 1.8),
                        visual: VisualId::House,
                    }
                }
            }
            Self::Furnace => {
                &const { station("Furnace", RecipeId::BronzeBar, 0.7, VisualId::Furnace) }
            }
            Self::Anvil => &const { station("Anvil", RecipeId::BronzeSword, 0.5, VisualId::Anvil) },
            Self::Fire => {
                &const { station("Cooking fire", RecipeId::CookedMeat, 0.5, VisualId::Fire) }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RecipeId {
    BronzeBar,
    BronzeSword,
    CookedMeat,
}

/// What a failed attempt makes instead.
pub struct Spoil {
    pub item: ItemId,
    pub base_chance: u32,
    pub less_per_level: u32,
    pub xp: u32,
}

pub struct RecipeDef {
    /// Finishes the sentence "Right-click: ...".
    pub verb: &'static str,
    pub needs: &'static str,
    pub skill: Skill,
    pub inputs: &'static [(ItemId, u32)],
    pub output: ItemId,
    pub ticks: u32,
    pub xp: u32,
    pub spoil: Option<Spoil>,
}

impl RecipeDef {
    /// One tick faster per level, down to half the base time.
    pub fn ticks_at(&self, level: u32) -> u32 {
        (self.ticks - (level - 1).min(self.ticks)).max(self.ticks / 2)
    }

    pub fn slots(&self) -> u32 {
        self.inputs.iter().map(|(_, n)| n).sum()
    }
}

impl Spoil {
    pub fn chance(&self, level: u32) -> u32 {
        self.base_chance
            .saturating_sub(self.less_per_level * (level - 1))
    }
}

impl RecipeId {
    pub fn def(self) -> &'static RecipeDef {
        match self {
            Self::BronzeBar => {
                &const {
                    RecipeDef {
                        verb: "smelt a bronze bar",
                        needs: "1 copper ore and 1 tin ore",
                        skill: Skill::Smithing,
                        inputs: &[(ItemId::CopperOre, 1), (ItemId::TinOre, 1)],
                        output: ItemId::BronzeBar,
                        ticks: 60,
                        xp: 35,
                        spoil: None,
                    }
                }
            }
            Self::BronzeSword => {
                &const {
                    RecipeDef {
                        verb: "smith a bronze sword",
                        needs: "2 bronze bars",
                        skill: Skill::Smithing,
                        inputs: &[(ItemId::BronzeBar, 2)],
                        output: ItemId::BronzeSword,
                        ticks: 100,
                        xp: 90,
                        spoil: None,
                    }
                }
            }
            Self::CookedMeat => {
                &const {
                    RecipeDef {
                        verb: "cook meat",
                        needs: "1 raw meat and 1 logs",
                        skill: Skill::Cooking,
                        inputs: &[(ItemId::RawMeat, 1), (ItemId::Logs, 1)],
                        output: ItemId::CookedMeat,
                        ticks: 40,
                        xp: 40,
                        spoil: Some(Spoil {
                            item: ItemId::BurntMeat,
                            base_chance: 300,
                            less_per_level: 30,
                            xp: 10,
                        }),
                    }
                }
            }
        }
    }
}

#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum UnitKind {
    Character,
    Cow,
}

pub struct UnitDef {
    /// Milli-tiles per tick.
    pub speed: u32,
    /// Starting values. A character's grow with its skills.
    pub hp: u32,
    pub attack: u32,
    pub strength: u32,
    pub defence: u32,
    /// Ticks between two swings.
    pub cadence: u64,
    /// Ticks per hitpoint healed by itself.
    pub regen_ticks: u64,
    pub loot: &'static [(ItemId, u32)],
    /// How long it lies on the ground at 0 hitpoints.
    pub down_ticks: u64,
    /// How many cells away it sees for the player. None: it is not the player's.
    pub sight: Option<i32>,
    /// How far it follows a target from where it lives. Zero: without limit.
    pub leash: i32,
    pub pick_half: Vec3,
}

impl UnitKind {
    pub fn def(self) -> &'static UnitDef {
        match self {
            Self::Character => {
                &const {
                    UnitDef {
                        speed: 125,
                        hp: 20,
                        attack: 1,
                        strength: 1,
                        defence: 1,
                        cadence: 40,
                        regen_ticks: 200,
                        loot: &[],
                        down_ticks: 200,
                        sight: Some(8),
                        leash: 0,
                        pick_half: Vec3::new(0.42, 0.88, 0.42),
                    }
                }
            }
            Self::Cow => {
                &const {
                    UnitDef {
                        speed: 50,
                        hp: 8,
                        attack: 1,
                        strength: 3,
                        defence: 1,
                        cadence: 50,
                        regen_ticks: 200,
                        loot: &[(ItemId::RawMeat, 2)],
                        down_ticks: 40,
                        sight: None,
                        leash: 9,
                        pick_half: Vec3::new(0.65, 0.7, 0.65),
                    }
                }
            }
        }
    }
}

/// What a thing looks like. The simulation only sets it; `view::visuals` decides which model
/// file belongs to it.
#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum VisualId {
    Character(u8),
    Cow,
    Tree,
    Stump,
    RockCopper,
    RockTin,
    RockDepleted,
    House,
    Furnace,
    Anvil,
    Fire,
    Item(ItemId),
}

pub const CHARACTER_NAMES: [&str; 2] = ["Emilio", "José"];
