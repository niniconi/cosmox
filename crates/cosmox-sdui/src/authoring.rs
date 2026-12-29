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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextStyle {
    Headline,
    Title,
    Subtitle,
    Body,
    Caption,
    Label,
}

impl TextStyle {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Headline => "headline",
            Self::Title => "title",
            Self::Subtitle => "subtitle",
            Self::Body => "body",
            Self::Caption => "caption",
            Self::Label => "label",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Filled,
    Tonal,
    Outlined,
    Text,
}

impl ButtonVariant {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Filled => "filled",
            Self::Tonal => "tonal",
            Self::Outlined => "outlined",
            Self::Text => "text",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFit {
    Cover,
    Contain,
    Fill,
    FitWidth,
    FitHeight,
    None,
    ScaleDown,
}

impl ImageFit {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Contain => "contain",
            Self::Fill => "fill",
            Self::FitWidth => "fitWidth",
            Self::FitHeight => "fitHeight",
            Self::None => "none",
            Self::ScaleDown => "scaleDown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Horizontal,
    Vertical,
}

impl Direction {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainAxisAlignment {
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

impl MainAxisAlignment {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Center => "center",
            Self::End => "end",
            Self::SpaceBetween => "space_between",
            Self::SpaceAround => "space_around",
            Self::SpaceEvenly => "space_evenly",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrossAxisAlignment {
    Start,
    Center,
    End,
    Stretch,
}

impl CrossAxisAlignment {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Center => "center",
            Self::End => "end",
            Self::Stretch => "stretch",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Start,
    Center,
    End,
    Justify,
}

impl TextAlign {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Center => "center",
            Self::End => "end",
            Self::Justify => "justify",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EdgeInsets {
    All(f64),
    Symmetric { horizontal: f64, vertical: f64 },
    Ltrb(f64, f64, f64, f64),
}

impl EdgeInsets {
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

impl From<f64> for EdgeInsets {
    fn from(value: f64) -> Self {
        Self::All(value)
    }
}

impl From<[f64; 2]> for EdgeInsets {
    fn from(value: [f64; 2]) -> Self {
        Self::Symmetric {
            horizontal: value[0],
            vertical: value[1],
        }
    }
}

impl From<[f64; 4]> for EdgeInsets {
    fn from(value: [f64; 4]) -> Self {
        Self::Ltrb(value[0], value[1], value[2], value[3])
    }
}

impl From<EdgeInsets> for UiValue {
    fn from(value: EdgeInsets) -> Self {
        match value {
            EdgeInsets::All(all) => Self::from(all),
            EdgeInsets::Symmetric {
                horizontal,
                vertical,
            } => Self::from([horizontal, vertical]),
            EdgeInsets::Ltrb(left, top, right, bottom) => Self::from([left, top, right, bottom]),
        }
    }
}

macro_rules! impl_string_enum_value {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl From<$ty> for UiValue {
                fn from(value: $ty) -> Self {
                    Self::Literal(JsonValue::String(value.as_str().to_owned()))
                }
            }
        )+
    };
}

impl_string_enum_value!(
    TextStyle,
    ButtonVariant,
    ImageFit,
    Direction,
    MainAxisAlignment,
    CrossAxisAlignment,
    TextAlign,
);
