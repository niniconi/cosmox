use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer, ser::SerializeMap};
use serde_json::Value as JsonValue;

use crate::style::UiStyle;

/// Version of the generic SDUI document protocol.
pub const SCHEMA_VERSION: u32 = 1;

/// Components understood by the first generic renderer.
pub const KNOWN_COMPONENTS: &[&str] = &[
    "box",
    "flex",
    "grid",
    "stack",
    "scroll",
    "text",
    "media",
    "icon",
    "button",
    "spacer",
    "divider",
    "page_header",
    "tabs",
    "section",
    "collection",
    "item",
    "definition_list",
    "badge",
    "action",
    "alphabet_index",
];

/// A plugin-authored UI document. It contains no page-specific DTOs; the same
/// document can be placed in any host slot that provides the referenced
/// context keys.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiDocument {
    pub schema_version: u32,
    pub root: UiNode,
}

impl UiDocument {
    pub fn v1(root: impl Into<UiNode>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            root: root.into(),
        }
    }
}

/// One node in the generic SDUI tree.
///
/// `template` is used by collection-like components for the per-item node.
/// `style` is shared by all nodes; recipes and platform renderers provide
/// defaults and may be overridden per node.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct UiNode {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, UiValue>,
    #[serde(default, skip_serializing_if = "UiStyle::is_empty")]
    pub style: UiStyle,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub slots: BTreeMap<String, Vec<UiNode>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<UiNode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<Box<UiNode>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub on: BTreeMap<String, UiAction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<UiValue>,
}

/// A literal JSON value or a binding to the active slot scope.
///
/// Bindings are encoded as `{ "$bind": "/context/..." }`, `{ "$bind": "/item/..." }`,
/// or `{ "$bind": "/event/..." }`.
#[derive(Debug, Clone, PartialEq)]
pub enum UiValue {
    Literal(JsonValue),
    Bind(String),
}

impl UiValue {
    pub fn bind(pointer: impl Into<String>) -> Self {
        Self::Bind(pointer.into())
    }

    pub fn literal(value: impl Into<JsonValue>) -> Self {
        Self::Literal(value.into())
    }

    pub fn to_json_value(&self) -> JsonValue {
        match self {
            Self::Literal(value) => {
                if is_literal_binding_shape(value) {
                    let mut map = serde_json::Map::new();
                    map.insert("$literal".to_owned(), value.clone());
                    JsonValue::Object(map)
                } else {
                    value.clone()
                }
            }
            Self::Bind(pointer) => {
                let mut map = serde_json::Map::new();
                map.insert("$bind".to_owned(), JsonValue::String(pointer.clone()));
                JsonValue::Object(map)
            }
        }
    }
}

fn is_literal_binding_shape(value: &JsonValue) -> bool {
    let JsonValue::Object(map) = value else {
        return false;
    };
    map.len() == 1 && (map.contains_key("$bind") || map.contains_key("$literal"))
}

impl Serialize for UiValue {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            Self::Literal(value) if is_literal_binding_shape(value) => {
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry("$literal", value)?;
                map.end()
            }
            Self::Literal(value) => value.serialize(serializer),
            Self::Bind(pointer) => {
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry("$bind", pointer)?;
                map.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for UiValue {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = JsonValue::deserialize(deserializer)?;

        if let JsonValue::Object(map) = &value
            && map.len() == 1
        {
            if let Some(JsonValue::String(pointer)) = map.get("$bind") {
                return Ok(Self::Bind(pointer.clone()));
            }
            if let Some(literal) = map.get("$literal") {
                return Ok(Self::Literal(literal.clone()));
            }
        }

        Ok(Self::Literal(value))
    }
}

impl From<&str> for UiValue {
    fn from(value: &str) -> Self {
        Self::Literal(JsonValue::String(value.to_owned()))
    }
}

impl From<String> for UiValue {
    fn from(value: String) -> Self {
        Self::Literal(JsonValue::String(value))
    }
}

impl From<bool> for UiValue {
    fn from(value: bool) -> Self {
        Self::Literal(JsonValue::Bool(value))
    }
}

impl From<i64> for UiValue {
    fn from(value: i64) -> Self {
        Self::Literal(JsonValue::from(value))
    }
}

impl From<u64> for UiValue {
    fn from(value: u64) -> Self {
        Self::Literal(JsonValue::from(value))
    }
}

impl From<f64> for UiValue {
    fn from(value: f64) -> Self {
        Self::Literal(JsonValue::from(value))
    }
}

impl From<i32> for UiValue {
    fn from(value: i32) -> Self {
        Self::Literal(JsonValue::from(value))
    }
}

impl From<u32> for UiValue {
    fn from(value: u32) -> Self {
        Self::Literal(JsonValue::from(value))
    }
}

impl From<f32> for UiValue {
    fn from(value: f32) -> Self {
        Self::Literal(JsonValue::from(f64::from(value)))
    }
}

impl From<[f64; 2]> for UiValue {
    fn from(value: [f64; 2]) -> Self {
        Self::Literal(JsonValue::Array(
            value.into_iter().map(JsonValue::from).collect(),
        ))
    }
}

impl From<[f64; 4]> for UiValue {
    fn from(value: [f64; 4]) -> Self {
        Self::Literal(JsonValue::Array(
            value.into_iter().map(JsonValue::from).collect(),
        ))
    }
}

impl From<JsonValue> for UiValue {
    fn from(value: JsonValue) -> Self {
        Self::Literal(value)
    }
}

/// Host actions that can be attached to a component trigger.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum UiAction {
    OpenResource {
        rid: UiValue,
    },
    ChangePage {
        page: UiValue,
    },
    Refresh,
    OpenExternalUrl {
        url: UiValue,
    },
    InvokeCommand {
        command: String,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        args: BTreeMap<String, UiValue>,
    },
}
