use std::collections::BTreeMap;

use serde_json::Value as JsonValue;

use crate::{
    authoring::{CrossAxisAlignment, MainAxisAlignment},
    protocol::{UiAction, UiNode, UiValue},
};

use super::{insert_opt, on_map};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Section {
    title: Option<UiValue>,
    subtitle: Option<UiValue>,
    spacing: Option<UiValue>,
    padding: Option<UiValue>,
    on_tap: Option<UiAction>,
    children: Vec<UiNode>,
}

impl Section {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn title(mut self, title: impl Into<UiValue>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn subtitle(mut self, subtitle: impl Into<UiValue>) -> Self {
        self.subtitle = Some(subtitle.into());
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

    pub fn on_tap(mut self, action: UiAction) -> Self {
        self.on_tap = Some(action);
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

impl From<Section> for UiNode {
    fn from(section: Section) -> Self {
        let mut props = BTreeMap::new();
        insert_opt(&mut props, "title", section.title);
        insert_opt(&mut props, "subtitle", section.subtitle);
        insert_opt(&mut props, "spacing", section.spacing);
        insert_opt(&mut props, "padding", section.padding);

        UiNode {
            id: None,
            kind: "section".to_owned(),
            props,
            children: section.children,
            template: None,
            on: on_map("tap", section.on_tap),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Column {
    spacing: Option<UiValue>,
    padding: Option<UiValue>,
    main_axis_alignment: Option<MainAxisAlignment>,
    cross_axis_alignment: Option<CrossAxisAlignment>,
    children: Vec<UiNode>,
}

impl Column {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn spacing(mut self, spacing: impl Into<UiValue>) -> Self {
        self.spacing = Some(spacing.into());
        self
    }

    pub fn padding(mut self, padding: impl Into<UiValue>) -> Self {
        self.padding = Some(padding.into());
        self
    }

    pub fn main_axis_alignment(mut self, alignment: MainAxisAlignment) -> Self {
        self.main_axis_alignment = Some(alignment);
        self
    }

    pub fn cross_axis_alignment(mut self, alignment: CrossAxisAlignment) -> Self {
        self.cross_axis_alignment = Some(alignment);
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

impl From<Column> for UiNode {
    fn from(column: Column) -> Self {
        let mut props = BTreeMap::new();
        insert_opt(&mut props, "spacing", column.spacing);
        insert_opt(&mut props, "padding", column.padding);
        insert_opt(
            &mut props,
            "main_axis_alignment",
            column.main_axis_alignment,
        );
        insert_opt(
            &mut props,
            "cross_axis_alignment",
            column.cross_axis_alignment,
        );

        UiNode {
            id: None,
            kind: "column".to_owned(),
            props,
            children: column.children,
            template: None,
            on: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Row {
    spacing: Option<UiValue>,
    padding: Option<UiValue>,
    main_axis_alignment: Option<MainAxisAlignment>,
    cross_axis_alignment: Option<CrossAxisAlignment>,
    children: Vec<UiNode>,
}

impl Row {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn spacing(mut self, spacing: impl Into<UiValue>) -> Self {
        self.spacing = Some(spacing.into());
        self
    }

    pub fn padding(mut self, padding: impl Into<UiValue>) -> Self {
        self.padding = Some(padding.into());
        self
    }

    pub fn main_axis_alignment(mut self, alignment: MainAxisAlignment) -> Self {
        self.main_axis_alignment = Some(alignment);
        self
    }

    pub fn cross_axis_alignment(mut self, alignment: CrossAxisAlignment) -> Self {
        self.cross_axis_alignment = Some(alignment);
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

impl From<Row> for UiNode {
    fn from(row: Row) -> Self {
        let mut props = BTreeMap::new();
        insert_opt(&mut props, "spacing", row.spacing);
        insert_opt(&mut props, "padding", row.padding);
        insert_opt(&mut props, "main_axis_alignment", row.main_axis_alignment);
        insert_opt(&mut props, "cross_axis_alignment", row.cross_axis_alignment);

        UiNode {
            id: None,
            kind: "row".to_owned(),
            props,
            children: row.children,
            template: None,
            on: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stack {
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
            id: None,
            kind: "stack".to_owned(),
            props: BTreeMap::new(),
            children: stack.children,
            template: None,
            on: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tabs {
    labels: Vec<UiValue>,
    children: Vec<UiNode>,
}

impl Tabs {
    pub fn new<I, L>(labels: I) -> Self
    where
        I: IntoIterator<Item = L>,
        L: Into<UiValue>,
    {
        Self {
            labels: labels.into_iter().map(Into::into).collect(),
            children: Vec::new(),
        }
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

impl From<Tabs> for UiNode {
    fn from(tabs: Tabs) -> Self {
        let labels = JsonValue::Array(tabs.labels.iter().map(UiValue::to_json_value).collect());
        let mut props = BTreeMap::new();
        props.insert("labels".to_owned(), UiValue::Literal(labels));

        UiNode {
            id: None,
            kind: "tabs".to_owned(),
            props,
            children: tabs.children,
            template: None,
            on: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Divider {
    padding: Option<UiValue>,
}

impl Divider {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn padding(mut self, padding: impl Into<UiValue>) -> Self {
        self.padding = Some(padding.into());
        self
    }
}

impl From<Divider> for UiNode {
    fn from(divider: Divider) -> Self {
        let mut props = BTreeMap::new();
        insert_opt(&mut props, "padding", divider.padding);

        UiNode {
            id: None,
            kind: "divider".to_owned(),
            props,
            children: Vec::new(),
            template: None,
            on: BTreeMap::new(),
        }
    }
}
