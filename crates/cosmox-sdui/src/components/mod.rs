use std::collections::BTreeMap;

use crate::{
    protocol::{UiAction, UiNode, UiValue},
    style::UiStyle,
};

mod primitives;
mod recipes;

pub use primitives::*;
pub use recipes::*;

pub(crate) fn insert_opt<T: Into<UiValue>>(
    props: &mut BTreeMap<String, UiValue>,
    key: &str,
    value: Option<T>,
) {
    if let Some(value) = value {
        props.insert(key.to_owned(), value.into());
    }
}

pub(crate) fn on_map(trigger: &str, action: Option<UiAction>) -> BTreeMap<String, UiAction> {
    let mut on = BTreeMap::new();
    if let Some(action) = action {
        on.insert(trigger.to_owned(), action);
    }
    on
}

pub(crate) fn slot(slots: &mut BTreeMap<String, Vec<UiNode>>, name: &str, node: impl Into<UiNode>) {
    slots.entry(name.to_owned()).or_default().push(node.into());
}

/// Overlay a style on a builder before it becomes a node.
pub trait Styled: Into<UiNode> {
    fn style(self, style: UiStyle) -> UiNode {
        let mut node = self.into();
        node.style = node.style.merge(style);
        node
    }
}

impl<T: Into<UiNode>> Styled for T {}
