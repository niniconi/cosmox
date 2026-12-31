use cosmox_sdui::prelude::*;
use serde_json::json;

#[test]
fn generic_document_roundtrips() {
    let document = UiDocument::v1(
        Collection::new(bind("/context/resources")).template(
            Item::new(bind("/item/name"))
                .media(bind("/item/cover"))
                .on_tap(open_resource(bind("/item/rid"))),
        ),
    );

    let value = serde_json::to_value(&document).unwrap();
    assert_eq!(value["root"]["type"], "collection");
    assert_eq!(
        value["root"]["props"]["items"],
        json!({ "$bind": "/context/resources" })
    );
    assert_eq!(value["root"]["template"]["type"], "item");
    assert_eq!(
        value["root"]["template"]["on"]["tap"],
        json!({ "action": "open_resource", "rid": { "$bind": "/item/rid" } })
    );
    let decoded: UiDocument = serde_json::from_value(value).unwrap();
    assert_eq!(decoded, document);
}

#[test]
fn style_and_slots_roundtrip() {
    let document = UiDocument::v1(
        PageHeader::new(bind("/context/title"))
            .media(bind("/context/cover"))
            .subtitle(bind("/context/subtitle"))
            .badge(bind("/context/rating"))
            .style(UiStyle::new().height(320.0).blur(60.0)),
    );

    let value = serde_json::to_value(&document).unwrap();
    assert_eq!(value["root"]["type"], "page_header");
    assert_eq!(value["root"]["style"]["height"], 320.0);
    assert_eq!(value["root"]["style"]["blur"], 60.0);
    assert_eq!(value["root"]["slots"]["title"][0]["type"], "text");
    let decoded: UiDocument = serde_json::from_value(value).unwrap();
    assert_eq!(decoded, document);
}

#[test]
fn literal_binding_shape_roundtrips() {
    let value = UiValue::literal(json!({ "$bind": "literal" }));
    let json = serde_json::to_value(&value).unwrap();
    assert_eq!(json, json!({ "$literal": { "$bind": "literal" } }));
    let decoded: UiValue = serde_json::from_value(json).unwrap();
    assert_eq!(decoded, value);
}

#[test]
fn refresh_action_is_internally_tagged() {
    let action: UiAction = serde_json::from_value(json!({ "action": "refresh" })).unwrap();
    assert_eq!(action, UiAction::Refresh);
    assert_eq!(
        serde_json::to_value(UiAction::Refresh).unwrap(),
        json!({ "action": "refresh" })
    );
}

#[test]
fn library_view_slots_are_declared() {
    assert!(validate_slot("library.view.header"));
    assert!(validate_slot("library.view.content"));
    assert!(!validate_slot("library.view.unknown"));
    assert_eq!(library_view_slot_ids().count(), 4);
}

#[test]
fn resource_detail_slots_are_declared() {
    assert!(validate_slot("resource.detail.header"));
    assert!(validate_slot("resource.detail.content"));
    assert!(!validate_slot("resource.detail.unknown"));
    assert_eq!(resource_detail_slot_ids().count(), 2);
    assert_eq!(all_slots().count(), 6);
}

#[test]
fn invalid_binding_is_rejected() {
    let document = UiDocument::v1(Text::new(bind("/secret/token")));
    let errors = validate_document(&document).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("/context"))
    );
}
