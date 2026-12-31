use std::collections::BTreeSet;

use cosmox_sdui::prelude::*;
use serde_json::json;

#[test]
fn typed_builder_builds_library_view() {
    let document = UiDocument::v1(
        Stack::new()
            .child(
                Container::new()
                    .child(
                        Collection::new(bind("/context/all_resources"))
                            .filter("level", 1)
                            .layout(CollectionLayout::Grid)
                            .variant(CollectionVariant::Card)
                            .empty_text(bind("/context/labels.empty"))
                            .template(
                                Item::new(bind("/item/name"))
                                    .subtitle(bind("/item/description"))
                                    .media(bind("/item/cover"))
                                    .on_tap(open_resource(bind("/item/rid"))),
                            ),
                    )
                    .style(
                        UiStyle::new()
                            .padding(Insets::ltrb(0.0, 0.0, 40.0, 0.0))
                            .gap(12.0),
                    ),
            )
            .child(AlphabetIndex::new(["#", "A", "B"]).direction(Direction::Vertical)),
    );

    let value = serde_json::to_value(&document).unwrap();
    assert_eq!(value["root"]["type"], "stack");
    assert_eq!(value["root"]["children"][0]["type"], "box");
    assert_eq!(
        value["root"]["children"][0]["style"]["padding"],
        json!([0.0, 0.0, 40.0, 0.0])
    );

    let collection = &value["root"]["children"][0]["children"][0];
    assert_eq!(collection["type"], "collection");
    assert_eq!(collection["props"]["filter"], json!({ "level": 1 }));
    assert_eq!(collection["props"]["layout"], "grid");
    assert_eq!(collection["props"]["variant"], "card");
    assert_eq!(collection["template"]["type"], "item");
    assert_eq!(
        collection["template"]["on"]["tap"],
        json!({ "action": "open_resource", "rid": { "$bind": "/item/rid" } })
    );

    let index = &value["root"]["children"][1];
    assert_eq!(index["type"], "alphabet_index");
    assert_eq!(index["props"]["direction"], "vertical");
    assert_eq!(index["props"]["letters"], json!(["#", "A", "B"]));

    assert!(validate_document(&document).is_ok());
    let decoded: UiDocument = serde_json::from_value(value).unwrap();
    assert_eq!(decoded, document);
}

#[test]
fn optional_props_and_actions_are_omitted_when_unset() {
    let item: UiNode = Item::new("Title").into();
    assert_eq!(item.props.len(), 1);
    assert!(!item.props.contains_key("subtitle"));
    assert!(!item.props.contains_key("media"));
    assert!(item.on.is_empty());

    let button: UiNode = Button::new("Refresh")
        .variant(ButtonVariant::Tonal)
        .on_tap(refresh())
        .into();
    assert_eq!(button.props["variant"], UiValue::literal("tonal"));
    assert_eq!(button.on["tap"], UiAction::Refresh);
}

#[test]
fn all_typed_components_validate() {
    let document = UiDocument::v1(
        Container::new()
            .child(Text::new("Text").role(Typography::Body))
            .child(
                Flex::row()
                    .gap(12.0)
                    .align(Align::Center)
                    .child(Spacer::new())
                    .child(Divider::new()),
            )
            .child(Grid::new().columns(2).child(Text::new("grid")))
            .child(Stack::new().child(Text::new("stack")))
            .child(Scroll::new().child(Text::new("scroll")))
            .child(
                Text::new("text")
                    .role(Typography::Title)
                    .max_lines(2)
                    .text_align(TextAlign::Center),
            )
            .child(
                Media::new(bind("/item/cover"))
                    .alt("cover")
                    .fit(ImageFit::Cover)
                    .shape(MediaShape::Rectangle),
            )
            .child(Icon::new("play").size(24.0))
            .child(
                Button::new("button")
                    .variant(ButtonVariant::Tonal)
                    .on_tap(refresh()),
            )
            .child(
                PageHeader::new(bind("/context/title"))
                    .media(bind("/context/cover"))
                    .subtitle(bind("/context/subtitle"))
                    .badge(bind("/context/rating"))
                    .action(
                        Action::new("Play")
                            .icon("play")
                            .variant(ButtonVariant::Filled)
                            .on_tap(invoke_command("play_media", [("node_id", 1)])),
                    ),
            )
            .child(
                Tabs::from_labels(["One", "Two"])
                    .placement("header")
                    .child(Text::new("one"))
                    .child(Text::new("two")),
            )
            .child(
                Section::new()
                    .title("Section")
                    .collapsible(true)
                    .child(Text::new("body"))
                    .on_tap(refresh()),
            )
            .child(
                Collection::new(bind("/context/items"))
                    .filter("level", 1)
                    .sort(literal(json!([
                        {
                            "path": "rank",
                            "order": "asc",
                            "type": "number"
                        }
                    ])))
                    .limit(8)
                    .layout(CollectionLayout::Grid)
                    .variant(CollectionVariant::Card)
                    .columns(3)
                    .empty_text("empty")
                    .template(Item::new(bind("/item/name"))),
            )
            .child(
                Item::new("item")
                    .subtitle("subtitle")
                    .media(bind("/item/cover"))
                    .trailing("trailing")
                    .variant(CollectionVariant::Row)
                    .child(Text::new("extra"))
                    .on_tap(open_resource(1)),
            )
            .child(DefinitionList::new(literal(json!([
                { "label": "Rating", "value": "9" }
            ]))))
            .child(Badge::new("badge").tone("accent"))
            .child(
                Action::new("action")
                    .icon("play")
                    .variant(ButtonVariant::Outlined)
                    .on_tap(refresh()),
            )
            .child(
                AlphabetIndex::new(["A"])
                    .direction(Direction::Horizontal)
                    .on_tap(invoke_command("filter", [("letter", "A")])),
            ),
    );

    assert!(validate_document(&document).is_ok());
}

#[test]
fn alphabet_index_accepts_bound_letters() {
    let node: UiNode = AlphabetIndex::from_value(bind("/context/letters")).into();
    assert_eq!(node.props["letters"], UiValue::bind("/context/letters"));
}

#[test]
fn every_known_component_has_a_typed_builder() {
    let nodes: Vec<UiNode> = vec![
        Container::new().into(),
        Flex::row().into(),
        Grid::new().into(),
        Stack::new().into(),
        Scroll::new().into(),
        Text::new("text").into(),
        Media::new("source").into(),
        Icon::new("play").into(),
        Button::new("button").into(),
        Spacer::new().into(),
        Divider::new().into(),
        PageHeader::new("title").into(),
        Tabs::new("Tab").into(),
        Section::new().into(),
        Collection::new(bind("/context/items")).into(),
        Item::new("title").into(),
        DefinitionList::new(literal(json!([]))).into(),
        Badge::new("badge").into(),
        Action::new("action").into(),
        AlphabetIndex::new(["A"]).into(),
    ];

    let kinds: BTreeSet<&str> = nodes.iter().map(|node| node.kind.as_str()).collect();
    let known: BTreeSet<&str> = KNOWN_COMPONENTS.iter().copied().collect();
    assert_eq!(kinds, known);
}
