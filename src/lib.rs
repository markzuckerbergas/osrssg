//! A tile-based strategy game about a small crew that gathers, crafts and fights.
//!
//! [`sim`] is the whole game without a window and is what most tests run. [`view`] draws it and
//! turns clicks into orders. Dependencies go one way: `view` knows `sim`, never the reverse.

pub mod sim;
pub mod view;
