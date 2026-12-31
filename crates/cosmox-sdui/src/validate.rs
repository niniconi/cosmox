use crate::protocol::{KNOWN_COMPONENTS, UiAction, UiDocument, UiNode, UiValue};
use crate::slots::all_slots;

const ALLOWED_TRIGGERS: &[&str] = &["tap", "change", "submit", "refresh"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    pub path: String,
    pub message: String,
}

/// Validate the generic protocol and the slot references in a contribution.
pub fn validate_document(document: &UiDocument) -> Result<(), Vec<ValidationError>> {
    let mut errors = Vec::new();
    if document.schema_version != crate::protocol::SCHEMA_VERSION {
        errors.push(ValidationError {
            path: "/schema_version".to_owned(),
            message: format!("unsupported schema version {}", document.schema_version),
        });
    }
    validate_node(&document.root, "/root", &mut errors);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

pub fn validate_slot(slot: &str) -> bool {
    all_slots().any(|definition| definition.id == slot)
}

fn validate_node(node: &UiNode, path: &str, errors: &mut Vec<ValidationError>) {
    if !KNOWN_COMPONENTS.contains(&node.kind.as_str()) {
        errors.push(ValidationError {
            path: path.to_owned(),
            message: format!("unknown component `{}`", node.kind),
        });
    }

    for (key, value) in &node.props {
        validate_value(value, &format!("{path}/props/{key}"), errors);
    }

    node.style.for_each_value(&mut |value| {
        validate_value(value, &format!("{path}/style"), errors);
    });

    if let Some(visible) = &node.visible {
        validate_value(visible, &format!("{path}/visible"), errors);
    }

    for (name, nodes) in &node.slots {
        for (index, child) in nodes.iter().enumerate() {
            validate_node(child, &format!("{path}/slots/{name}/{index}"), errors);
        }
    }

    for (trigger, action) in &node.on {
        if !ALLOWED_TRIGGERS.contains(&trigger.as_str()) {
            errors.push(ValidationError {
                path: path.to_owned(),
                message: format!("unsupported trigger `{trigger}`"),
            });
        }
        validate_action(action, &format!("{path}/on/{trigger}"), errors);
    }

    if let Some(template) = &node.template {
        validate_node(template, &format!("{path}/template"), errors);
    }

    for (index, child) in node.children.iter().enumerate() {
        validate_node(child, &format!("{path}/children/{index}"), errors);
    }
}

fn validate_value(value: &UiValue, path: &str, errors: &mut Vec<ValidationError>) {
    if let UiValue::Bind(pointer) = value
        && !(pointer == "/context"
            || pointer.starts_with("/context/")
            || pointer == "/item"
            || pointer.starts_with("/item/")
            || pointer == "/event"
            || pointer.starts_with("/event/"))
    {
        errors.push(ValidationError {
            path: path.to_owned(),
            message: format!("binding `{pointer}` must target /context, /item, or /event"),
        });
    }
}

fn validate_action(action: &UiAction, path: &str, errors: &mut Vec<ValidationError>) {
    match action {
        UiAction::OpenResource { rid } => validate_value(rid, &format!("{path}/rid"), errors),
        UiAction::ChangePage { page } => validate_value(page, &format!("{path}/page"), errors),
        UiAction::Refresh => {}
        UiAction::OpenExternalUrl { url } => validate_value(url, &format!("{path}/url"), errors),
        UiAction::InvokeCommand { command, args } => {
            if command.trim().is_empty() {
                errors.push(ValidationError {
                    path: path.to_owned(),
                    message: "command must not be empty".to_owned(),
                });
            }
            for (key, value) in args {
                validate_value(value, &format!("{path}/args/{key}"), errors);
            }
        }
    }
}
