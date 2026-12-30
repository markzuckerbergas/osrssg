//! Components, messages and resources of the legacy systems that still have a reader.

use bevy::prelude::*;

// === Messages ===

/// A unit should gather from a resource node.
#[derive(Message)]
pub struct GatherEvent {
    pub unit: Entity,
    pub resource: Entity,
}

/// The set of selected units changed.
#[derive(Message)]
pub struct SelectionChanged {
    pub selected_units: Vec<Entity>,
}

/// A unit's inventory changed.
#[derive(Message)]
pub struct InventoryChanged {
    pub unit: Entity,
}

// === Units ===

/// Marks an entity as selected by the player
#[derive(Component)]
pub struct Selected;

/// Marks an entity as currently moving to a destination
#[derive(Component)]
pub struct Moving;

/// Component for entities that can be controlled by the player
#[derive(Component)]
pub struct Controllable;

/// Individual destination for each unit
#[derive(Component)]
pub struct Destination {
    pub target: Vec3,
}

/// Component for unit collision detection
#[derive(Component)]
pub struct UnitCollision {
    pub radius: f32,
    pub allow_friendly_overlap: bool,
}

/// Timer for tracking stuck units
#[derive(Component)]
pub struct StuckTimer {
    pub timer: f32,
    pub last_position: Vec3,
    pub stuck_threshold: f32,
}

impl Default for StuckTimer {
    fn default() -> Self {
        Self {
            timer: 0.0,
            last_position: Vec3::ZERO,
            stuck_threshold: 2.0,
        }
    }
}

/// Marks the primary target for a group of units
#[derive(Component)]
pub struct PrimaryTarget;

/// Links an AnimationPlayer entity to the unit it belongs to
#[derive(Component)]
pub struct UnitAnimationPlayer {
    pub unit_entity: Entity,
}

// === Obstacles ===

/// Marks static obstacles in the scene
#[derive(Component)]
pub struct StaticObstacle;

/// Component for collision size of static obstacles
#[derive(Component)]
pub struct CollisionSize {
    pub size: Vec3,
}

impl CollisionSize {
    pub fn new(size: Vec3) -> Self {
        Self { size }
    }
}

// === Camera, minimap and UI markers ===

/// Marks the main game camera
#[derive(Component)]
pub struct MainCamera;

/// Marks the minimap UI container
#[derive(Component)]
pub struct MinimapUI;

/// Marks a player dot on the minimap
#[derive(Component)]
pub struct MinimapPlayerDot;

/// Marks the camera viewport indicator on the minimap
#[derive(Component)]
pub struct MinimapCameraViewport;

/// Marks the inventory UI root container
#[derive(Component)]
pub struct InventoryRoot;

/// Marks an inventory slot UI element
#[derive(Component)]
pub struct InventorySlot {
    pub slot_index: usize,
}

/// Tracks drag selection state
#[derive(Component)]
pub struct DragSelection {
    pub start_pos: Vec2,
    pub current_pos: Vec2,
}

/// Marks the drag selection box UI element
#[derive(Component)]
pub struct DragSelectionBox;

// === Gathering ===

/// Types of resources that can be gathered
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResourceKind {
    Copper,
    Tin,
    Wood,
}

impl ResourceKind {
    /// Get the display name for the resource
    pub fn display_name(&self) -> &'static str {
        match self {
            ResourceKind::Copper => "Copper rock",
            ResourceKind::Tin => "Tin rock",
            ResourceKind::Wood => "Tree",
        }
    }

    /// Get the base gather rate (items per second)
    pub fn base_gather_rate(&self) -> f32 {
        match self {
            ResourceKind::Copper => 0.45,
            ResourceKind::Tin => 0.45,
            ResourceKind::Wood => 0.55,
        }
    }
}

/// Unique identifier for items in inventories
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemId {
    CopperOre,
    TinOre,
    Logs,
}

impl ItemId {
    /// Get the display name for the item
    pub fn display_name(&self) -> &'static str {
        match self {
            ItemId::CopperOre => "Copper ore",
            ItemId::TinOre => "Tin ore",
            ItemId::Logs => "Logs",
        }
    }

    /// Get the maximum stack size for this item (1 per slot)
    pub fn max_stack_size(&self) -> u16 {
        1
    }

    /// Get the item color for UI display (matches the node's world color)
    pub fn ui_color(&self) -> [f32; 4] {
        match self {
            ItemId::CopperOre => [0.9, 0.6, 0.3, 1.0],
            ItemId::TinOre => [0.8, 0.8, 0.9, 1.0],
            ItemId::Logs => [0.2, 0.8, 0.2, 1.0],
        }
    }
}

impl From<ResourceKind> for ItemId {
    fn from(resource: ResourceKind) -> Self {
        match resource {
            ResourceKind::Copper => ItemId::CopperOre,
            ResourceKind::Tin => ItemId::TinOre,
            ResourceKind::Wood => ItemId::Logs,
        }
    }
}

/// Represents a stack of items in an inventory slot
#[derive(Debug, Clone, Copy)]
pub struct ItemStack {
    pub id: ItemId,
    pub qty: u16,
}

impl ItemStack {
    pub fn new(id: ItemId, qty: u16) -> Self {
        Self { id, qty }
    }
}

/// Marks an entity as a resource node that can be harvested
#[derive(Component)]
pub struct ResourceNode {
    pub kind: ResourceKind,
    pub remaining: u32,
    pub gather_rate: f32,   // Items per second
    pub gather_radius: f32, // How close units need to be to gather
}

impl ResourceNode {
    pub fn new(kind: ResourceKind, remaining: u32, gather_rate: f32, gather_radius: f32) -> Self {
        Self {
            kind,
            remaining,
            gather_rate,
            gather_radius,
        }
    }
}

/// Per-unit inventory with 28 slots
#[derive(Component)]
pub struct Inventory {
    pub slots: [Option<ItemStack>; 28],
}

impl Default for Inventory {
    fn default() -> Self {
        Self { slots: [None; 28] }
    }
}

impl Inventory {
    pub fn new() -> Self {
        Self::default()
    }

    /// Try to add items to the inventory, returns the number of items actually added
    pub fn add_items(&mut self, item_id: ItemId, qty: u16, max_stack: u16) -> u16 {
        let mut remaining = qty;

        // First, try to add to existing stacks
        for slot in &mut self.slots {
            if remaining == 0 {
                break;
            }

            if let Some(stack) = slot {
                if stack.id == item_id && stack.qty < max_stack {
                    let can_add = (max_stack - stack.qty).min(remaining);
                    stack.qty += can_add;
                    remaining -= can_add;
                }
            }
        }

        // Then, try to add to empty slots
        for slot in &mut self.slots {
            if remaining == 0 {
                break;
            }

            if slot.is_none() {
                let stack_size = remaining.min(max_stack);
                *slot = Some(ItemStack::new(item_id, stack_size));
                remaining -= stack_size;
            }
        }

        qty - remaining
    }

    /// Check if the inventory is full
    pub fn is_full(&self) -> bool {
        self.slots.iter().all(|slot| slot.is_some())
    }

    /// Get the number of used slots
    pub fn used_slots(&self) -> usize {
        self.slots.iter().filter(|slot| slot.is_some()).count()
    }
}

/// State of gathering process
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatherState {
    Walking,    // Moving to resource node
    Harvesting, // Currently gathering
    Full,       // Inventory is full, need to stop
}

/// Component attached when a unit is ordered to gather resources
#[derive(Component)]
pub struct GatherTask {
    pub target: Entity,
    pub timer: Timer,
    pub state: GatherState,
}

impl GatherTask {
    pub fn new(target: Entity, gather_rate: f32) -> Self {
        let interval = 1.0 / gather_rate; // Convert rate to interval in seconds
        Self {
            target,
            timer: Timer::from_seconds(interval, TimerMode::Repeating),
            state: GatherState::Walking,
        }
    }
}

// === Resources ===

/// Camera settings for isometric view
#[derive(Resource)]
pub struct CameraSettings {
    pub move_speed: f32,
    pub edge_scroll_margin: f32, // Pixels from edge to trigger scrolling
    pub edge_scroll_speed: f32,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
}

impl Default for CameraSettings {
    fn default() -> Self {
        Self {
            move_speed: 8.0,
            edge_scroll_margin: 50.0,
            edge_scroll_speed: 8.0,
            bounds_min: Vec3::new(-50.0, 0.0, -50.0),
            bounds_max: Vec3::new(50.0, 15.0, 50.0),
        }
    }
}

/// Minimap settings
#[derive(Resource)]
pub struct MinimapSettings {
    pub size: Vec2,
}

impl Default for MinimapSettings {
    fn default() -> Self {
        Self {
            size: Vec2::new(200.0, 200.0),
        }
    }
}

/// Animation system using the AnimationGraph approach
#[derive(Resource)]
pub struct UnitAnimations {
    pub walk_node: AnimationNodeIndex,
    pub idle_node: AnimationNodeIndex,
    pub animation_graph: Handle<AnimationGraph>,
}

/// Resource to track minimap drag state
#[derive(Resource, Default)]
pub struct MinimapDragState {
    pub is_dragging: bool,
    pub last_mouse_pos: Option<Vec2>,
}

/// Global configuration for the resource gathering system
#[derive(Resource)]
pub struct GatheringConfig {
    /// Default radius for gathering
    pub default_gather_radius: f32,
}

impl Default for GatheringConfig {
    fn default() -> Self {
        Self {
            default_gather_radius: 1.5,
        }
    }
}
