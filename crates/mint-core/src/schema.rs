//! Versioned class schema shared by the index, CLI, extension, and plugins.
use crate::config::Side;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassSchema {
    pub schema_version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_kind: Option<String>,
    pub name: String,
    pub file: String,
    pub side: Side,
    /// True when the class header carries an explicit `@server`/`@client`.
    /// `@remote` requires this even when `defaultSide` would imply a side
    /// (replication rule 2.2.1).
    pub explicit_side: bool,
    pub parent: String,
    pub class_name: Option<String>,
    pub tags: Vec<String>,
    pub dynamic_tags: bool,
    pub tracked_tags: Vec<String>,
    pub annotations: Vec<String>,
    pub annotation_args: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<ComponentUse>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub implements: Vec<InterfaceUse>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owned_fields: Vec<OwnedField>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requirements: Vec<ComponentRequirement>,
    /// Wire class key when this class replicates; absent otherwise.
    #[serde(rename = "replicationId", skip_serializing_if = "Option::is_none")]
    pub replication_id: Option<u32>,
    pub fields: Vec<Field>,
    pub methods: Vec<Method>,
    pub signals: Vec<Signal>,
    pub ons: Vec<Handler>,
    pub uses_maid: bool,
}
impl ClassSchema {
    /// Systems share the class syntax, but their members belong to the module,
    /// not to an object instance. Keep declared modifiers intact so privacy and
    /// annotation validation can still distinguish what the author wrote.
    pub fn is_system(&self) -> bool {
        self.parent == "System"
    }

    pub fn is_component(&self) -> bool {
        self.parent == "Component"
    }

    pub fn field_is_static(&self, field: &Field) -> bool {
        self.is_system() || field.is_static
    }

    pub fn method_is_static(&self, method: &Method) -> bool {
        self.is_system() || matches!(method.kind, MethodKind::Static)
    }

    pub fn new(name: impl Into<String>, file: impl Into<String>, side: Side) -> Self {
        Self {
            schema_version: 1,
            file_kind: None,
            name: name.into(),
            file: file.into(),
            side,
            explicit_side: false,
            parent: "Object".into(),
            class_name: None,
            tags: vec![],
            dynamic_tags: false,
            tracked_tags: vec![],
            annotations: vec![],
            annotation_args: Default::default(),
            components: vec![],
            implements: vec![],
            owned_fields: vec![],
            requirements: vec![],
            replication_id: None,
            fields: vec![],
            methods: vec![],
            signals: vec![],
            ons: vec![],
            uses_maid: false,
        }
    }
}
/// Owned object field and optional delegate names.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnedField {
    pub name: String,
    pub delegates: Vec<String>,
    pub line: usize,
    pub column: usize,
}

/// Interface reference and source location for conformance diagnostics.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InterfaceUse {
    pub name: String,
    pub line: usize,
    pub column: usize,
}

/// A component reference, preserving its site for graph diagnostics.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentUse {
    pub target: String,
    pub is_path: bool,
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RequirementKind {
    Var,
    Func,
}

/// A host-provided field or function used by a separately compiled component.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentRequirement {
    pub name: String,
    pub kind: RequirementKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub type_name: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Parameter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub returns: Option<String>,
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Parameter {
    pub name: String,
    #[serde(rename = "type")]
    pub type_name: Option<String>,
    pub default: Option<String>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Field {
    pub name: String,
    #[serde(rename = "type")]
    pub type_name: Option<String>,
    pub private: bool,
    #[serde(rename = "static")]
    pub is_static: bool,
    pub reactive: bool,
    pub ready: bool,
    pub annotations: Vec<String>,
    #[serde(rename = "annotationArgs")]
    pub annotation_args: std::collections::BTreeMap<String, String>,
    pub line: usize,
    /// Bit position in the replication field mask, when the field replicates.
    /// Part of the IR so `mint schema` and the editor can show it.
    #[serde(rename = "replicationIndex", skip_serializing_if = "Option::is_none")]
    pub replication_index: Option<usize>,
    /// The type the initializer implies for a `:=` declaration, when it can be
    /// inferred. Replication needs a type to validate what the client receives,
    /// and the plan's own example uses `@replicated var pos := Vector3.zero`,
    /// so inference happens here rather than being refused later.
    #[serde(rename = "inferredType", skip_serializing_if = "Option::is_none")]
    pub inferred_type: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MethodKind {
    Public,
    Private,
    Static,
    Override,
}
#[derive(Clone, Debug, Serialize)]
pub struct Method {
    pub name: String,
    pub kind: MethodKind,
    pub params: Vec<Parameter>,
    pub returns: Option<String>,
    pub annotations: Vec<String>,
    #[serde(rename = "annotationArgs")]
    pub annotation_args: std::collections::BTreeMap<String, String>,
    pub line: usize,
    /// Present when this method is a `@remote`; filled in from the IR so the
    /// editor sees the transport name and direction without re-deriving rules.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteInfo>,
}
/// What an editor needs to know about one remote member.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteInfo {
    pub qualified_name: String,
    pub direction: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Signal {
    pub name: String,
    pub params: Vec<Parameter>,
    pub line: usize,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct Order {
    pub before: Vec<String>,
    pub after: Vec<String>,
    pub priority: Option<i32>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Handler {
    pub target: String,
    pub params: Vec<Parameter>,
    pub order: Order,
    pub line: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_schema_defaults() {
        let schema = ClassSchema::new("Player", "src/Player.mint", Side::Shared);
        let value = serde_json::to_value(schema).unwrap();
        assert_eq!(value["schemaVersion"], 1);
        assert_eq!(value["side"], "shared");
        assert_eq!(value["parent"], "Object");
        assert!(value["fields"].as_array().unwrap().is_empty());
    }
}
