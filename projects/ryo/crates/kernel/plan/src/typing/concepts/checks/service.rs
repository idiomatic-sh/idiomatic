//! Argument extraction, schema lookup, scope guards, and argument-fault builders for typing.

use super::interface::ChecksServicePort;
use crate::lower::types::WrittenText;
use crate::typing::constants::{
    FAULT_EXPECTED_BOUND, FAULT_EXPECTED_DIRECTION, FAULT_EXPECTED_INPUT, FAULT_EXPECTED_MAP,
    FAULT_EXPECTED_NAME, FAULT_EXPECTED_NAMES, FAULT_EXPECTED_ROWS, FAULT_EXPECTED_SIDE,
    FAULT_EXPECTED_SIDE_AND_COLUMN, FAULT_EXPECTED_TABLES, FAULT_EXPECTED_TEXT_COLUMN,
    FAULT_EXPECTED_TEXT_SETS, FAULT_MATCHING_GRAPH_ENTITIES, FAULT_MATCHING_GRAPH_KEYS,
    FAULT_MATCHING_KEYS, FAULT_MATCHING_STATES, FAULT_MISSING, FAULT_NO_SUCH_OPERATION,
    FAULT_NOT_A_CALL, FAULT_NUMBERS_AND_PARAMETERS_ONLY, FAULT_NUMERIC_GRAPH_ORDER,
    FAULT_SAME_COLUMNS, FAULT_SIBLING_OVER_TREE, FAULT_UNDECLARED, SEP_AND,
};
use crate::typing::errors::TypingError;
use crate::typing::types::ArgumentFault;
use crate::typing::types::{
    ArgPresence, ArgWord, ColumnKey, ColumnPresence, JoinSideAlias, KindCompat, OpName, SideColumn,
    SlotName, UniqueArgError,
};
use instrumentation::Instruments;
use ryo_operators::{SourceAlias, StepScope};
use ryo_relations::description::types::ColumnDescription;
use ryo_relations::terms::types::Vocabulary;
use ryo_ryoql::ryo_ql_syntax::service::{
    argument_name_text, operation_name_text, step_spelling_text, word_text_text,
    written_literal_text,
};
use ryo_ryoql::{Argument, ArgumentValue, Call, ColumnReference, QuerySpan};
use ryo_table::table::types::{CellKind, ColumnName};

/// Validate the emitted subject and keys against the output columns.
#[derive(Debug)]
pub(super) struct ChecksService<'i, I> {
    /// Shared with the typing service.
    instruments: &'i I,
}

impl<'i, I: Instruments> ChecksService<'i, I> {
    /// Bind the query's recorder and direct dependencies.
    pub(super) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> ChecksServicePort for ChecksService<'_, I> {
    /// Return headings in declaration order after all referenced columns resolve.
    fn output_headings(
        &self,
        fields: &[ColumnDescription],
        subject: &ColumnName,
        keys: &[ColumnName],
        span: QuerySpan,
    ) -> Result<Vec<ColumnName>, TypingError> {
        let point = concat!(module_path!(), stringify!(::output_headings)).into();
        self.instruments.measure(point, || {
            for name in std::iter::once(subject).chain(keys) {
                let _column = find_column(fields, ColumnKey(name.as_ref()), span)?;
            }
            Ok(fields.iter().map(|col| col.name.clone()).collect())
        })
    }
}

/// Resolve a [`ColumnReference`] against single-source fields or join sides.
pub(crate) fn resolve_col_ref<'f>(
    span: QuerySpan,
    col_ref: &ColumnReference,
    fields: &'f [ColumnDescription],
    sides: &[SideColumn<'_>],
    known_aliases: &[JoinSideAlias<'_>],
) -> Result<&'f ColumnDescription, TypingError> {
    if let SourceAlias::Written(alias) = &col_ref.alias {
        let alias_key = JoinSideAlias(alias.as_ref());
        if !known_aliases.is_empty() {
            if !known_aliases.contains(&alias_key) {
                let rendered_sides = known_aliases
                    .iter()
                    .map(|each| each.0)
                    .collect::<Vec<_>>()
                    .join(SEP_AND);
                return Err(TypingError::UnknownSide {
                    alias: WrittenText::from(alias_key.0.to_owned()),
                    sides: WrittenText::from(rendered_sides),
                    span,
                });
            }
            return sides
                .iter()
                .find(|side| side.alias == alias_key && side.column.0 == col_ref.column.as_ref())
                .and_then(|side| fields.get(side.index.0))
                .ok_or_else(|| TypingError::UnknownSideColumn {
                    alias: WrittenText::from(alias_key.0.to_owned()),
                    name: WrittenText::from(col_ref.column.as_ref().to_owned()),
                    span,
                });
        }
    }
    find_column(fields, ColumnKey(col_ref.column.as_ref()), span)
}

/// Report whether two column cell kinds can be equality-joined.
pub(crate) const fn kinds_equal_compatible(left: CellKind, right: CellKind) -> KindCompat {
    if matches!(
        (left, right),
        (
            CellKind::Symbol | CellKind::File,
            CellKind::Symbol | CellKind::File
        ) | (CellKind::Node, CellKind::Node)
            | (CellKind::Number, CellKind::Number)
            | (CellKind::Span, CellKind::Span)
            | (CellKind::Flag, CellKind::Flag)
    ) {
        KindCompat::Compatible
    } else {
        KindCompat::Incompatible
    }
}

/// Refuse cross-file operations keyed on spans without a file or node column.
pub(crate) fn check_span_only_key(
    input_scope: StepScope,
    keys: &[ColumnDescription],
    span: QuerySpan,
) -> Result<(), TypingError> {
    if input_scope == StepScope::CrossFile
        && has_span(keys) == ColumnPresence::Present
        && has_file_or_node(keys) == ColumnPresence::Absent
    {
        return Err(TypingError::CrossFileSpanKey { span });
    }
    Ok(())
}

/// Report whether any column holds `File` or `Node`.
pub(crate) fn has_file_or_node(fields: &[ColumnDescription]) -> ColumnPresence {
    if fields
        .iter()
        .any(|col| matches!(col.kind, CellKind::File | CellKind::Node))
    {
        ColumnPresence::Present
    } else {
        ColumnPresence::Absent
    }
}

/// Report whether any column holds `Span`.
pub(crate) fn has_span(fields: &[ColumnDescription]) -> ColumnPresence {
    if fields.iter().any(|col| col.kind == CellKind::Span) {
        ColumnPresence::Present
    } else {
        ColumnPresence::Absent
    }
}

/// Compute output scope from combined input scope and keying columns.
pub(crate) fn scope_from_keys(input_scope: StepScope, keys: &[ColumnDescription]) -> StepScope {
    if input_scope == StepScope::PerFile
        && (has_file_or_node(keys) == ColumnPresence::Present
            || has_span(keys) == ColumnPresence::Present)
    {
        StepScope::PerFile
    } else {
        StepScope::CrossFile
    }
}

/// Combine two step scopes (cross-file if either side is cross-file).
pub(crate) const fn join_scopes(left: StepScope, right: StepScope) -> StepScope {
    if matches!(left, StepScope::CrossFile) || matches!(right, StepScope::CrossFile) {
        StepScope::CrossFile
    } else {
        StepScope::PerFile
    }
}

/// Construct an open-vocabulary [`ColumnDescription`].
pub(crate) fn open_col(name: ArgWord, kind: CellKind) -> ColumnDescription {
    ColumnDescription {
        name: ColumnName::from(name.0),
        kind,
        words: Vocabulary::Open,
    }
}

/// Extract an optional borrowed alias wrapper.
pub(crate) fn alias_text(alias: &SourceAlias) -> Option<JoinSideAlias<'_>> {
    match alias {
        SourceAlias::Unwritten => None,
        SourceAlias::Written(name) => Some(JoinSideAlias(name.as_ref())),
    }
}

/// Find a column by name or return [`TypingError::UnknownColumn`].
pub(crate) fn find_column<'f>(
    fields: &'f [ColumnDescription],
    name: ColumnKey<'_>,
    span: QuerySpan,
) -> Result<&'f ColumnDescription, TypingError> {
    fields
        .iter()
        .find(|col| col.name.as_ref() == name.0)
        .ok_or_else(|| TypingError::UnknownColumn {
            name: WrittenText::from(name.0.to_owned()),
            span,
        })
}

/// Refuse adding a column whose name already exists in `fields`.
pub(crate) fn ensure_new_column(
    fields: &[ColumnDescription],
    name: ColumnKey<'_>,
    span: QuerySpan,
) -> Result<(), TypingError> {
    if fields.iter().any(|col| col.name.as_ref() == name.0) {
        return Err(TypingError::DuplicateOutput {
            name: WrittenText::from(name.0.to_owned()),
            span,
        });
    }
    Ok(())
}

/// Check that every argument in `call` belongs to `allowed` and appears at most once.
pub(crate) fn check_unique_args(
    call: &Call,
    allowed: &[SlotName],
    error_kind: UniqueArgError,
) -> Result<(), TypingError> {
    for (idx, arg) in call.arguments.iter().enumerate() {
        let name: &str = argument_name_text(&arg.name).into();
        let repeated = call.arguments.iter().take(idx).any(|earlier| {
            let earlier_name: &str = argument_name_text(&earlier.name).into();
            earlier_name == name
        });
        if !allowed.iter().any(|slot| slot.0 == name) || repeated {
            let owned = WrittenText::from(name.to_owned());
            return Err(match error_kind {
                UniqueArgError::Semantic => TypingError::SemanticArgument {
                    name: owned,
                    span: call.span,
                },
                UniqueArgError::Span => TypingError::SpanArgument {
                    name: owned,
                    span: call.span,
                },
                UniqueArgError::SpanBounds => TypingError::SpanBoundsArgument {
                    name: owned,
                    span: call.span,
                },
                UniqueArgError::SourceMatches => TypingError::SourceMatchesArgument {
                    name: owned,
                    span: call.span,
                },
            });
        }
    }
    Ok(())
}

/// Report whether `call` supplies an argument named `slot`.
pub(crate) fn has_call_arg(call: &Call, slot: SlotName) -> ArgPresence {
    if call.arguments.iter().any(|arg| {
        let name: &str = argument_name_text(&arg.name).into();
        name == slot.0
    }) {
        ArgPresence::Present
    } else {
        ArgPresence::Absent
    }
}

/// Find the last occurrence of argument `slot` in `call` or return `BadArgument(Missing)`.
pub(crate) fn find_arg(call: &Call, slot: SlotName) -> Result<&Argument, TypingError> {
    call.arguments
        .iter()
        .rev()
        .find(|arg| {
            let name: &str = argument_name_text(&arg.name).into();
            name == slot.0
        })
        .ok_or_else(|| bad_arg(call, slot, ArgumentFault::Missing))
}

/// Extract a single text/word spelling from an [`ArgumentValue`].
pub(crate) fn value_word(value: &ArgumentValue) -> Option<ArgWord> {
    let text: &str = match value {
        ArgumentValue::Text(lit) => written_literal_text(lit).into(),
        ArgumentValue::Word(word) => word_text_text(word).into(),
        ArgumentValue::Step(step) => step_spelling_text(&step.0).into(),
        ArgumentValue::Number(_)
        | ArgumentValue::Parameter(_)
        | ArgumentValue::List(_)
        | ArgumentValue::Map(_) => return None,
    };
    Some(ArgWord(text.to_owned()))
}

/// Read a single word/text argument from `call`.
pub(crate) fn arg_word(call: &Call, slot: SlotName) -> Result<ArgWord, TypingError> {
    let arg = find_arg(call, slot)?;
    value_word(&arg.value).ok_or_else(|| bad_arg(call, slot, ArgumentFault::ExpectedName))
}

/// Read a list of word/text arguments from `call`.
pub(crate) fn arg_words(call: &Call, slot: SlotName) -> Result<Vec<ArgWord>, TypingError> {
    let arg = find_arg(call, slot)?;
    let ArgumentValue::List(items) = &arg.value else {
        return Err(bad_arg(call, slot, ArgumentFault::ExpectedNames));
    };
    items
        .iter()
        .map(|item| {
            value_word(item).ok_or_else(|| bad_arg(call, slot, ArgumentFault::ExpectedName))
        })
        .collect()
}

/// Build [`TypingError::BadArgument`] for `call` and `slot`.
pub(crate) fn bad_arg(call: &Call, slot: SlotName, reason: ArgumentFault) -> TypingError {
    build_bad_argument(call, OpName(slot.0), reason)
}

/// Build [`TypingError::BadArgument`] when the argument name is the operator name itself.
pub(crate) fn bad_op_arg(call: &Call, op: OpName<'_>, reason: ArgumentFault) -> TypingError {
    build_bad_argument(call, op, reason)
}

/// Render [`ArgumentFault`] wording and construct [`TypingError::BadArgument`].
fn build_bad_argument(call: &Call, argument: OpName<'_>, reason: ArgumentFault) -> TypingError {
    let operation: &str = operation_name_text(&call.name).into();
    let wording = match reason {
        ArgumentFault::MatchingGraphEntities => FAULT_MATCHING_GRAPH_ENTITIES,
        ArgumentFault::MatchingGraphKeys => FAULT_MATCHING_GRAPH_KEYS,
        ArgumentFault::NumericGraphOrder => FAULT_NUMERIC_GRAPH_ORDER,
        ArgumentFault::MatchingStates => FAULT_MATCHING_STATES,
        ArgumentFault::Missing => FAULT_MISSING,
        ArgumentFault::ExpectedName => FAULT_EXPECTED_NAME,
        ArgumentFault::ExpectedNames => FAULT_EXPECTED_NAMES,
        ArgumentFault::ExpectedInput => FAULT_EXPECTED_INPUT,
        ArgumentFault::ExpectedMap => FAULT_EXPECTED_MAP,
        ArgumentFault::ExpectedSideAndColumn => FAULT_EXPECTED_SIDE_AND_COLUMN,
        ArgumentFault::ExpectedSide => FAULT_EXPECTED_SIDE,
        ArgumentFault::SameColumns => FAULT_SAME_COLUMNS,
        ArgumentFault::MatchingKeys => FAULT_MATCHING_KEYS,
        ArgumentFault::ExpectedDirection => FAULT_EXPECTED_DIRECTION,
        ArgumentFault::ExpectedBound => FAULT_EXPECTED_BOUND,
        ArgumentFault::ExpectedRows => FAULT_EXPECTED_ROWS,
        ArgumentFault::SiblingOverTree => FAULT_SIBLING_OVER_TREE,
        ArgumentFault::Undeclared => FAULT_UNDECLARED,
        ArgumentFault::NumbersAndParametersOnly => FAULT_NUMBERS_AND_PARAMETERS_ONLY,
        ArgumentFault::ExpectedTextColumn => FAULT_EXPECTED_TEXT_COLUMN,
        ArgumentFault::ExpectedTables => FAULT_EXPECTED_TABLES,
        ArgumentFault::ExpectedTextSets => FAULT_EXPECTED_TEXT_SETS,
        ArgumentFault::NoSuchOperation => FAULT_NO_SUCH_OPERATION,
        ArgumentFault::NotACall => FAULT_NOT_A_CALL,
    };
    TypingError::BadArgument {
        operation: WrittenText::from(operation.to_owned()),
        argument: WrittenText::from(argument.0.to_owned()),
        reason: WrittenText::from(wording.to_owned()),
        span: call.span,
    }
}
