//! Pure 1-to-1 wire-spelling `TryFrom` conversions for closed Ryo SDK enum vocabularies.

use crate::errors;
use crate::types::{ContextLabel, WireText};
use ryo::query::{
    FactComparison, FactProperty, FileFlagFilter, FlowOccurrence, FlowOperator, LineEdgeAxis,
    OrderComparison, RegexPolarity, SetMembership, SyntaxProperty,
};
use ryo_bindings::BindingError;

/// Decoded `SyntaxProperty` wrapper implementing `TryFrom<WireText>`.
pub(crate) struct DecodedSyntaxProperty(pub(crate) SyntaxProperty);

impl TryFrom<WireText<'_>> for DecodedSyntaxProperty {
    type Error = BindingError;

    fn try_from(text: WireText<'_>) -> Result<Self, Self::Error> {
        let prop = match text.0 {
            "expression_key" => SyntaxProperty::ExpressionKey,
            "expression_pure" => SyntaxProperty::ExpressionPure,
            "numeric_radix" => SyntaxProperty::NumericRadix,
            "numeric_value" => SyntaxProperty::NumericValue,
            "numeric_digits" => SyntaxProperty::NumericDigits,
            "numeric_suffix" => SyntaxProperty::NumericSuffix,
            "numeric_float" => SyntaxProperty::NumericFloat,
            "range_start" => SyntaxProperty::RangeStart,
            "numeric_order" => SyntaxProperty::NumericOrder,
            "range_end" => SyntaxProperty::RangeEnd,
            "static_name" => SyntaxProperty::StaticName,
            "qualified_name" => SyntaxProperty::QualifiedName,
            "numeric_exact" => SyntaxProperty::NumericExact,
            "string_decoded" => SyntaxProperty::StringDecoded,
            "string_raw" => SyntaxProperty::StringRaw,
            "string_escaped" => SyntaxProperty::StringEscaped,
            "decoration_target" => SyntaxProperty::DecorationTarget,
            "decoration_arguments" => SyntaxProperty::DecorationArguments,
            "decoration_item" => SyntaxProperty::DecorationItem,
            "binding_id" => SyntaxProperty::BindingId,
            "binding_kind" => SyntaxProperty::BindingKind,
            "binding_state" => SyntaxProperty::BindingState,
            "binding_access" => SyntaxProperty::BindingAccess,
            "binding_reads" => SyntaxProperty::BindingReads,
            "binding_writes" => SyntaxProperty::BindingWrites,
            "scope_id" => SyntaxProperty::ScopeId,
            "flow_reachable" => SyntaxProperty::FlowReachable,
            "flow_implicit_return" => SyntaxProperty::FlowImplicitReturn,
            "pattern_status" => SyntaxProperty::PatternStatus,
            "pattern_flags" => SyntaxProperty::PatternFlags,
            "pattern_character" => SyntaxProperty::PatternCharacter,
            "pattern_class" => SyntaxProperty::PatternClass,
            "binding_depth" => SyntaxProperty::BindingDepth,
            "binding_value_reads" => SyntaxProperty::BindingValueReads,
            "binding_declaration" => SyntaxProperty::BindingDeclaration,
            "flow_path" => SyntaxProperty::FlowPath,
            "pattern_sequence" => SyntaxProperty::PatternSequence,
            "pattern_issue" => SyntaxProperty::PatternIssue,
            "pattern_reference" => SyntaxProperty::PatternReference,
            "binding_target" => SyntaxProperty::BindingTarget,
            "constant_key" => SyntaxProperty::ConstantKey,
            _ => {
                return Err(errors::unexpected_text(
                    ContextLabel("syntax property"),
                    text,
                ));
            }
        };
        Ok(Self(prop))
    }
}

/// Decoded `FactProperty` wrapper implementing `TryFrom<WireText>`.
pub(crate) struct DecodedFactProperty(pub(crate) FactProperty);

impl TryFrom<WireText<'_>> for DecodedFactProperty {
    type Error = BindingError;

    fn try_from(text: WireText<'_>) -> Result<Self, Self::Error> {
        let prop = match text.0 {
            "file" => FactProperty::File,
            "file_lines" => FactProperty::FileLines,
            "file_executable" => FactProperty::FileExecutable,
            "file_module" => FactProperty::FileModule,
            "file_readable" => FactProperty::FileReadable,
            "text" => FactProperty::Text,
            "op" => FactProperty::Op,
            "field_index" => FactProperty::FieldIndex,
            "start" => FactProperty::Start,
            "end" => FactProperty::End,
            "line" => FactProperty::Line,
            "end_line" => FactProperty::EndLine,
            "column" => FactProperty::Column,
            _ => FactProperty::Fact(DecodedSyntaxProperty::try_from(text)?.0),
        };
        Ok(Self(prop))
    }
}

/// Decoded `FlowOperator` wrapper implementing `TryFrom<WireText>`.
pub(crate) struct DecodedFlowOperator(pub(crate) FlowOperator);

impl TryFrom<WireText<'_>> for DecodedFlowOperator {
    type Error = BindingError;

    fn try_from(text: WireText<'_>) -> Result<Self, Self::Error> {
        let op = match text.0 {
            "" => FlowOperator::Absent,
            "||" => FlowOperator::LogicalOr,
            "&&" => FlowOperator::LogicalAnd,
            "??" => FlowOperator::NullishCoalescing,
            "==" => FlowOperator::Equal,
            "!=" => FlowOperator::NotEqual,
            "===" => FlowOperator::StrictEqual,
            "!==" => FlowOperator::StrictNotEqual,
            "<" => FlowOperator::Less,
            "<=" => FlowOperator::LessEqual,
            ">" => FlowOperator::Greater,
            ">=" => FlowOperator::GreaterEqual,
            "+" => FlowOperator::Add,
            "-" => FlowOperator::Sub,
            "*" => FlowOperator::Mul,
            "/" => FlowOperator::Div,
            "%" => FlowOperator::Rem,
            "**" => FlowOperator::Exp,
            "&" => FlowOperator::BitAnd,
            "|" => FlowOperator::BitOr,
            "^" => FlowOperator::BitXor,
            "<<" => FlowOperator::ShiftLeft,
            ">>" => FlowOperator::ShiftRight,
            ">>>" => FlowOperator::UnsignedShiftRight,
            "in" => FlowOperator::In,
            "instanceof" => FlowOperator::Instanceof,
            "=" => FlowOperator::Assign,
            "+=" => FlowOperator::AddAssign,
            "-=" => FlowOperator::SubAssign,
            "*=" => FlowOperator::MulAssign,
            "/=" => FlowOperator::DivAssign,
            "%=" => FlowOperator::RemAssign,
            "**=" => FlowOperator::ExpAssign,
            "<<=" => FlowOperator::ShiftLeftAssign,
            ">>=" => FlowOperator::ShiftRightAssign,
            ">>>=" => FlowOperator::UnsignedShiftRightAssign,
            "&=" => FlowOperator::BitAndAssign,
            "|=" => FlowOperator::BitOrAssign,
            "^=" => FlowOperator::BitXorAssign,
            "||=" => FlowOperator::LogicalOrAssign,
            "&&=" => FlowOperator::LogicalAndAssign,
            "??=" => FlowOperator::NullishCoalescingAssign,
            "!" => FlowOperator::Not,
            "~" => FlowOperator::BitNot,
            "typeof" => FlowOperator::Typeof,
            "void" => FlowOperator::Void,
            "delete" => FlowOperator::Delete,
            "++" => FlowOperator::Increment,
            "--" => FlowOperator::Decrement,
            _ => return Err(errors::unexpected_text(ContextLabel("flow operator"), text)),
        };
        Ok(Self(op))
    }
}

/// Decoded `OrderComparison` wrapper implementing `TryFrom<WireText>`.
pub(crate) struct DecodedOrderComparison(pub(crate) OrderComparison);

impl TryFrom<WireText<'_>> for DecodedOrderComparison {
    type Error = BindingError;

    fn try_from(text: WireText<'_>) -> Result<Self, Self::Error> {
        let cmp = match text.0 {
            "=" => OrderComparison::Equal,
            "!=" => OrderComparison::Unequal,
            "<" => OrderComparison::Less,
            "<=" => OrderComparison::AtMost,
            ">" => OrderComparison::Greater,
            ">=" => OrderComparison::AtLeast,
            _ => {
                return Err(errors::unexpected_text(
                    ContextLabel("order comparison"),
                    text,
                ));
            }
        };
        Ok(Self(cmp))
    }
}

/// Decoded `FactComparison` wrapper implementing `TryFrom<WireText>`.
pub(crate) struct DecodedFactComparison(pub(crate) FactComparison);

impl TryFrom<WireText<'_>> for DecodedFactComparison {
    type Error = BindingError;

    fn try_from(text: WireText<'_>) -> Result<Self, Self::Error> {
        let cmp = match text.0 {
            "=" => FactComparison::Equal,
            "!=" => FactComparison::Unequal,
            "<" => FactComparison::Less,
            "<=" => FactComparison::AtMost,
            ">" => FactComparison::Greater,
            ">=" => FactComparison::AtLeast,
            "matches" => FactComparison::Matches,
            "excludes" => FactComparison::Excludes,
            "in" => FactComparison::In,
            "not in" => FactComparison::NotIn,
            "starts_with" => FactComparison::StartsWith,
            "not_starts_with" => FactComparison::NotStartsWith,
            "ends_with" => FactComparison::EndsWith,
            "not_ends_with" => FactComparison::NotEndsWith,
            "glob" => FactComparison::Glob,
            "not_glob" => FactComparison::NotGlob,
            _ => {
                return Err(errors::unexpected_text(
                    ContextLabel("fact comparison"),
                    text,
                ));
            }
        };
        Ok(Self(cmp))
    }
}

/// Decoded `SetMembership` wrapper implementing `TryFrom<WireText>`.
pub(crate) struct DecodedSetMembership(pub(crate) SetMembership);

impl TryFrom<WireText<'_>> for DecodedSetMembership {
    type Error = BindingError;

    fn try_from(text: WireText<'_>) -> Result<Self, Self::Error> {
        let membership = match text.0 {
            "in" => SetMembership::In,
            "not in" => SetMembership::NotIn,
            _ => {
                return Err(errors::unexpected_text(
                    ContextLabel("set membership"),
                    text,
                ));
            }
        };
        Ok(Self(membership))
    }
}

/// Decoded `RegexPolarity` wrapper implementing `TryFrom<WireText>`.
pub(crate) struct DecodedRegexPolarity(pub(crate) RegexPolarity);

impl TryFrom<WireText<'_>> for DecodedRegexPolarity {
    type Error = BindingError;

    fn try_from(text: WireText<'_>) -> Result<Self, Self::Error> {
        let polarity = match text.0 {
            "matches" => RegexPolarity::Matches,
            "excludes" => RegexPolarity::Excludes,
            _ => {
                return Err(errors::unexpected_text(
                    ContextLabel("regex polarity"),
                    text,
                ));
            }
        };
        Ok(Self(polarity))
    }
}

/// Decoded `FileFlagFilter` wrapper implementing `TryFrom<WireText>`.
pub(crate) struct DecodedFileFlagFilter(pub(crate) FileFlagFilter);

impl TryFrom<WireText<'_>> for DecodedFileFlagFilter {
    type Error = BindingError;

    fn try_from(text: WireText<'_>) -> Result<Self, Self::Error> {
        let filter = match text.0 {
            "any" => FileFlagFilter::Any,
            "required" => FileFlagFilter::Required,
            "forbidden" => FileFlagFilter::Forbidden,
            _ => {
                return Err(errors::unexpected_text(
                    ContextLabel("file flag filter"),
                    text,
                ));
            }
        };
        Ok(Self(filter))
    }
}

/// Decoded `LineEdgeAxis` wrapper implementing `TryFrom<WireText>`.
pub(crate) struct DecodedLineEdgeAxis(pub(crate) LineEdgeAxis);

impl TryFrom<WireText<'_>> for DecodedLineEdgeAxis {
    type Error = BindingError;

    fn try_from(text: WireText<'_>) -> Result<Self, Self::Error> {
        let axis = match text.0 {
            "prev" => LineEdgeAxis::Prev,
            "next" => LineEdgeAxis::Next,
            _ => {
                return Err(errors::unexpected_text(
                    ContextLabel("line edge axis"),
                    text,
                ));
            }
        };
        Ok(Self(axis))
    }
}

/// Decoded `FlowOccurrence` wrapper implementing `TryFrom<WireText>`.
pub(crate) struct DecodedFlowOccurrence(pub(crate) FlowOccurrence);

impl TryFrom<WireText<'_>> for DecodedFlowOccurrence {
    type Error = BindingError;

    fn try_from(text: WireText<'_>) -> Result<Self, Self::Error> {
        let occurrence = match text.0 {
            "missing" => FlowOccurrence::Missing,
            "repeated" => FlowOccurrence::Repeated,
            "present" => FlowOccurrence::Present,
            "absent" => FlowOccurrence::Absent,
            _ => {
                return Err(errors::unexpected_text(
                    ContextLabel("flow occurrence"),
                    text,
                ));
            }
        };
        Ok(Self(occurrence))
    }
}
