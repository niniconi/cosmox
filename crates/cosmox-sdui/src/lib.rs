//! Generic SDUI protocol, reusable components, and host slots.
//!
//! Plugins author `UiDocument` files and declare which host slot they
//! contribute to. The server only provides this protocol, the component
//! vocabulary, and the slot definitions.

pub mod contribution;
pub mod protocol;
pub mod slots;
pub mod validate;

pub use contribution::*;
pub use protocol::*;
pub use slots::*;
pub use validate::*;

pub mod prelude {
    pub use crate::contribution::*;
    pub use crate::protocol::*;
    pub use crate::slots::*;
    pub use crate::validate::*;
}
