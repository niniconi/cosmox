//! Generic SDUI protocol, reusable components, and host slots.
//!
//! Plugins author `UiDocument` files and declare which host slot they
//! contribute to. The server only provides this protocol, the component
//! vocabulary, and the slot definitions.
//!
//! The [`authoring`] helpers and [`components`] builders let Rust code construct
//! the same document tree without writing JSON by hand.

pub mod authoring;
pub mod components;
pub mod contribution;
pub mod protocol;
pub mod slots;
pub mod style;
pub mod validate;

pub use authoring::*;
pub use components::*;
pub use contribution::*;
pub use protocol::*;
pub use slots::*;
pub use style::*;
pub use validate::*;

pub mod prelude {
    pub use crate::authoring::*;
    pub use crate::components::*;
    pub use crate::contribution::*;
    pub use crate::protocol::*;
    pub use crate::slots::*;
    pub use crate::style::*;
    pub use crate::validate::*;
}
