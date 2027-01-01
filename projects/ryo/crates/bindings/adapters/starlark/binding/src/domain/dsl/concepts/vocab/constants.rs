//! Static vocabulary tables and diagnostic messages for Starlark property and flow lookups.

use super::super::vocab::types::{BoundProp, StarFlowOccurrence};
use ryo::query::select::{FlowOperator, Property, SyntaxProperty};

/// Closed 1-to-1 table mapping `snake_case` attribute names to `SyntaxProperty`.
pub(crate) const SYNTAX_PROPS: &[(&str, SyntaxProperty)] = &[
    ("expression_key", SyntaxProperty::ExpressionKey),
    ("expression_pure", SyntaxProperty::ExpressionPure),
    ("numeric_radix", SyntaxProperty::NumericRadix),
    ("numeric_value", SyntaxProperty::NumericValue),
    ("numeric_digits", SyntaxProperty::NumericDigits),
    ("numeric_suffix", SyntaxProperty::NumericSuffix),
    ("numeric_float", SyntaxProperty::NumericFloat),
    ("range_start", SyntaxProperty::RangeStart),
    ("numeric_order", SyntaxProperty::NumericOrder),
    ("range_end", SyntaxProperty::RangeEnd),
    ("static_name", SyntaxProperty::StaticName),
    ("qualified_name", SyntaxProperty::QualifiedName),
    ("numeric_exact", SyntaxProperty::NumericExact),
    ("string_decoded", SyntaxProperty::StringDecoded),
    ("string_raw", SyntaxProperty::StringRaw),
    ("string_escaped", SyntaxProperty::StringEscaped),
    ("decoration_target", SyntaxProperty::DecorationTarget),
    ("decoration_arguments", SyntaxProperty::DecorationArguments),
    ("decoration_item", SyntaxProperty::DecorationItem),
    ("binding_id", SyntaxProperty::BindingId),
    ("binding_kind", SyntaxProperty::BindingKind),
    ("binding_state", SyntaxProperty::BindingState),
    ("binding_access", SyntaxProperty::BindingAccess),
    ("binding_reads", SyntaxProperty::BindingReads),
    ("binding_writes", SyntaxProperty::BindingWrites),
    ("scope_id", SyntaxProperty::ScopeId),
    ("flow_reachable", SyntaxProperty::FlowReachable),
    ("flow_implicit_return", SyntaxProperty::FlowImplicitReturn),
    ("pattern_status", SyntaxProperty::PatternStatus),
    ("pattern_flags", SyntaxProperty::PatternFlags),
    ("pattern_character", SyntaxProperty::PatternCharacter),
    ("pattern_class", SyntaxProperty::PatternClass),
    ("binding_depth", SyntaxProperty::BindingDepth),
    ("binding_value_reads", SyntaxProperty::BindingValueReads),
    ("binding_declaration", SyntaxProperty::BindingDeclaration),
    ("flow_path", SyntaxProperty::FlowPath),
    ("pattern_sequence", SyntaxProperty::PatternSequence),
    ("pattern_issue", SyntaxProperty::PatternIssue),
    ("pattern_reference", SyntaxProperty::PatternReference),
    ("binding_target", SyntaxProperty::BindingTarget),
    ("constant_key", SyntaxProperty::ConstantKey),
];

/// Closed table mapping built-in attribute names to [`Property`].
pub(crate) const BUILTIN_FACT_PROPS: &[(&str, Property)] = &[
    ("file", Property::File),
    ("file_lines", Property::FileLines),
    ("file_executable", Property::FileExecutable),
    ("file_module", Property::FileModule),
    ("module", Property::FileModule),
    ("file_readable", Property::FileReadable),
    ("text", Property::Text),
    ("op", Property::Op),
    ("field_index", Property::FieldIndex),
    ("start", Property::Start),
    ("end", Property::End),
    ("line", Property::Line),
    ("end_line", Property::EndLine),
    ("column", Property::Column),
];

/// Closed table mapping position-only span boundary attribute names to `BoundProp`.
pub(crate) const BOUND_PROPS: &[(&str, BoundProp)] = &[
    ("line_start", BoundProp::LineStart),
    ("next_line", BoundProp::NextLine),
];

/// Closed table mapping spelling strings to `FlowOperator`.
pub(crate) const FLOW_OPERATORS: &[(&str, FlowOperator)] = &[
    ("", FlowOperator::Absent),
    ("||", FlowOperator::LogicalOr),
    ("&&", FlowOperator::LogicalAnd),
    ("??", FlowOperator::NullishCoalescing),
    ("==", FlowOperator::Equal),
    ("!=", FlowOperator::NotEqual),
    ("===", FlowOperator::StrictEqual),
    ("!==", FlowOperator::StrictNotEqual),
    ("<", FlowOperator::Less),
    ("<=", FlowOperator::LessEqual),
    (">", FlowOperator::Greater),
    (">=", FlowOperator::GreaterEqual),
    ("+", FlowOperator::Add),
    ("-", FlowOperator::Sub),
    ("*", FlowOperator::Mul),
    ("/", FlowOperator::Div),
    ("%", FlowOperator::Rem),
    ("**", FlowOperator::Exp),
    ("&", FlowOperator::BitAnd),
    ("|", FlowOperator::BitOr),
    ("^", FlowOperator::BitXor),
    ("<<", FlowOperator::ShiftLeft),
    (">>", FlowOperator::ShiftRight),
    (">>>", FlowOperator::UnsignedShiftRight),
    ("in", FlowOperator::In),
    ("instanceof", FlowOperator::Instanceof),
    ("=", FlowOperator::Assign),
    ("+=", FlowOperator::AddAssign),
    ("-=", FlowOperator::SubAssign),
    ("*=", FlowOperator::MulAssign),
    ("/=", FlowOperator::DivAssign),
    ("%=", FlowOperator::RemAssign),
    ("**=", FlowOperator::ExpAssign),
    ("<<=", FlowOperator::ShiftLeftAssign),
    (">>=", FlowOperator::ShiftRightAssign),
    (">>>=", FlowOperator::UnsignedShiftRightAssign),
    ("&=", FlowOperator::BitAndAssign),
    ("|=", FlowOperator::BitOrAssign),
    ("^=", FlowOperator::BitXorAssign),
    ("||=", FlowOperator::LogicalOrAssign),
    ("&&=", FlowOperator::LogicalAndAssign),
    ("??=", FlowOperator::NullishCoalescingAssign),
    ("!", FlowOperator::Not),
    ("~", FlowOperator::BitNot),
    ("typeof", FlowOperator::Typeof),
    ("void", FlowOperator::Void),
    ("delete", FlowOperator::Delete),
    ("++", FlowOperator::Increment),
    ("--", FlowOperator::Decrement),
];

/// Closed table mapping occurrence keywords to [`StarFlowOccurrence`].
pub(crate) const FLOW_OCCURRENCES: &[(&str, StarFlowOccurrence)] = &[
    ("missing", StarFlowOccurrence::Missing),
    ("repeated", StarFlowOccurrence::Repeated),
    ("present", StarFlowOccurrence::Present),
    ("absent", StarFlowOccurrence::Absent),
];

/// Diagnostic label when an unknown `SyntaxProperty` name is passed.
pub(crate) const ERR_UNKNOWN_SYNTAX_PROP: &str = "unknown syntax property";
/// Diagnostic label when an unknown `FactProperty` name is passed.
pub(crate) const ERR_UNKNOWN_PROP: &str = "unknown property";
/// Diagnostic label when an unknown `FlowOperator` spelling is passed.
pub(crate) const ERR_UNKNOWN_FLOW_OP: &str = "unknown flow operator";
/// Diagnostic label when an unknown `FlowOccurrence` spelling is passed.
pub(crate) const ERR_UNKNOWN_FLOW_OCC: &str = "unknown flow occurrence";
