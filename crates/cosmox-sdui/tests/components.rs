use std::collections::BTreeSet;

use cosmox_sdui::prelude::*;
use serde_json::json;

#[test]
fn typed_builder_builds_library_view() {
    let document = UiDocument::v1(
        Stack::new()
            .child(
                Column::new()
                    .spacing(12.0)
                    .padding(EdgeInsets::ltrb(0.0, 0.0, 40.0, 0.0))
                    .child(
                        Grid::new(bind("/context/all_resources"))
                            .filter("level", 1)
                            .padding(0.0)
                            .max_cross_axis_extent(180.0)
                            .main_axis_extent(290.0)
                            .cross_axis_spacing(12.0)
                            .main_axis_spacing(16.0)
                            .empty_text(bind("/context/labels.empty"))
                            .template(
                                Card::new(bind("/item/name"))
                                    .subtitle(bind("/item/description"))
                                    .cover(bind("/item/cover"))
                                    .cover_height(190.0)
                                    .on_tap(open_resource(bind("/item/rid"))),
                            ),
                    ),
            )
            .child(AlphabetIndex::new(["#", "A", "B"]).direction(Direction::Vertical)),
    );

    let value = serde_json::to_value(&document).unwrap();
    assert_eq!(value["root"]["type"], "stack");
    assert_eq!(value["root"]["children"][0]["type"], "column");
    assert_eq!(value["root"]["children"][0]["props"]["spacing"], 12.0);
    assert_eq!(
        value["root"]["children"][0]["props"]["padding"],
        json!([0.0, 0.0, 40.0, 0.0])
    );

    let grid = &value["root"]["children"][0]["children"][0];
    assert_eq!(grid["type"], "grid");
    assert_eq!(grid["props"]["filter"], json!({ "level": 1 }));
    assert_eq!(grid["props"]["limit"], serde_json::Value::Null);
    assert_eq!(grid["template"]["type"], "card");
    assert_eq!(
        grid["template"]["on"]["tap"],
        json!({ "action": "open_resource", "rid": { "bind": "/item/rid" } })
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
    let card: UiNode = Card::new("Title").into();
    assert_eq!(card.props.len(), 1);
    assert!(!card.props.contains_key("subtitle"));
    assert!(!card.props.contains_key("cover"));
    assert!(card.on.is_empty());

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
        Stack::new()
            .child(Section::new().title("Section").child(Text::new("Text")))
            .child(Column::new().child(Row::new().child(Divider::new())))
            .child(
                Section::new()
                    .title("Clickable")
                    .child(Text::new("body"))
                    .on_tap(refresh()),
            )
            .child(
                Tabs::new(["One", "Two"])
                    .child(Text::new("one"))
                    .child(Text::new("two")),
            )
            .child(Markdown::new("**markdown**"))
            .child(Badge::new("badge"))
            .child(Image::new(bind("/item/cover")).fit(ImageFit::Cover))
            .child(Card::new("card").on_tap(open_resource(1)))
            .child(Grid::new(bind("/context/all_resources")).template(Card::new("item")))
            .child(
                List::new(bind("/context/all_resources"))
                    .sort(literal(json!([
                        {
                            "path": "extend/rank",
                            "order": "asc",
                            "type": "number"
                        }
                    ])))
                    .template(ListTile::new("item")),
            )
            .child(Pagination::new(1).total(2).on_change(change_page(1)))
            .child(
                AlphabetIndex::new(["A"])
                    .direction(Direction::Horizontal)
                    .on_tap(invoke_command("filter", [("letter", "A")])),
            )
            .child(
                Button::new("button")
                    .variant(ButtonVariant::Tonal)
                    .on_tap(refresh()),
            )
            .child(KeyValue::new("key", "value")),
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
        Section::new().into(),
        Column::new().into(),
        Row::new().into(),
        Stack::new().into(),
        Tabs::new(["Tab"]).child(Text::new("content")).into(),
        Divider::new().into(),
        Text::new("text").into(),
        Markdown::new("markdown").into(),
        Badge::new("badge").into(),
        Image::new("source").into(),
        Card::new("title").into(),
        Grid::new(bind("/context/items")).into(),
        List::new(bind("/context/items")).into(),
        ListTile::new("title").into(),
        Pagination::new(1).into(),
        AlphabetIndex::new(["A"]).into(),
        Button::new("button").into(),
        KeyValue::new("label", "value").into(),
    ];

    let kinds: BTreeSet<&str> = nodes.iter().map(|node| node.kind.as_str()).collect();
    let known: BTreeSet<&str> = KNOWN_COMPONENTS.iter().copied().collect();
    assert_eq!(kinds, known);
}
