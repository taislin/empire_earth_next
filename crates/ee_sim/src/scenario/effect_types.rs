//! Typed inputs shared by scenario effects.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerChange {
    ResetTimer,
    SetOn(bool),
    SetFired(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiToggle {
    Active,
    Cheating,
    Attack,
    Defense,
    Building,
    Exploration,
    IgnoreOthers,
    Gathering,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Favorite {
    Air,
    Land,
    Sea,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskTarget {
    Unit(u32),
    Tile(i32, i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadKind {
    Garrison,
    Transport,
}

/// A scenario change to one unit or to a player’s class upgrade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttributeChange {
    pub attribute: u32,
    pub percent: bool,
    pub amount: i32,
    pub mode: i32,
}
