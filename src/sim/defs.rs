//! Everything that is a number or a name per kind of thing. Balance lives here and nowhere else.
//! Durations are in ticks (20 per second), chances in thousandths.

use bevy::prelude::*;

use super::skills::Skill;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, serde::Serialize, serde::Deserialize)]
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
    IronOre,
    Coal,
    IronBar,
    IronSword,
    IronHatchet,
    IronPickaxe,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ToolKind {
    Hatchet,
    Pickaxe,
}

impl ToolKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Hatchet => "hatchet",
            Self::Pickaxe => "pickaxe",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ItemUse {
    Material,
    /// `bonus` is added to the chance of every swing.
    Tool {
        kind: ToolKind,
        bonus: u32,
    },
    Weapon {
        accuracy: i32,
        power: u32,
    },
    Food {
        heal: u32,
    },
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
    pub const ALL: [Self; 16] = [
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
        Self::IronOre,
        Self::Coal,
        Self::IronBar,
        Self::IronSword,
        Self::IronHatchet,
        Self::IronPickaxe,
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
        const fn tool(kind: ToolKind, bonus: u32) -> ItemUse {
            ItemUse::Tool { kind, bonus }
        }
        const HATCHET: ItemUse = tool(ToolKind::Hatchet, 0);
        const PICKAXE: ItemUse = tool(ToolKind::Pickaxe, 0);
        const IRON_HATCHET: ItemUse = tool(ToolKind::Hatchet, 150);
        const IRON_PICKAXE: ItemUse = tool(ToolKind::Pickaxe, 150);
        const SWORD: ItemUse = ItemUse::Weapon {
            accuracy: 3,
            power: 9,
        };
        const IRON_SWORD: ItemUse = ItemUse::Weapon {
            accuracy: 6,
            power: 16,
        };
        match self {
            Self::Hatchet => &const { item("Hatchet", "hatchet", HATCHET, true) },
            Self::Pickaxe => &const { item("Pickaxe", "pickaxe", PICKAXE, true) },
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
            Self::IronOre => &const { item("Iron ore", "iron_ore", ItemUse::Material, false) },
            Self::Coal => &const { item("Coal", "coal", ItemUse::Material, false) },
            Self::IronBar => &const { item("Iron bar", "iron_bar", ItemUse::Material, false) },
            Self::IronSword => &const { item("Iron sword", "iron_sword", IRON_SWORD, true) },
            Self::IronHatchet => {
                &const { item("Iron hatchet", "iron_hatchet", IRON_HATCHET, true) }
            }
            Self::IronPickaxe => {
                &const { item("Iron pickaxe", "iron_pickaxe", IRON_PICKAXE, true) }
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

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, serde::Serialize, serde::Deserialize)]
pub enum ResourceKind {
    Tree,
    CopperRock,
    TinRock,
    IronRock,
    CoalRock,
}

pub struct NodeDef {
    pub name: &'static str,
    pub yields: ItemId,
    pub amount: u32,
    pub tool: ToolKind,
    pub skill: Skill,
    pub min_level: u32,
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
        tool: ToolKind::Pickaxe,
        skill: Skill::Mining,
        min_level: 1,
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
                        tool: ToolKind::Hatchet,
                        skill: Skill::Woodcutting,
                        min_level: 1,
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
            Self::IronRock => {
                &const {
                    NodeDef {
                        min_level: 7,
                        base_chance: 150,
                        xp: 50,
                        ..rock("Iron rock", ItemId::IronOre, VisualId::RockIron)
                    }
                }
            }
            Self::CoalRock => {
                &const {
                    NodeDef {
                        min_level: 5,
                        base_chance: 200,
                        xp: 40,
                        ..rock("Coal rock", ItemId::Coal, VisualId::RockCoal)
                    }
                }
            }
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
    pub recipes: &'static [RecipeId],
    pub pick_half: Vec3,
    pub visual: VisualId,
}

impl BuildingKind {
    pub fn def(self) -> &'static BuildingDef {
        const fn station(
            name: &'static str,
            recipes: &'static [RecipeId],
            half_height: f32,
            visual: VisualId,
        ) -> BuildingDef {
            BuildingDef {
                name,
                size: IVec2::ONE,
                sight: 4,
                recipes,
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
                        // As far as the pasture, so that the cows are in sight from the start.
                        sight: 10,
                        recipes: &[],
                        pick_half: Vec3::new(1.8, 1.4, 1.8),
                        visual: VisualId::House,
                    }
                }
            }
            Self::Furnace => {
                const RECIPES: &[RecipeId] = &[RecipeId::BronzeBar, RecipeId::IronBar];
                &const { station("Furnace", RECIPES, 0.7, VisualId::Furnace) }
            }
            Self::Anvil => {
                const RECIPES: &[RecipeId] = &[
                    RecipeId::BronzeSword,
                    RecipeId::IronHatchet,
                    RecipeId::IronPickaxe,
                    RecipeId::IronSword,
                ];
                &const { station("Anvil", RECIPES, 0.5, VisualId::Anvil) }
            }
            Self::Fire => {
                &const { station("Cooking fire", &[RecipeId::CookedMeat], 0.5, VisualId::Fire) }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RecipeId {
    BronzeBar,
    BronzeSword,
    CookedMeat,
    IronBar,
    IronHatchet,
    IronPickaxe,
    IronSword,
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
    pub min_level: u32,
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
    pub const ALL: [Self; 7] = [
        Self::BronzeBar,
        Self::IronBar,
        Self::BronzeSword,
        Self::IronHatchet,
        Self::IronPickaxe,
        Self::IronSword,
        Self::CookedMeat,
    ];

    pub fn def(self) -> &'static RecipeDef {
        const fn iron(
            verb: &'static str,
            needs: &'static str,
            min_level: u32,
            inputs: &'static [(ItemId, u32)],
            output: ItemId,
            xp: u32,
        ) -> RecipeDef {
            RecipeDef {
                verb,
                needs,
                skill: Skill::Smithing,
                min_level,
                inputs,
                output,
                ticks: 100,
                xp,
                spoil: None,
            }
        }
        match self {
            Self::IronBar => {
                const INPUTS: &[(ItemId, u32)] = &[(ItemId::IronOre, 1), (ItemId::Coal, 1)];
                &const {
                    iron(
                        "smelt an iron bar",
                        "1 iron ore and 1 coal",
                        5,
                        INPUTS,
                        ItemId::IronBar,
                        70,
                    )
                }
            }
            Self::IronHatchet => {
                const INPUTS: &[(ItemId, u32)] = &[(ItemId::IronBar, 2)];
                &const {
                    iron(
                        "forge an iron hatchet",
                        "2 iron bars",
                        5,
                        INPUTS,
                        ItemId::IronHatchet,
                        140,
                    )
                }
            }
            Self::IronPickaxe => {
                const INPUTS: &[(ItemId, u32)] = &[(ItemId::IronBar, 2)];
                &const {
                    iron(
                        "forge an iron pickaxe",
                        "2 iron bars",
                        6,
                        INPUTS,
                        ItemId::IronPickaxe,
                        140,
                    )
                }
            }
            Self::IronSword => {
                const INPUTS: &[(ItemId, u32)] = &[(ItemId::IronBar, 3)];
                &const {
                    iron(
                        "forge an iron sword",
                        "3 iron bars",
                        7,
                        INPUTS,
                        ItemId::IronSword,
                        220,
                    )
                }
            }
            Self::BronzeBar => {
                &const {
                    RecipeDef {
                        verb: "smelt a bronze bar",
                        needs: "1 copper ore and 1 tin ore",
                        skill: Skill::Smithing,
                        min_level: 1,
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
                        min_level: 1,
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
                        min_level: 1,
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

#[derive(
    Component, Clone, Copy, PartialEq, Eq, Hash, Debug, serde::Serialize, serde::Deserialize,
)]
pub enum UnitKind {
    Character,
    Cow,
    Wolf,
}

pub struct UnitDef {
    pub name: &'static str,
    pub visual: VisualId,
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
    /// It attacks characters that come this close. Zero: it only fights back.
    pub aggro: i32,
    pub pick_half: Vec3,
}

impl UnitKind {
    pub fn def(self) -> &'static UnitDef {
        match self {
            Self::Character => {
                &const {
                    UnitDef {
                        name: "Character",
                        visual: VisualId::Character(0),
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
                        aggro: 0,
                        pick_half: Vec3::new(0.42, 0.88, 0.42),
                    }
                }
            }
            Self::Cow => {
                &const {
                    UnitDef {
                        name: "Cow",
                        visual: VisualId::Cow,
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
                        aggro: 0,
                        pick_half: Vec3::new(0.65, 0.7, 0.65),
                    }
                }
            }
            Self::Wolf => {
                &const {
                    UnitDef {
                        name: "Wolf",
                        visual: VisualId::Wolf,
                        // A little slower than a character, so running away works.
                        speed: 110,
                        hp: 14,
                        attack: 5,
                        strength: 6,
                        defence: 4,
                        cadence: 40,
                        regen_ticks: 100,
                        loot: &[(ItemId::RawMeat, 1)],
                        down_ticks: 40,
                        sight: None,
                        leash: 12,
                        aggro: 6,
                        pick_half: Vec3::new(0.55, 0.55, 0.55),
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
    Wolf,
    Tree,
    Stump,
    RockCopper,
    RockTin,
    RockIron,
    RockCoal,
    RockDepleted,
    House,
    Furnace,
    Anvil,
    Fire,
    Item(ItemId),
}

pub const CHARACTER_NAMES: [&str; 2] = ["Emilio", "José"];
