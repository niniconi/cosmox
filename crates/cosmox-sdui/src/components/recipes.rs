use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

use crate::{
    protocol::{UiAction, UiNode, UiValue},
    style::{ButtonVariant, Direction, Typography, UiStyle},
};

use super::{
    Styled,
    primitives::{Media, Text},
    slot,
};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PageHeader {
    slots: BTreeMap<String, Vec<UiNode>>,
    style: UiStyle,
}

impl PageHeader {
    pub fn new(title: impl Into<UiValue>) -> Self {
        let mut header = Self::default();
        slot(
            &mut header.slots,
            "title",
            Text::new(title).role(Typography::Headline),
        );
        header
    }

    pub fn media(mut self, media: impl Into<UiValue>) -> Self {
        slot(&mut self.slots, "media", Media::new(media));
        self
    }

    pub fn subtitle(mut self, subtitle: impl Into<UiValue>) -> Self {
        slot(
            &mut self.slots,
            "subtitle",
            Text::new(subtitle)
                .role(Typography::Body)
                .style(UiStyle::new().color("on_surface_variant")),
        );
        self
    }

    pub fn badge(mut self, badge: impl Into<UiValue>) -> Self {
        slot(&mut self.slots, "badges", Badge::new(badge).tone("warning"));
        self
    }

    pub fn action(mut self, action: impl Into<UiNode>) -> Self {
        slot(&mut self.slots, "actions", action);
        self
    }

    pub fn slot_node(mut self, name: &str, node: impl Into<UiNode>) -> Self {
        self.slots.insert(name.to_owned(), vec![node.into()]);
        self
    }
}

impl From<PageHeader> for UiNode {
    fn from(header: PageHeader) -> Self {
        UiNode {
            kind: "page_header".to_owned(),
            slots: header.slots,
            style: header.style,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tabs {
    labels: UiValue,
    placement: Option<UiValue>,
    style: UiStyle,
    children: Vec<UiNode>,
}

impl Tabs {
    pub fn new(labels: impl Into<UiValue>) -> Self {
        Self {
            labels: labels.into(),
            placement: None,
            style: UiStyle::default(),
            children: Vec::new(),
        }
    }

    pub fn from_labels<I, L>(labels: I) -> Self
    where
        I: IntoIterator<Item = L>,
        L: Into<UiValue>,
    {
        let values = labels
            .into_iter()
            .map(|label| label.into().to_json_value())
            .collect();
        Self::new(UiValue::Literal(JsonValue::Array(values)))
    }

    pub fn placement(mut self, placement: impl Into<UiValue>) -> Self {
        self.placement = Some(placement.into());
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

impl From<Tabs> for UiNode {
    fn from(tabs: Tabs) -> Self {
        let mut props = BTreeMap::new();
        props.insert("labels".to_owned(), tabs.labels);
        if let Some(placement) = tabs.placement {
            props.insert("placement".to_owned(), placement);
        }

        UiNode {
            kind: "tabs".to_owned(),
            props,
            style: tabs.style,
            children: tabs.children,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Section {
    title: Option<UiValue>,
    subtitle: Option<UiValue>,
    icon: Option<UiValue>,
    collapsible: Option<bool>,
    default_expanded: Option<bool>,
    style: UiStyle,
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

    pub fn icon(mut self, icon: impl Into<UiValue>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn collapsible(mut self, collapsible: bool) -> Self {
        self.collapsible = Some(collapsible);
        self
    }

    pub fn default_expanded(mut self, expanded: bool) -> Self {
        self.default_expanded = Some(expanded);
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
        if let Some(title) = section.title {
            props.insert("title".to_owned(), title);
        }
        if let Some(subtitle) = section.subtitle {
            props.insert("subtitle".to_owned(), subtitle);
        }
        if let Some(icon) = section.icon {
            props.insert("icon".to_owned(), icon);
        }
        if let Some(collapsible) = section.collapsible {
            props.insert("collapsible".to_owned(), UiValue::from(collapsible));
        }
        if let Some(expanded) = section.default_expanded {
            props.insert("default_expanded".to_owned(), UiValue::from(expanded));
        }

        UiNode {
            kind: "section".to_owned(),
            props,
            style: section.style,
            children: section.children,
            on: super::on_map("tap", section.on_tap),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollectionLayout {
    List,
    Grid,
    Wrap,
}

impl CollectionLayout {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Grid => "grid",
            Self::Wrap => "wrap",
        }
    }
}

impl From<CollectionLayout> for UiValue {
    fn from(value: CollectionLayout) -> Self {
        UiValue::Literal(JsonValue::String(value.as_str().to_owned()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollectionVariant {
    Row,
    Card,
    Avatar,
    Badge,
}

impl CollectionVariant {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Row => "row",
            Self::Card => "card",
            Self::Avatar => "avatar",
            Self::Badge => "badge",
        }
    }
}

impl From<CollectionVariant> for UiValue {
    fn from(value: CollectionVariant) -> Self {
        UiValue::Literal(JsonValue::String(value.as_str().to_owned()))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Collection {
    items: UiValue,
    filter: BTreeMap<String, UiValue>,
    sort: Option<UiValue>,
    limit: Option<u32>,
    layout: Option<CollectionLayout>,
    variant: Option<CollectionVariant>,
    columns: Option<UiValue>,
    empty_text: Option<UiValue>,
    style: UiStyle,
    template: Option<UiNode>,
}

impl Collection {
    pub fn new(items: impl Into<UiValue>) -> Self {
        Self {
            items: items.into(),
            filter: BTreeMap::new(),
            sort: None,
            limit: None,
            layout: None,
            variant: None,
            columns: None,
            empty_text: None,
            style: UiStyle::default(),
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

    pub fn layout(mut self, layout: CollectionLayout) -> Self {
        self.layout = Some(layout);
        self
    }

    pub fn variant(mut self, variant: CollectionVariant) -> Self {
        self.variant = Some(variant);
        self
    }

    pub fn columns(mut self, columns: impl Into<UiValue>) -> Self {
        self.columns = Some(columns.into());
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

impl From<Collection> for UiNode {
    fn from(collection: Collection) -> Self {
        let mut props = BTreeMap::new();
        props.insert("items".to_owned(), collection.items);
        if !collection.filter.is_empty() {
            let mut filter = serde_json::Map::new();
            for (key, value) in collection.filter {
                filter.insert(key, value.to_json_value());
            }
            props.insert(
                "filter".to_owned(),
                UiValue::Literal(JsonValue::Object(filter)),
            );
        }
        if let Some(sort) = collection.sort {
            props.insert("sort".to_owned(), sort);
        }
        if let Some(limit) = collection.limit {
            props.insert("limit".to_owned(), UiValue::from(limit));
        }
        if let Some(layout) = collection.layout {
            props.insert("layout".to_owned(), layout.into());
        }
        if let Some(variant) = collection.variant {
            props.insert("variant".to_owned(), variant.into());
        }
        if let Some(columns) = collection.columns {
            props.insert("columns".to_owned(), columns);
        }
        if let Some(empty_text) = collection.empty_text {
            props.insert("empty_text".to_owned(), empty_text);
        }

        UiNode {
            kind: "collection".to_owned(),
            props,
            style: collection.style,
            template: collection.template.map(Box::new),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    title: Option<UiValue>,
    subtitle: Option<UiValue>,
    media: Option<UiValue>,
    icon: Option<UiValue>,
    trailing: Option<UiValue>,
    variant: Option<CollectionVariant>,
    style: UiStyle,
    on_tap: Option<UiAction>,
    children: Vec<UiNode>,
}

impl Item {
    pub fn new(title: impl Into<UiValue>) -> Self {
        Self {
            title: Some(title.into()),
            subtitle: None,
            media: None,
            icon: None,
            trailing: None,
            variant: None,
            style: UiStyle::default(),
            on_tap: None,
            children: Vec::new(),
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<UiValue>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn media(mut self, media: impl Into<UiValue>) -> Self {
        self.media = Some(media.into());
        self
    }

    pub fn icon(mut self, icon: impl Into<UiValue>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn trailing(mut self, trailing: impl Into<UiValue>) -> Self {
        self.trailing = Some(trailing.into());
        self
    }

    pub fn variant(mut self, variant: CollectionVariant) -> Self {
        self.variant = Some(variant);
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

impl From<Item> for UiNode {
    fn from(item: Item) -> Self {
        let mut props = BTreeMap::new();
        if let Some(title) = item.title {
            props.insert("title".to_owned(), title);
        }
        if let Some(subtitle) = item.subtitle {
            props.insert("subtitle".to_owned(), subtitle);
        }
        if let Some(media) = item.media {
            props.insert("media".to_owned(), media);
        }
        if let Some(icon) = item.icon {
            props.insert("icon".to_owned(), icon);
        }
        if let Some(trailing) = item.trailing {
            props.insert("trailing".to_owned(), trailing);
        }
        if let Some(variant) = item.variant {
            props.insert("variant".to_owned(), variant.into());
        }

        UiNode {
            kind: "item".to_owned(),
            props,
            style: item.style,
            children: item.children,
            on: super::on_map("tap", item.on_tap),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DefinitionList {
    items: UiValue,
    style: UiStyle,
}

impl DefinitionList {
    pub fn new(items: impl Into<UiValue>) -> Self {
        Self {
            items: items.into(),
            style: UiStyle::default(),
        }
    }
}

impl From<DefinitionList> for UiNode {
    fn from(list: DefinitionList) -> Self {
        let mut props = BTreeMap::new();
        props.insert("items".to_owned(), list.items);

        UiNode {
            kind: "definition_list".to_owned(),
            props,
            style: list.style,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Badge {
    label: UiValue,
    tone: Option<UiValue>,
    style: UiStyle,
}

impl Badge {
    pub fn new(label: impl Into<UiValue>) -> Self {
        Self {
            label: label.into(),
            tone: None,
            style: UiStyle::default(),
        }
    }

    pub fn tone(mut self, tone: impl Into<UiValue>) -> Self {
        self.tone = Some(tone.into());
        self
    }
}

impl From<Badge> for UiNode {
    fn from(badge: Badge) -> Self {
        let mut props = BTreeMap::new();
        props.insert("label".to_owned(), badge.label);
        if let Some(tone) = badge.tone {
            props.insert("tone".to_owned(), tone);
        }

        UiNode {
            kind: "badge".to_owned(),
            props,
            style: badge.style,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    label: UiValue,
    icon: Option<UiValue>,
    variant: Option<ButtonVariant>,
    style: UiStyle,
    on_tap: Option<UiAction>,
}

impl Action {
    pub fn new(label: impl Into<UiValue>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            variant: None,
            style: UiStyle::default(),
            on_tap: None,
        }
    }

    pub fn icon(mut self, icon: impl Into<UiValue>) -> Self {
        self.icon = Some(icon.into());
        self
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

impl From<Action> for UiNode {
    fn from(action: Action) -> Self {
        let mut props = BTreeMap::new();
        props.insert("label".to_owned(), action.label);
        if let Some(icon) = action.icon {
            props.insert("icon".to_owned(), icon);
        }
        if let Some(variant) = action.variant {
            props.insert("variant".to_owned(), variant.into());
        }

        UiNode {
            kind: "action".to_owned(),
            props,
            style: action.style,
            on: super::on_map("tap", action.on_tap),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlphabetIndex {
    letters: UiValue,
    direction: Option<Direction>,
    style: UiStyle,
    on_tap: Option<UiAction>,
}

impl AlphabetIndex {
    pub fn new<I, L>(letters: I) -> Self
    where
        I: IntoIterator<Item = L>,
        L: Into<UiValue>,
    {
        let values = letters
            .into_iter()
            .map(|letter| letter.into().to_json_value())
            .collect();
        Self {
            letters: UiValue::Literal(JsonValue::Array(values)),
            direction: None,
            style: UiStyle::default(),
            on_tap: None,
        }
    }

    pub fn from_value(letters: impl Into<UiValue>) -> Self {
        Self {
            letters: letters.into(),
            direction: None,
            style: UiStyle::default(),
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
        if let Some(direction) = index.direction {
            props.insert("direction".to_owned(), direction.into());
        }

        UiNode {
            kind: "alphabet_index".to_owned(),
            props,
            style: index.style,
            on: super::on_map("tap", index.on_tap),
            ..Default::default()
        }
    }
}
