use cosmox_sdui::prelude::*;
use serde_json::json;

#[test]
fn generic_document_roundtrips() {
    let document = UiDocument::v1(UiNode {
        id: None,
        kind: "grid".to_owned(),
        props: [
            ("items".to_owned(), UiValue::bind("/context/resources")),
            ("padding".to_owned(), UiValue::literal(16.0)),
        ]
        .into_iter()
        .collect(),
        children: vec![],
        template: Some(Box::new(UiNode {
            id: None,
            kind: "card".to_owned(),
            props: [
                ("title".to_owned(), UiValue::bind("/item/name")),
                ("cover".to_owned(), UiValue::bind("/item/cover")),
            ]
            .into_iter()
            .collect(),
            children: vec![],
            template: None,
            on: [(
                "tap".to_owned(),
                UiAction::OpenResource {
                    rid: UiValue::bind("/item/rid"),
                },
            )]
            .into_iter()
            .collect(),
        })),
        on: Default::default(),
    });

    let value = serde_json::to_value(&document).unwrap();
    assert_eq!(value["root"]["type"], "grid");
    assert_eq!(
        value["root"]["props"]["items"],
        json!({ "bind": "/context/resources" })
    );
    assert_eq!(value["root"]["template"]["type"], "card");
    assert_eq!(
        value["root"]["template"]["on"]["tap"],
        json!({ "action": "open_resource", "rid": { "bind": "/item/rid" } })
    );
    let decoded: UiDocument = serde_json::from_value(value).unwrap();
    assert_eq!(decoded, document);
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
    let document = UiDocument::v1(UiNode {
        id: None,
        kind: "text".to_owned(),
        props: [("value".to_owned(), UiValue::bind("/secret/token"))]
            .into_iter()
            .collect(),
        children: vec![],
        template: None,
        on: Default::default(),
    });
    let errors = validate_document(&document).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("/context"))
    );
}
