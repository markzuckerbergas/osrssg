//! Bags, the bank and things lying on the ground.

use bevy::prelude::*;

use super::defs::{ItemId, ItemUse, ToolKind};

pub const BAG_SLOTS: usize = 20;

/// What a character carries: one item per slot, nothing stacks.
#[derive(Component, Default, Clone, Debug, PartialEq)]
pub struct Bag {
    slots: [Option<ItemId>; BAG_SLOTS],
}

impl Bag {
    pub fn slot(&self, i: usize) -> Option<ItemId> {
        self.slots[i]
    }

    pub fn set_slot(&mut self, i: usize, item: Option<ItemId>) {
        self.slots[i] = item;
    }

    pub fn items(&self) -> impl Iterator<Item = ItemId> + '_ {
        self.slots.iter().flatten().copied()
    }

    pub fn count(&self, item: ItemId) -> u32 {
        self.items().filter(|i| *i == item).count() as u32
    }

    pub fn has(&self, item: ItemId) -> bool {
        self.count(item) > 0
    }

    pub fn used(&self) -> u32 {
        self.items().count() as u32
    }

    pub fn free(&self) -> u32 {
        BAG_SLOTS as u32 - self.used()
    }

    /// False if there is no room.
    pub fn add(&mut self, item: ItemId) -> bool {
        let Some(slot) = self.slots.iter_mut().find(|s| s.is_none()) else {
            return false;
        };
        *slot = Some(item);
        true
    }

    /// Removes up to `n`, leaving the other slots where they are. Returns how many it removed.
    pub fn remove(&mut self, item: ItemId, n: u32) -> u32 {
        let mut removed = 0;
        for slot in &mut self.slots {
            if removed < n && *slot == Some(item) {
                *slot = None;
                removed += 1;
            }
        }
        removed
    }

    /// The best tool of a kind carried, and its bonus.
    pub fn tool(&self, wanted: ToolKind) -> Option<(ItemId, u32)> {
        self.items()
            .filter_map(|item| match item.def().usage {
                ItemUse::Tool { kind, bonus } if kind == wanted => Some((item, bonus)),
                _ => None,
            })
            .max_by_key(|(_, bonus)| *bonus)
    }

    /// The strongest weapon carried. Carrying is enough to use it.
    pub fn weapon(&self) -> Option<ItemId> {
        self.items()
            .filter_map(|item| match item.def().usage {
                ItemUse::Weapon { power, .. } => Some((power, item)),
                _ => None,
            })
            .max_by_key(|(power, _)| *power)
            .map(|(_, item)| item)
    }
}

/// The player's shared storage in the house. Everything stacks and there is no limit.
#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct Bank {
    stock: [u32; ItemId::ALL.len()],
}

impl Bank {
    pub fn count(&self, item: ItemId) -> u32 {
        self.stock[item as usize]
    }

    pub fn put(&mut self, item: ItemId, n: u32) {
        self.stock[item as usize] += n;
    }

    /// Moves everything that is not marked `keep` out of the bag. Returns how many items.
    pub fn store_all(&mut self, bag: &mut Bag) -> u32 {
        ItemId::ALL
            .into_iter()
            .filter(|item| !item.def().keep)
            .map(|item| self.store(bag, item, u32::MAX))
            .sum()
    }

    pub fn store(&mut self, bag: &mut Bag, item: ItemId, n: u32) -> u32 {
        let moved = bag.remove(item, n);
        self.stock[item as usize] += moved;
        moved
    }

    /// Moves up to `n` into the bag, as far as stock and room allow.
    pub fn take(&mut self, bag: &mut Bag, item: ItemId, n: u32) -> u32 {
        let moved = n.min(self.count(item)).min(bag.free());
        for _ in 0..moved {
            bag.add(item);
        }
        self.stock[item as usize] -= moved;
        moved
    }

    /// Swaps the bag's contents for as many whole sets of `inputs` as exist and fit, but at most
    /// `limit`. Items marked `keep` stay in the bag. Returns the number of sets.
    pub fn exchange_for(&mut self, bag: &mut Bag, inputs: &[(ItemId, u32)], limit: u32) -> u32 {
        self.store_all(bag);
        for (item, _) in inputs {
            self.store(bag, *item, u32::MAX);
        }
        let per_set: u32 = inputs.iter().map(|(_, n)| n).sum();
        let sets = sets(inputs, |item| self.count(item))
            .min(bag.free() / per_set)
            .min(limit);
        for (item, n) in inputs {
            self.take(bag, *item, n * sets);
        }
        sets
    }
}

/// How many whole sets of `inputs` can be made from the counts given.
pub fn sets(inputs: &[(ItemId, u32)], count: impl Fn(ItemId) -> u32) -> u32 {
    inputs
        .iter()
        .map(|(item, n)| count(*item) / n)
        .min()
        .unwrap_or(0)
}

/// Items lying on one cell. They block nobody.
#[derive(Component, Clone, Copy, Debug)]
pub struct GroundItem {
    pub item: ItemId,
    /// Zero once taken; the entity is removed at the end of the same system.
    pub count: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bag_of(items: &[(ItemId, u32)]) -> Bag {
        let mut bag = Bag::default();
        for (item, n) in items {
            for _ in 0..*n {
                assert!(bag.add(*item));
            }
        }
        bag
    }

    #[test]
    fn a_full_bag_refuses_items() {
        let mut bag = bag_of(&[(ItemId::Logs, 20)]);
        assert!(!bag.add(ItemId::Logs));
        assert_eq!(bag.remove(ItemId::Logs, 3), 3);
        assert_eq!((bag.used(), bag.free()), (17, 3));
    }

    #[test]
    fn the_better_tool_is_used() {
        let mut bag = bag_of(&[(ItemId::IronPickaxe, 1), (ItemId::Pickaxe, 1)]);
        assert_eq!(
            bag.tool(ToolKind::Pickaxe),
            Some((ItemId::IronPickaxe, 150))
        );
        bag.remove(ItemId::IronPickaxe, 1);
        assert_eq!(bag.tool(ToolKind::Pickaxe), Some((ItemId::Pickaxe, 0)));
        assert_eq!(bag.tool(ToolKind::Hatchet), None);
    }

    #[test]
    fn storing_everything_keeps_tools_weapons_and_meals() {
        let mut bank = Bank::default();
        let mut bag = bag_of(&[
            (ItemId::Hatchet, 1),
            (ItemId::Logs, 5),
            (ItemId::CookedMeat, 2),
            (ItemId::BurntMeat, 1),
        ]);
        assert_eq!(bank.store_all(&mut bag), 6);
        assert_eq!(bank.count(ItemId::Logs), 5);
        assert_eq!(bag, bag_of(&[(ItemId::Hatchet, 1)]).with_gap(5));
    }

    impl Bag {
        /// The bag above, with the meals where they were before the logs left.
        fn with_gap(mut self, logs: usize) -> Self {
            self.slots[1 + logs] = Some(ItemId::CookedMeat);
            self.slots[2 + logs] = Some(ItemId::CookedMeat);
            self
        }
    }

    #[test]
    fn an_exchange_loads_whole_sets_only() {
        let inputs = [(ItemId::RawMeat, 1), (ItemId::Logs, 1)];
        let mut bank = Bank::default();
        bank.store(&mut bag_of(&[(ItemId::Logs, 20)]), ItemId::Logs, 20);
        let mut bag = bag_of(&[(ItemId::Hatchet, 1), (ItemId::RawMeat, 13)]);
        // 19 slots are left beside the hatchet: 9 sets of 2.
        assert_eq!(bank.exchange_for(&mut bag, &inputs, u32::MAX), 9);
        assert_eq!(bag.count(ItemId::RawMeat), 9);
        assert_eq!(bag.count(ItemId::Logs), 9);
        assert_eq!(bank.count(ItemId::RawMeat), 4);
        assert_eq!(bank.count(ItemId::Logs), 11);
        assert_eq!(bank.exchange_for(&mut bag, &inputs, 2), 2);
        assert_eq!(bag.count(ItemId::Logs), 2);
    }
}
