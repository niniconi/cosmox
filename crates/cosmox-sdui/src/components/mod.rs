use std::collections::BTreeMap;

use crate::protocol::{UiAction, UiValue};

mod content;
mod data;
mod layout;

pub use content::*;
pub use data::*;
pub use layout::*;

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
