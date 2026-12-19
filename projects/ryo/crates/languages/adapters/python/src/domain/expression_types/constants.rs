//! Text vocabulary at the Python type-fact boundary.
use super::types::BasicType;
use ryo_language::NameText;

/// Decode the closed literal-provider vocabulary, retaining its unrecognized label.
pub(crate) fn literal_type(name: NameText<'_>) -> BasicType {
    match <&str>::from(name) {
        "boolean" => BasicType::Boolean,
        "integer" => BasicType::Integer,
        "float" => BasicType::Float,
        "complex" => BasicType::Complex,
        "string" => BasicType::String,
        "bytes" => BasicType::Bytes,
        "null" => BasicType::Null,
        "ellipsis" => BasicType::Ellipsis,
        _ => BasicType::Unrecognized,
    }
}

/// Static string spelling of each basic type.
pub(crate) const fn label(kind: BasicType) -> &'static str {
    match kind {
        BasicType::Boolean => "boolean",
        BasicType::Integer => "integer",
        BasicType::Float => "float",
        BasicType::Complex => "complex",
        BasicType::String => "string",
        BasicType::Bytes => "bytes",
        BasicType::List => "list",
        BasicType::Tuple => "tuple",
        BasicType::Set => "set",
        BasicType::Dict => "dict",
        BasicType::Generator => "generator",
        BasicType::Null => "null",
        BasicType::Ellipsis => "ellipsis",
        BasicType::Unrecognized => "unknown",
    }
}

/// Name emitted by the expression-type relation; strings do not flow through inference.
pub(crate) fn name(kind: BasicType) -> NameText<'static> {
    NameText::from(label(kind))
}

/// The name of every basic type, as a filler writes it: the same in every file, so fixed names of the run.
pub(crate) const FIXED_NAMES: &[NameText<'static>] = &[
    NameText(label(BasicType::Boolean)),
    NameText(label(BasicType::Integer)),
    NameText(label(BasicType::Float)),
    NameText(label(BasicType::Complex)),
    NameText(label(BasicType::String)),
    NameText(label(BasicType::Bytes)),
    NameText(label(BasicType::List)),
    NameText(label(BasicType::Tuple)),
    NameText(label(BasicType::Set)),
    NameText(label(BasicType::Dict)),
    NameText(label(BasicType::Generator)),
    NameText(label(BasicType::Null)),
    NameText(label(BasicType::Ellipsis)),
    NameText(label(BasicType::Unrecognized)),
];

/// The `atom` relation label.
pub(crate) const ATOM: &str = "atom";
/// The `union` relation label.
pub(crate) const UNION: &str = "union";
/// The `unknown` relation label.
pub(crate) const UNKNOWN: &str = crate::domain::language::constants::UNKNOWN;
/// The `type-error` relation label.
pub(crate) const TYPE_ERROR: &str = "type-error";
/// The `empty` relation label.
pub(crate) const NO_TYPE: &str = "";
