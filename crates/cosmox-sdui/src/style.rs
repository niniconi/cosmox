use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

use crate::protocol::UiValue;

/// Portable style properties shared by every node. Components may define
/// defaults, and documents may override individual properties.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct UiStyle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_width: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_width: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_height: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_height: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flex: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspect_ratio: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub justify: Option<Justify>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typography: Option<Typography>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_align: Option<TextAlign>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_lines: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overflow: Option<TextOverflow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_fit: Option<ImageFit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_shape: Option<MediaShape>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blur: Option<UiValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<UiValue>,
}

impl UiStyle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    /// Overlay `other` on top of this style, keeping existing values when
    /// `other` does not specify a property.
    pub fn merge(mut self, other: Self) -> Self {
        macro_rules! merge {
            ($($field:ident),+ $(,)?) => {
                $(
                    if other.$field.is_some() {
                        self.$field = other.$field;
                    }
                )+
            };
        }

        merge!(
            width,
            height,
            min_width,
            max_width,
            min_height,
            max_height,
            flex,
            aspect_ratio,
            padding,
            margin,
            gap,
            justify,
            align,
            wrap,
            background,
            border,
            radius,
            shadow,
            clip,
            color,
            typography,
            font_size,
            font_weight,
            line_height,
            text_align,
            max_lines,
            overflow,
            media_fit,
            media_shape,
            opacity,
            blur,
            gradient,
        );
        self
    }

    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = Some(wrap);
        self
    }

    pub fn clip(mut self, clip: bool) -> Self {
        self.clip = Some(clip);
        self
    }

    pub fn max_lines(mut self, max_lines: u32) -> Self {
        self.max_lines = Some(max_lines);
        self
    }

    pub fn justify(mut self, justify: Justify) -> Self {
        self.justify = Some(justify);
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        self.align = Some(align);
        self
    }

    pub fn typography(mut self, typography: Typography) -> Self {
        self.typography = Some(typography);
        self
    }

    pub fn text_align(mut self, text_align: TextAlign) -> Self {
        self.text_align = Some(text_align);
        self
    }

    pub fn overflow(mut self, overflow: TextOverflow) -> Self {
        self.overflow = Some(overflow);
        self
    }

    pub fn media_fit(mut self, fit: ImageFit) -> Self {
        self.media_fit = Some(fit);
        self
    }

    pub fn media_shape(mut self, shape: MediaShape) -> Self {
        self.media_shape = Some(shape);
        self
    }

    pub(crate) fn for_each_value(&self, f: &mut impl FnMut(&UiValue)) {
        macro_rules! visit {
            ($($field:ident),+ $(,)?) => {
                $(
                    if let Some(value) = &self.$field {
                        f(value);
                    }
                )+
            };
        }

        visit!(
            width,
            height,
            min_width,
            max_width,
            min_height,
            max_height,
            flex,
            aspect_ratio,
            padding,
            margin,
            gap,
            background,
            border,
            radius,
            shadow,
            color,
            font_size,
            font_weight,
            line_height,
            opacity,
            blur,
            gradient,
        );
    }
}

macro_rules! style_value_setters {
    ($($field:ident),+ $(,)?) => {
        impl UiStyle {
            $(
                pub fn $field(mut self, value: impl Into<UiValue>) -> Self {
                    self.$field = Some(value.into());
                    self
                }
            )+
        }
    };
}

style_value_setters!(
    width,
    height,
    min_width,
    max_width,
    min_height,
    max_height,
    flex,
    aspect_ratio,
    padding,
    margin,
    gap,
    background,
    border,
    radius,
    shadow,
    color,
    font_size,
    font_weight,
    line_height,
    opacity,
    blur,
    gradient,
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Justify {
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

impl Justify {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Start,
    Center,
    End,
    Stretch,
}

impl Align {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Center => "center",
            Self::End => "end",
            Self::Stretch => "stretch",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Typography {
    Headline,
    Title,
    Subtitle,
    Body,
    Caption,
    Label,
}

impl Typography {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextOverflow {
    Clip,
    Ellipsis,
    Visible,
    Fade,
}

impl TextOverflow {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clip => "clip",
            Self::Ellipsis => "ellipsis",
            Self::Visible => "visible",
            Self::Fade => "fade",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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
            Self::FitWidth => "fit_width",
            Self::FitHeight => "fit_height",
            Self::None => "none",
            Self::ScaleDown => "scale_down",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaShape {
    Rectangle,
    Circle,
}

impl MediaShape {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rectangle => "rectangle",
            Self::Circle => "circle",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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
    Direction,
    Justify,
    Align,
    Typography,
    TextAlign,
    TextOverflow,
    ImageFit,
    MediaShape,
    ButtonVariant,
);
