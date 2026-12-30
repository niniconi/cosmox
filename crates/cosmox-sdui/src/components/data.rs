use std::collections::BTreeMap;

use serde_json::Value as JsonValue;

use crate::{
    authoring::{ButtonVariant, Direction},
    protocol::{UiAction, UiNode, UiValue},
};

use super::{insert_opt, on_map};

#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    items: UiValue,
    filter: BTreeMap<String, UiValue>,
    sort: Option<UiValue>,
    limit: Option<u32>,
    max_cross_axis_extent: Option<f64>,
    main_axis_extent: Option<f64>,
    cross_axis_spacing: Option<f64>,
    main_axis_spacing: Option<f64>,
    padding: Option<UiValue>,
    empty_text: Option<UiValue>,
    template: Option<UiNode>,
}

impl Grid {
    pub fn new(items: impl Into<UiValue>) -> Self {
        Self {
            items: items.into(),
            filter: BTreeMap::new(),
            sort: None,
            limit: None,
            max_cross_axis_extent: None,
            main_axis_extent: None,
            cross_axis_spacing: None,
            main_axis_spacing: None,
            padding: None,
            empty_text: None,
            template: None,
        }
    }

    pub fn filter(mut self, key: impl Into<String>, value: impl Into<UiValue>) -> Self {
        self.filter.insert(key.into(), value.into());
        self
    }

    pub fn sort(mut self, sort: impl Into<UiValue>) -> Self {
        self.sort = Some(sort.into());
        self
    }

    pub fn limit(mut self, limit: u32) -> Self {
        self.limit = Some(limit);
        self
    }

    pub fn max_cross_axis_extent(mut self, extent: f64) -> Self {
        self.max_cross_axis_extent = Some(extent);
        self
    }

    pub fn main_axis_extent(mut self, extent: f64) -> Self {
        self.main_axis_extent = Some(extent);
        self
    }

    pub fn cross_axis_spacing(mut self, spacing: f64) -> Self {
        self.cross_axis_spacing = Some(spacing);
        self
    }

    pub fn main_axis_spacing(mut self, spacing: f64) -> Self {
        self.main_axis_spacing = Some(spacing);
        self
    }

    pub fn padding(mut self, padding: impl Into<UiValue>) -> Self {
        self.padding = Some(padding.into());
        self
    }

    pub fn empty_text(mut self, empty_text: impl Into<UiValue>) -> Self {
        self.empty_text = Some(empty_text.into());
        self
    }

    pub fn template(mut self, template: impl Into<UiNode>) -> Self {
        self.template = Some(template.into());
        self
    }
}

impl From<Grid> for UiNode {
    fn from(grid: Grid) -> Self {
        let mut props = BTreeMap::new();
        props.insert("items".to_owned(), grid.items);
        if !grid.filter.is_empty() {
            let mut filter = serde_json::Map::new();
            for (key, value) in grid.filter {
                filter.insert(key, value.to_json_value());
            }
            props.insert(
                "filter".to_owned(),
                UiValue::Literal(JsonValue::Object(filter)),
            );
        }
        insert_opt(&mut props, "sort", grid.sort);
        insert_opt(&mut props, "limit", grid.limit);
        insert_opt(
            &mut props,
            "max_cross_axis_extent",
            grid.max_cross_axis_extent,
        );
        insert_opt(&mut props, "main_axis_extent", grid.main_axis_extent);
        insert_opt(&mut props, "cross_axis_spacing", grid.cross_axis_spacing);
        insert_opt(&mut props, "main_axis_spacing", grid.main_axis_spacing);
        insert_opt(&mut props, "padding", grid.padding);
        insert_opt(&mut props, "empty_text", grid.empty_text);

        UiNode {
            id: None,
            kind: "grid".to_owned(),
            props,
            children: Vec::new(),
            template: grid.template.map(Box::new),
            on: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct List {
    items: UiValue,
    filter: BTreeMap<String, UiValue>,
    sort: Option<UiValue>,
    limit: Option<u32>,
    spacing: Option<UiValue>,
    padding: Option<UiValue>,
    empty_text: Option<UiValue>,
    template: Option<UiNode>,
}

impl List {
    pub fn new(items: impl Into<UiValue>) -> Self {
        Self {
            items: items.into(),
            filter: BTreeMap::new(),
            sort: None,
            limit: None,
            spacing: None,
            padding: None,
            empty_text: None,
            template: None,
        }
    }

    pub fn filter(mut self, key: impl Into<String>, value: impl Into<UiValue>) -> Self {
        self.filter.insert(key.into(), value.into());
        self
    }

    pub fn sort(mut self, sort: impl Into<UiValue>) -> Self {
        self.sort = Some(sort.into());
        self
    }

    pub fn limit(mut self, limit: u32) -> Self {
        self.limit = Some(limit);
        self
    }

    pub fn spacing(mut self, spacing: impl Into<UiValue>) -> Self {
        self.spacing = Some(spacing.into());
        self
    }

    pub fn padding(mut self, padding: impl Into<UiValue>) -> Self {
        self.padding = Some(padding.into());
        self
    }

    pub fn empty_text(mut self, empty_text: impl Into<UiValue>) -> Self {
        self.empty_text = Some(empty_text.into());
        self
    }

    pub fn template(mut self, template: impl Into<UiNode>) -> Self {
        self.template = Some(template.into());
        self
    }
}

impl From<List> for UiNode {
    fn from(list: List) -> Self {
        let mut props = BTreeMap::new();
        props.insert("items".to_owned(), list.items);
        if !list.filter.is_empty() {
            let mut filter = serde_json::Map::new();
            for (key, value) in list.filter {
                filter.insert(key, value.to_json_value());
            }
            props.insert(
                "filter".to_owned(),
                UiValue::Literal(JsonValue::Object(filter)),
            );
        }
        insert_opt(&mut props, "sort", list.sort);
        insert_opt(&mut props, "limit", list.limit);
        insert_opt(&mut props, "spacing", list.spacing);
        insert_opt(&mut props, "padding", list.padding);
        insert_opt(&mut props, "empty_text", list.empty_text);

        UiNode {
            id: None,
            kind: "list".to_owned(),
            props,
            children: Vec::new(),
            template: list.template.map(Box::new),
            on: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pagination {
    current: UiValue,
    total: Option<UiValue>,
    on_change: Option<UiAction>,
}

impl Pagination {
    pub fn new(current: impl Into<UiValue>) -> Self {
        Self {
            current: current.into(),
            total: None,
            on_change: None,
        }
    }

    pub fn total(mut self, total: impl Into<UiValue>) -> Self {
        self.total = Some(total.into());
        self
    }

    pub fn on_change(mut self, action: UiAction) -> Self {
        self.on_change = Some(action);
        self
    }
}

impl From<Pagination> for UiNode {
    fn from(pagination: Pagination) -> Self {
        let mut props = BTreeMap::new();
        props.insert("current".to_owned(), pagination.current);
        insert_opt(&mut props, "total", pagination.total);

        UiNode {
            id: None,
            kind: "pagination".to_owned(),
            props,
            children: Vec::new(),
            template: None,
            on: on_map("change", pagination.on_change),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlphabetIndex {
    letters: UiValue,
    direction: Option<Direction>,
    on_tap: Option<UiAction>,
}

impl AlphabetIndex {
    pub fn new<I, S>(letters: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self::from_value(UiValue::Literal(JsonValue::Array(
            letters
                .into_iter()
                .map(|letter| JsonValue::String(letter.into()))
                .collect(),
        )))
    }

    pub fn from_value(letters: impl Into<UiValue>) -> Self {
        Self {
            letters: letters.into(),
            direction: None,
            on_tap: None,
        }
    }

    pub fn direction(mut self, direction: Direction) -> Self {
        self.direction = Some(direction);
        self
    }

    pub fn on_tap(mut self, action: UiAction) -> Self {
        self.on_tap = Some(action);
        self
    }
}

impl From<AlphabetIndex> for UiNode {
    fn from(index: AlphabetIndex) -> Self {
        let mut props = BTreeMap::new();
        props.insert("letters".to_owned(), index.letters);
        insert_opt(&mut props, "direction", index.direction);

        UiNode {
            id: None,
            kind: "alphabet_index".to_owned(),
            props,
            children: Vec::new(),
            template: None,
            on: on_map("tap", index.on_tap),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Button {
    label: UiValue,
    variant: Option<ButtonVariant>,
    on_tap: Option<UiAction>,
}

impl Button {
    pub fn new(label: impl Into<UiValue>) -> Self {
        Self {
            label: label.into(),
            variant: None,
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
            id: None,
            kind: "button".to_owned(),
            props,
            children: Vec::new(),
            template: None,
            on: on_map("tap", button.on_tap),
        }
    }
}
