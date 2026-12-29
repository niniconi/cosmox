use std::collections::BTreeMap;

use crate::{
    authoring::{ImageFit, TextAlign, TextStyle},
    protocol::{UiAction, UiNode, UiValue},
};

use super::{insert_opt, on_map};

#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    value: UiValue,
    style: Option<TextStyle>,
    max_lines: Option<u32>,
    text_align: Option<TextAlign>,
}

impl Text {
    pub fn new(value: impl Into<UiValue>) -> Self {
        Self {
            value: value.into(),
            style: None,
            max_lines: None,
            text_align: None,
        }
    }

    pub fn style(mut self, style: TextStyle) -> Self {
        self.style = Some(style);
        self
    }

    pub fn max_lines(mut self, max_lines: u32) -> Self {
        self.max_lines = Some(max_lines);
        self
    }

    pub fn text_align(mut self, text_align: TextAlign) -> Self {
        self.text_align = Some(text_align);
        self
    }
}

impl From<Text> for UiNode {
    fn from(text: Text) -> Self {
        let mut props = BTreeMap::new();
        props.insert("value".to_owned(), text.value);
        insert_opt(&mut props, "style", text.style);
        insert_opt(&mut props, "max_lines", text.max_lines);
        insert_opt(&mut props, "text_align", text.text_align);

        UiNode {
            id: None,
            kind: "text".to_owned(),
            props,
            children: Vec::new(),
            template: None,
            on: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Markdown {
    value: UiValue,
}

impl Markdown {
    pub fn new(value: impl Into<UiValue>) -> Self {
        Self {
            value: value.into(),
        }
    }
}

impl From<Markdown> for UiNode {
    fn from(markdown: Markdown) -> Self {
        let mut props = BTreeMap::new();
        props.insert("value".to_owned(), markdown.value);

        UiNode {
            id: None,
            kind: "markdown".to_owned(),
            props,
            children: Vec::new(),
            template: None,
            on: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Badge {
    value: UiValue,
}

impl Badge {
    pub fn new(value: impl Into<UiValue>) -> Self {
        Self {
            value: value.into(),
        }
    }
}

impl From<Badge> for UiNode {
    fn from(badge: Badge) -> Self {
        let mut props = BTreeMap::new();
        props.insert("value".to_owned(), badge.value);

        UiNode {
            id: None,
            kind: "badge".to_owned(),
            props,
            children: Vec::new(),
            template: None,
            on: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    source: UiValue,
    width: Option<f64>,
    height: Option<f64>,
    fit: Option<ImageFit>,
}

impl Image {
    pub fn new(source: impl Into<UiValue>) -> Self {
        Self {
            source: source.into(),
            width: None,
            height: None,
            fit: None,
        }
    }

    pub fn width(mut self, width: f64) -> Self {
        self.width = Some(width);
        self
    }

    pub fn height(mut self, height: f64) -> Self {
        self.height = Some(height);
        self
    }

    pub fn fit(mut self, fit: ImageFit) -> Self {
        self.fit = Some(fit);
        self
    }
}

impl From<Image> for UiNode {
    fn from(image: Image) -> Self {
        let mut props = BTreeMap::new();
        props.insert("source".to_owned(), image.source);
        insert_opt(&mut props, "width", image.width);
        insert_opt(&mut props, "height", image.height);
        insert_opt(&mut props, "fit", image.fit);

        UiNode {
            id: None,
            kind: "image".to_owned(),
            props,
            children: Vec::new(),
            template: None,
            on: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    title: UiValue,
    subtitle: Option<UiValue>,
    cover: Option<UiValue>,
    cover_height: Option<f64>,
    on_tap: Option<UiAction>,
}

impl Card {
    pub fn new(title: impl Into<UiValue>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            cover: None,
            cover_height: None,
            on_tap: None,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<UiValue>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn cover(mut self, cover: impl Into<UiValue>) -> Self {
        self.cover = Some(cover.into());
        self
    }

    pub fn cover_height(mut self, cover_height: f64) -> Self {
        self.cover_height = Some(cover_height);
        self
    }

    pub fn on_tap(mut self, action: UiAction) -> Self {
        self.on_tap = Some(action);
        self
    }
}

impl From<Card> for UiNode {
    fn from(card: Card) -> Self {
        let mut props = BTreeMap::new();
        props.insert("title".to_owned(), card.title);
        insert_opt(&mut props, "subtitle", card.subtitle);
        insert_opt(&mut props, "cover", card.cover);
        insert_opt(&mut props, "cover_height", card.cover_height);

        UiNode {
            id: None,
            kind: "card".to_owned(),
            props,
            children: Vec::new(),
            template: None,
            on: on_map("tap", card.on_tap),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListTile {
    title: UiValue,
    subtitle: Option<UiValue>,
    leading: Option<UiValue>,
    trailing: Option<UiValue>,
    on_tap: Option<UiAction>,
}

impl ListTile {
    pub fn new(title: impl Into<UiValue>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            leading: None,
            trailing: None,
            on_tap: None,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<UiValue>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn leading(mut self, leading: impl Into<UiValue>) -> Self {
        self.leading = Some(leading.into());
        self
    }

    pub fn trailing(mut self, trailing: impl Into<UiValue>) -> Self {
        self.trailing = Some(trailing.into());
        self
    }

    pub fn on_tap(mut self, action: UiAction) -> Self {
        self.on_tap = Some(action);
        self
    }
}

impl From<ListTile> for UiNode {
    fn from(tile: ListTile) -> Self {
        let mut props = BTreeMap::new();
        props.insert("title".to_owned(), tile.title);
        insert_opt(&mut props, "subtitle", tile.subtitle);
        insert_opt(&mut props, "leading", tile.leading);
        insert_opt(&mut props, "trailing", tile.trailing);

        UiNode {
            id: None,
            kind: "list_tile".to_owned(),
            props,
            children: Vec::new(),
            template: None,
            on: on_map("tap", tile.on_tap),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyValue {
    label: UiValue,
    value: UiValue,
}

impl KeyValue {
    pub fn new(label: impl Into<UiValue>, value: impl Into<UiValue>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
        }
    }
}

impl From<KeyValue> for UiNode {
    fn from(pair: KeyValue) -> Self {
        let mut props = BTreeMap::new();
        props.insert("label".to_owned(), pair.label);
        props.insert("value".to_owned(), pair.value);

        UiNode {
            id: None,
            kind: "key_value".to_owned(),
            props,
            children: Vec::new(),
            template: None,
            on: BTreeMap::new(),
        }
    }
}
