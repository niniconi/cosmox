use std::collections::BTreeMap;

use crate::{
    protocol::{UiAction, UiNode, UiValue},
    style::{
        Align, ButtonVariant, Direction, ImageFit, Justify, MediaShape, TextAlign, Typography,
        UiStyle,
    },
};

use super::{insert_opt, on_map};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Container {
    style: UiStyle,
    on_tap: Option<UiAction>,
    children: Vec<UiNode>,
}

impl Container {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn child(mut self, child: impl Into<UiNode>) -> Self {
        self.children.push(child.into());
        self
    }

    pub fn children<I, C>(mut self, children: I) -> Self
    where
        I: IntoIterator<Item = C>,
        C: Into<UiNode>,
    {
        self.children.extend(children.into_iter().map(Into::into));
        self
    }

    pub fn on_tap(mut self, action: UiAction) -> Self {
        self.on_tap = Some(action);
        self
    }
}

impl From<Container> for UiNode {
    fn from(container: Container) -> Self {
        UiNode {
            kind: "box".to_owned(),
            style: container.style,
            children: container.children,
            on: on_map("tap", container.on_tap),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Flex {
    direction: Direction,
    style: UiStyle,
    children: Vec<UiNode>,
}

impl Flex {
    pub fn row() -> Self {
        Self {
            direction: Direction::Horizontal,
            style: UiStyle::default(),
            children: Vec::new(),
        }
    }

    pub fn column() -> Self {
        Self {
            direction: Direction::Vertical,
            style: UiStyle::default(),
            children: Vec::new(),
        }
    }

    pub fn direction(mut self, direction: Direction) -> Self {
        self.direction = direction;
        self
    }

    pub fn justify(mut self, justify: Justify) -> Self {
        self.style.justify = Some(justify);
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        self.style.align = Some(align);
        self
    }

    pub fn gap(mut self, gap: impl Into<UiValue>) -> Self {
        self.style.gap = Some(gap.into());
        self
    }

    pub fn wrap(mut self, wrap: bool) -> Self {
        self.style.wrap = Some(wrap);
        self
    }

    pub fn child(mut self, child: impl Into<UiNode>) -> Self {
        self.children.push(child.into());
        self
    }

    pub fn children<I, C>(mut self, children: I) -> Self
    where
        I: IntoIterator<Item = C>,
        C: Into<UiNode>,
    {
        self.children.extend(children.into_iter().map(Into::into));
        self
    }
}

impl From<Flex> for UiNode {
    fn from(flex: Flex) -> Self {
        let mut props = BTreeMap::new();
        props.insert("direction".to_owned(), flex.direction.into());

        UiNode {
            kind: "flex".to_owned(),
            props,
            style: flex.style,
            children: flex.children,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Grid {
    columns: Option<u32>,
    style: UiStyle,
    children: Vec<UiNode>,
}

impl Grid {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn columns(mut self, columns: u32) -> Self {
        self.columns = Some(columns);
        self
    }

    pub fn gap(mut self, gap: impl Into<UiValue>) -> Self {
        self.style.gap = Some(gap.into());
        self
    }

    pub fn child(mut self, child: impl Into<UiNode>) -> Self {
        self.children.push(child.into());
        self
    }

    pub fn children<I, C>(mut self, children: I) -> Self
    where
        I: IntoIterator<Item = C>,
        C: Into<UiNode>,
    {
        self.children.extend(children.into_iter().map(Into::into));
        self
    }
}

impl From<Grid> for UiNode {
    fn from(grid: Grid) -> Self {
        let mut props = BTreeMap::new();
        insert_opt(&mut props, "columns", grid.columns);

        UiNode {
            kind: "grid".to_owned(),
            props,
            style: grid.style,
            children: grid.children,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stack {
    style: UiStyle,
    children: Vec<UiNode>,
}

impl Stack {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn child(mut self, child: impl Into<UiNode>) -> Self {
        self.children.push(child.into());
        self
    }

    pub fn children<I, C>(mut self, children: I) -> Self
    where
        I: IntoIterator<Item = C>,
        C: Into<UiNode>,
    {
        self.children.extend(children.into_iter().map(Into::into));
        self
    }
}

impl From<Stack> for UiNode {
    fn from(stack: Stack) -> Self {
        UiNode {
            kind: "stack".to_owned(),
            style: stack.style,
            children: stack.children,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scroll {
    style: UiStyle,
    children: Vec<UiNode>,
}

impl Scroll {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn child(mut self, child: impl Into<UiNode>) -> Self {
        self.children.push(child.into());
        self
    }

    pub fn children<I, C>(mut self, children: I) -> Self
    where
        I: IntoIterator<Item = C>,
        C: Into<UiNode>,
    {
        self.children.extend(children.into_iter().map(Into::into));
        self
    }
}

impl From<Scroll> for UiNode {
    fn from(scroll: Scroll) -> Self {
        UiNode {
            kind: "scroll".to_owned(),
            style: scroll.style,
            children: scroll.children,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    value: UiValue,
    style: UiStyle,
}

impl Text {
    pub fn new(value: impl Into<UiValue>) -> Self {
        Self {
            value: value.into(),
            style: UiStyle::default(),
        }
    }

    pub fn role(mut self, role: Typography) -> Self {
        self.style.typography = Some(role);
        self
    }

    pub fn max_lines(mut self, max_lines: u32) -> Self {
        self.style.max_lines = Some(max_lines);
        self
    }

    pub fn text_align(mut self, text_align: TextAlign) -> Self {
        self.style.text_align = Some(text_align);
        self
    }
}

impl From<Text> for UiNode {
    fn from(text: Text) -> Self {
        let mut props = BTreeMap::new();
        props.insert("value".to_owned(), text.value);

        UiNode {
            kind: "text".to_owned(),
            props,
            style: text.style,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Media {
    source: UiValue,
    alt: Option<UiValue>,
    style: UiStyle,
}

impl Media {
    pub fn new(source: impl Into<UiValue>) -> Self {
        Self {
            source: source.into(),
            alt: None,
            style: UiStyle::default(),
        }
    }

    pub fn alt(mut self, alt: impl Into<UiValue>) -> Self {
        self.alt = Some(alt.into());
        self
    }

    pub fn fit(mut self, fit: ImageFit) -> Self {
        self.style.media_fit = Some(fit);
        self
    }

    pub fn shape(mut self, shape: MediaShape) -> Self {
        self.style.media_shape = Some(shape);
        self
    }

    pub fn aspect_ratio(mut self, ratio: impl Into<UiValue>) -> Self {
        self.style.aspect_ratio = Some(ratio.into());
        self
    }
}

impl From<Media> for UiNode {
    fn from(media: Media) -> Self {
        let mut props = BTreeMap::new();
        props.insert("source".to_owned(), media.source);
        insert_opt(&mut props, "alt", media.alt);

        UiNode {
            kind: "media".to_owned(),
            props,
            style: media.style,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Icon {
    name: UiValue,
    style: UiStyle,
}

impl Icon {
    pub fn new(name: impl Into<UiValue>) -> Self {
        Self {
            name: name.into(),
            style: UiStyle::default(),
        }
    }

    pub fn size(mut self, size: impl Into<UiValue>) -> Self {
        let size = size.into();
        self.style.width = Some(size.clone());
        self.style.height = Some(size);
        self
    }
}

impl From<Icon> for UiNode {
    fn from(icon: Icon) -> Self {
        let mut props = BTreeMap::new();
        props.insert("name".to_owned(), icon.name);

        UiNode {
            kind: "icon".to_owned(),
            props,
            style: icon.style,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Button {
    label: UiValue,
    variant: Option<ButtonVariant>,
    style: UiStyle,
    on_tap: Option<UiAction>,
}

impl Button {
    pub fn new(label: impl Into<UiValue>) -> Self {
        Self {
            label: label.into(),
            variant: None,
            style: UiStyle::default(),
            on_tap: None,
        }
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = Some(variant);
        self
    }

    pub fn on_tap(mut self, action: UiAction) -> Self {
        self.on_tap = Some(action);
        self
    }
}

impl From<Button> for UiNode {
    fn from(button: Button) -> Self {
        let mut props = BTreeMap::new();
        props.insert("label".to_owned(), button.label);
        insert_opt(&mut props, "variant", button.variant);

        UiNode {
            kind: "button".to_owned(),
            props,
            style: button.style,
            on: on_map("tap", button.on_tap),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Spacer {
    style: UiStyle,
}

impl Spacer {
    pub fn new() -> Self {
        Self {
            style: UiStyle::new().flex(1.0),
        }
    }
}

impl From<Spacer> for UiNode {
    fn from(spacer: Spacer) -> Self {
        UiNode {
            kind: "spacer".to_owned(),
            style: spacer.style,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Divider {
    style: UiStyle,
}

impl Divider {
    pub fn new() -> Self {
        Self::default()
    }
}

impl From<Divider> for UiNode {
    fn from(divider: Divider) -> Self {
        UiNode {
            kind: "divider".to_owned(),
            style: divider.style,
            ..Default::default()
        }
    }
}
