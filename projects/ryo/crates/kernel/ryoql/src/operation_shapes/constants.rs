//! Grammar vocabulary for argument positions and parameter declarations.
use super::types::ArgumentSlot;
use crate::ryo_ql_syntax::types::ParameterType;
use ryo_table::table::types::CellKind;
/// Canonical spelling of a root flag parameter.
const BOOLEAN: &str = "boolean";
/// The text a query writes for an argument.
#[must_use = "use the returned source information in the calling operation"]
pub(crate) fn slot_name(slot: ArgumentSlot) -> &'static str {
    match slot {
        ArgumentSlot::Node => "node",
        ArgumentSlot::Context => "context",
        ArgumentSlot::MaxLine => "max-line",
        ArgumentSlot::TabWidth => "tab-width",
        ArgumentSlot::Texts => "texts",
        ArgumentSlot::Literals => "literals",
        ArgumentSlot::Start => "start",
        ArgumentSlot::End => "end",
        ArgumentSlot::Span => "span",
        ArgumentSlot::StartOutput => "start-output",
        ArgumentSlot::EndOutput => "end-output",
        ArgumentSlot::Replacement => "replacement",
        ArgumentSlot::LeftOrder => "left-order",
        ArgumentSlot::RightOrder => "right-order",
        ArgumentSlot::Bound => "bound",
        ArgumentSlot::From => "from",
        ArgumentSlot::Root => "root",
        ArgumentSlot::Order => "order",
        ArgumentSlot::Edge => "edge",
        ArgumentSlot::State => "state",
        ArgumentSlot::Before => "before",
        ArgumentSlot::After => "after",
        ArgumentSlot::Lattice => "lattice",
        ArgumentSlot::Lower => "lower",
        ArgumentSlot::Upper => "upper",
        ArgumentSlot::Columns => "columns",
        ArgumentSlot::Values => "values",
        ArgumentSlot::Left => "left",
        ArgumentSlot::Right => "right",
        ArgumentSlot::LeftOn => "left-on",
        ArgumentSlot::RightOn => "right-on",
        ArgumentSlot::Output => "output",
        ArgumentSlot::Keys => "keys",
        ArgumentSlot::Distinct => "distinct",
        ArgumentSlot::Count => "count",
        ArgumentSlot::Digest => "digest",
        ArgumentSlot::Path => "path",
        ArgumentSlot::Pattern => "pattern",
        ArgumentSlot::Captures => "captures",
        ArgumentSlot::Text => "text",
        ArgumentSlot::Word => "word",
        ArgumentSlot::Relation => "relation",
        ArgumentSlot::Direction => "direction",
        ArgumentSlot::Domain => "domain",
        ArgumentSlot::Edges => "edges",
        ArgumentSlot::Source => "source",
        ArgumentSlot::Destination => "destination",
        ArgumentSlot::Column => "column",
        ArgumentSlot::Sets => "sets",
        ArgumentSlot::Separator => "separator",
        ArgumentSlot::By => "by",
        ArgumentSlot::Position => "position",
        ArgumentSlot::Rank => "rank",
        ArgumentSlot::Labels => "labels",
        ArgumentSlot::Leaves => "leaves",
        ArgumentSlot::Label => "label",
        ArgumentSlot::LeafLabel => "leaf-label",
        ArgumentSlot::Step => "step",
        ArgumentSlot::Id => "id",
        ArgumentSlot::Parent => "parent",
        ArgumentSlot::Child => "child",
    }
}
/// The kind of parameter a declared type is: `integer`, `list<string>`, `set<path>`.
#[must_use = "use the returned source information in the calling operation"]
pub(crate) fn parameter_kind_named(declared: &str) -> Option<ParameterType> {
    // A list of tables of text, each a row: `list<table>`.
    if declared == "list<table>" {
        return Some(ParameterType::Tables);
    }
    // A list of sets of text, as the layers of a project: `list<set<string>>`.
    if let Some(inner) = declared
        .strip_prefix("list<set<")
        .and_then(|rest| rest.strip_suffix(">>"))
        && matches!(inner, "string" | "path" | "glob")
    {
        return Some(ParameterType::TextSets);
    }
    let element = declared
        .strip_prefix("list<")
        .or_else(|| declared.strip_prefix("set<"))
        .and_then(|rest| rest.strip_suffix('>'));
    let scalar = |text: &str| match text {
        BOOLEAN => Some(CellKind::Flag),
        "integer" => Some(CellKind::Number),
        "string" | "path" | "glob" => Some(CellKind::Symbol),
        _ => None,
    };
    match (scalar(declared), element.and_then(scalar)) {
        (Some(CellKind::Flag), _) => Some(ParameterType::Flag),
        (Some(CellKind::Number), _) => Some(ParameterType::Number),
        (Some(_), _) => Some(ParameterType::Text),
        (None, Some(CellKind::Number)) => Some(ParameterType::Numbers),
        (None, Some(CellKind::Symbol)) => Some(ParameterType::Texts),
        (None, Some(_) | None) => None,
    }
}

/// The scalar kinds accepted by fragment declarations (distinct from root parameter syntax).
#[must_use = "use the returned source information in the calling operation"]
pub(crate) fn fragment_scalar_kind_named(declared: &str) -> Option<ParameterType> {
    match declared {
        "string" | "text" => Some(ParameterType::Text),
        "integer" | "number" => Some(ParameterType::Number),
        BOOLEAN => Some(ParameterType::Flag),
        _ => None,
    }
}

/// The column kinds accepted by fragment relation signatures.
#[must_use = "use the returned source information in the calling operation"]
pub(crate) fn relation_cell_kind_named(declared: &str) -> Option<CellKind> {
    match declared {
        "node" => Some(CellKind::Node),
        "symbol" | "text" => Some(CellKind::Symbol),
        "file" => Some(CellKind::File),
        "span" => Some(CellKind::Span),
        "number" | "integer" => Some(CellKind::Number),
        "flag" | BOOLEAN => Some(CellKind::Flag),
        _ => None,
    }
}

/// The two literal words that provide a fragment boolean argument.
pub(crate) const BOOLEAN_WORDS: [&str; 2] = ["true", "false"];
