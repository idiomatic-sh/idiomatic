//! Grammar vocabulary for argument positions and parameter declarations.
use crate::operation_shapes::types::ArgumentRole;
use crate::operation_shapes::types::ArgumentSlot;
use crate::operation_shapes::types::OperationShape;
use crate::query_tokens::types::ArgumentName;
use crate::ryo_ql_syntax::types::ParameterType;
use ryo_operators::operator_catalog::types::OperatorName;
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
/// The operations a query can call, besides `select`.
const SHAPES: [OperationShape; 33] = [
    OperationShape {
        operator: OperatorName::RenderSyntax,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Node,
            ArgumentSlot::Context,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::FitsRendered,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Texts,
            ArgumentSlot::Literals,
            ArgumentSlot::Span,
            ArgumentSlot::MaxLine,
            ArgumentSlot::TabWidth,
        ],
    },
    OperationShape {
        operator: OperatorName::SpanBounds,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Span,
            ArgumentSlot::StartOutput,
            ArgumentSlot::EndOutput,
        ],
    },
    OperationShape {
        operator: OperatorName::SourceMatches,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Span,
            ArgumentSlot::Pattern,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::OrderedDfs,
        inputs: &[ArgumentSlot::From, ArgumentSlot::Edges],
        required: &[
            ArgumentSlot::Root,
            ArgumentSlot::Source,
            ArgumentSlot::Destination,
            ArgumentSlot::Order,
            ArgumentSlot::Edge,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::Worklist,
        inputs: &[
            ArgumentSlot::From,
            ArgumentSlot::Edges,
            ArgumentSlot::Lattice,
        ],
        required: &[
            ArgumentSlot::Root,
            ArgumentSlot::State,
            ArgumentSlot::Source,
            ArgumentSlot::Destination,
            ArgumentSlot::Order,
            ArgumentSlot::Before,
            ArgumentSlot::After,
            ArgumentSlot::Lower,
            ArgumentSlot::Upper,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::SpanBetween,
        inputs: &[ArgumentSlot::From],
        required: &[ArgumentSlot::Start, ArgumentSlot::End, ArgumentSlot::Output],
    },
    OperationShape {
        operator: OperatorName::Replace,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Text,
            ArgumentSlot::Pattern,
            ArgumentSlot::Replacement,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::OrderedMatch,
        inputs: &[ArgumentSlot::Left, ArgumentSlot::Right],
        required: &[
            ArgumentSlot::LeftOn,
            ArgumentSlot::RightOn,
            ArgumentSlot::LeftOrder,
            ArgumentSlot::RightOrder,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::AsOf,
        inputs: &[ArgumentSlot::Left, ArgumentSlot::Right],
        required: &[
            ArgumentSlot::LeftOn,
            ArgumentSlot::RightOn,
            ArgumentSlot::LeftOrder,
            ArgumentSlot::RightOrder,
            ArgumentSlot::Bound,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::Project,
        inputs: &[ArgumentSlot::From],
        required: &[ArgumentSlot::Columns],
    },
    OperationShape {
        operator: OperatorName::Extend,
        inputs: &[ArgumentSlot::From],
        required: &[ArgumentSlot::Values],
    },
    OperationShape {
        operator: OperatorName::Join,
        inputs: &[ArgumentSlot::Left, ArgumentSlot::Right],
        required: &[
            ArgumentSlot::LeftOn,
            ArgumentSlot::RightOn,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::Union,
        inputs: &[ArgumentSlot::Left, ArgumentSlot::Right],
        required: &[],
    },
    OperationShape {
        operator: OperatorName::Intersection,
        inputs: &[ArgumentSlot::Left, ArgumentSlot::Right],
        required: &[],
    },
    OperationShape {
        operator: OperatorName::Difference,
        inputs: &[ArgumentSlot::Left, ArgumentSlot::Right],
        required: &[],
    },
    OperationShape {
        operator: OperatorName::Antijoin,
        inputs: &[ArgumentSlot::Left, ArgumentSlot::Right],
        required: &[ArgumentSlot::LeftOn, ArgumentSlot::RightOn],
    },
    OperationShape {
        operator: OperatorName::GroupCount,
        inputs: &[ArgumentSlot::From],
        required: &[ArgumentSlot::Keys, ArgumentSlot::Count],
    },
    OperationShape {
        operator: OperatorName::GroupDigest,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Keys,
            ArgumentSlot::Distinct,
            ArgumentSlot::Digest,
            ArgumentSlot::Count,
        ],
    },
    OperationShape {
        operator: OperatorName::GroupMin,
        inputs: &[ArgumentSlot::From],
        required: &[ArgumentSlot::Keys, ArgumentSlot::Order],
    },
    OperationShape {
        operator: OperatorName::GroupMax,
        inputs: &[ArgumentSlot::From],
        required: &[ArgumentSlot::Keys, ArgumentSlot::Order],
    },
    OperationShape {
        operator: OperatorName::GroupOrdinal,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Keys,
            ArgumentSlot::Order,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::Capture,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Path,
            ArgumentSlot::Pattern,
            ArgumentSlot::Captures,
        ],
    },
    OperationShape {
        operator: OperatorName::Words,
        inputs: &[ArgumentSlot::From],
        required: &[ArgumentSlot::Text, ArgumentSlot::Word],
    },
    OperationShape {
        operator: OperatorName::Rank,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Column,
            ArgumentSlot::Sets,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::Axis,
        inputs: &[
            ArgumentSlot::From,
            ArgumentSlot::Relation,
            ArgumentSlot::Domain,
        ],
        required: &[ArgumentSlot::Direction],
    },
    OperationShape {
        operator: OperatorName::Order,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Keys,
            ArgumentSlot::By,
            ArgumentSlot::Position,
            ArgumentSlot::Rank,
            ArgumentSlot::Step,
        ],
    },
    OperationShape {
        operator: OperatorName::Prefixes,
        inputs: &[ArgumentSlot::From],
        required: &[
            ArgumentSlot::Text,
            ArgumentSlot::Separator,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::SubtreeClass,
        inputs: &[
            ArgumentSlot::From,
            ArgumentSlot::Relation,
            ArgumentSlot::Labels,
            ArgumentSlot::Leaves,
        ],
        required: &[
            ArgumentSlot::Label,
            ArgumentSlot::LeafLabel,
            ArgumentSlot::Step,
            ArgumentSlot::Id,
            ArgumentSlot::Parent,
            ArgumentSlot::Child,
            ArgumentSlot::Output,
        ],
    },
    OperationShape {
        operator: OperatorName::Rows,
        inputs: &[],
        required: &[ArgumentSlot::From, ArgumentSlot::Columns],
    },
    OperationShape {
        operator: OperatorName::Closure,
        inputs: &[ArgumentSlot::Edges],
        required: &[ArgumentSlot::Source, ArgumentSlot::Destination],
    },
    OperationShape {
        operator: OperatorName::Follow,
        inputs: &[ArgumentSlot::Edges],
        required: &[ArgumentSlot::Source, ArgumentSlot::Destination],
    },
    OperationShape {
        operator: OperatorName::Cycles,
        inputs: &[ArgumentSlot::Edges],
        required: &[ArgumentSlot::Source, ArgumentSlot::Destination],
    },
];

/// The shape of a resolved operator, when it is callable. `select` is not a call.
#[must_use = "use the returned source information in the calling operation"]
pub(crate) fn shape_for(operator: OperatorName) -> Option<&'static OperationShape> {
    SHAPES.iter().find(|shape| shape.operator == operator)
}

/// Whether `name` is one of the arguments in `inputs`.
#[must_use = "use the returned source information in the calling operation"]
pub(crate) fn is_input(inputs: &[ArgumentSlot], name: &ArgumentName) -> ArgumentRole {
    if inputs.iter().any(|slot| slot_name(*slot) == name.as_ref()) {
        ArgumentRole::Input
    } else {
        ArgumentRole::Other
    }
}
