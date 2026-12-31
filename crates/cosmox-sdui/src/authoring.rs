use std::collections::BTreeMap;

use serde_json::Value as JsonValue;

use crate::protocol::{UiAction, UiValue};

pub fn bind(pointer: impl Into<String>) -> UiValue {
    UiValue::bind(pointer)
}

pub fn literal(value: impl Into<JsonValue>) -> UiValue {
    UiValue::literal(value)
}

pub fn open_resource(rid: impl Into<UiValue>) -> UiAction {
    UiAction::OpenResource { rid: rid.into() }
}

pub fn change_page(page: impl Into<UiValue>) -> UiAction {
    UiAction::ChangePage { page: page.into() }
}

pub fn refresh() -> UiAction {
    UiAction::Refresh
}

pub fn open_external_url(url: impl Into<UiValue>) -> UiAction {
    UiAction::OpenExternalUrl { url: url.into() }
}

pub fn invoke_command<I, K, V>(command: impl Into<String>, args: I) -> UiAction
where
    I: IntoIterator<Item = (K, V)>,
    K: Into<String>,
    V: Into<UiValue>,
{
    UiAction::InvokeCommand {
        command: command.into(),
        args: args
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect::<BTreeMap<_, _>>(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Insets {
    All(f64),
    Symmetric { horizontal: f64, vertical: f64 },
    Ltrb(f64, f64, f64, f64),
}

impl Insets {
    pub const fn all(value: f64) -> Self {
        Self::All(value)
    }

    pub const fn symmetric(horizontal: f64, vertical: f64) -> Self {
        Self::Symmetric {
            horizontal,
            vertical,
        }
    }

    pub const fn ltrb(left: f64, top: f64, right: f64, bottom: f64) -> Self {
        Self::Ltrb(left, top, right, bottom)
    }
}

impl From<f64> for Insets {
    fn from(value: f64) -> Self {
        Self::All(value)
    }
}

impl From<[f64; 2]> for Insets {
    fn from(value: [f64; 2]) -> Self {
        Self::Symmetric {
            horizontal: value[0],
            vertical: value[1],
        }
    }
}

impl From<[f64; 4]> for Insets {
    fn from(value: [f64; 4]) -> Self {
        Self::Ltrb(value[0], value[1], value[2], value[3])
    }
}

impl From<Insets> for UiValue {
    fn from(value: Insets) -> Self {
        match value {
            Insets::All(all) => Self::from(all),
            Insets::Symmetric {
                horizontal,
                vertical,
            } => Self::from([horizontal, vertical]),
            Insets::Ltrb(left, top, right, bottom) => Self::from([left, top, right, bottom]),
        }
    }
}
