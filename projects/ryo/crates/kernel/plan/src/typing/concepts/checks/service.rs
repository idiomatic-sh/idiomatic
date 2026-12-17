//! Argument extraction, schema lookup, scope guards, and argument-fault builders for typing.
use super::interface::ChecksServicePort;
use super::interface::UnresolvedChecks;
use crate::lower::errors::WrittenText;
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
use crate::typing::types::{
    ArgPresence, ArgWord, ArgumentFault, ColumnKey, ColumnPresence, JoinSideAlias, KindCompat,
    OpName, SideColumn, SlotName, UniqueArgError,
};
use instrumentation::Instruments;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::prepare::types::StepScope;
use ryo_relations::description::types::ColumnDescription;
use ryo_relations::terms::types::Vocabulary;
use ryo_ryoql::query_syntax::types::Argument;
use ryo_ryoql::query_syntax::types::ArgumentValue;
use ryo_ryoql::query_syntax::types::Call;
use ryo_ryoql::query_syntax::types::ColumnReference;
use ryo_ryoql::query_tokens::types::QuerySpan;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;

/// Validate the emitted subject and keys against the output columns.
#[derive(Debug)]
pub(super) struct ChecksService<I> {
    /// Shared with the typing service.
    instruments: I,
}

impl<I: Instruments> ChecksService<I> {
    /// Bind the query's recorder and direct dependencies.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> ChecksServicePort for ChecksService<I> {
    fn resolve_col_ref<'f>(
        &self,
        span: QuerySpan,
        col_ref: &ColumnReference,
        fields: &'f [ColumnDescription],
        sides: &[SideColumn<'_>],
        known_aliases: &[JoinSideAlias<'_>],
    ) -> Result<&'f ColumnDescription, TypingError> {
        resolve_col_ref(span, col_ref, fields, sides, known_aliases)
    }
    fn kinds_equal_compatible(&self, left: CellKind, right: CellKind) -> KindCompat {
        kinds_equal_compatible(left, right)
    }
    fn check_span_only_key(
        &self,
        input_scope: StepScope,
        keys: &[ColumnDescription],
        span: QuerySpan,
    ) -> Result<(), TypingError> {
        check_span_only_key(input_scope, keys, span)
    }
    fn has_file_or_node(&self, fields: &[ColumnDescription]) -> ColumnPresence {
        has_file_or_node(fields)
    }
    fn has_span(&self, fields: &[ColumnDescription]) -> ColumnPresence {
        has_span(fields)
    }
    fn scope_from_keys(&self, input_scope: StepScope, keys: &[ColumnDescription]) -> StepScope {
        scope_from_keys(input_scope, keys)
    }
    fn join_scopes(&self, left: StepScope, right: StepScope) -> StepScope {
        join_scopes(left, right)
    }
    fn open_col(&self, name: ArgWord, kind: CellKind) -> ColumnDescription {
        open_col(name, kind)
    }
    fn alias_text<'v>(
        &self,
        alias: &'v SourceAlias,
    ) -> Result<JoinSideAlias<'v>, UnresolvedChecks> {
        alias_text(alias).ok_or(UnresolvedChecks)
    }
    fn find_column<'f>(
        &self,
        fields: &'f [ColumnDescription],
        name: ColumnKey<'_>,
        span: QuerySpan,
    ) -> Result<&'f ColumnDescription, TypingError> {
        find_column(fields, name, span)
    }
    fn ensure_new_column(
        &self,
        fields: &[ColumnDescription],
        name: ColumnKey<'_>,
        span: QuerySpan,
    ) -> Result<(), TypingError> {
        ensure_new_column(fields, name, span)
    }
    fn check_unique_args(
        &self,
        call: &Call,
        allowed: &[SlotName],
        error_kind: UniqueArgError,
    ) -> Result<(), TypingError> {
        check_unique_args(call, allowed, error_kind)
    }
    fn has_call_arg(&self, call: &Call, slot: SlotName) -> ArgPresence {
        has_call_arg(call, slot)
    }
    fn find_arg<'v>(&self, call: &'v Call, slot: SlotName) -> Result<&'v Argument, TypingError> {
        find_arg(call, slot)
    }
    fn value_word(&self, value: &ArgumentValue) -> Result<ArgWord, UnresolvedChecks> {
        value_word(value).ok_or(UnresolvedChecks)
    }
    fn arg_word(&self, call: &Call, slot: SlotName) -> Result<ArgWord, TypingError> {
        arg_word(call, slot)
    }
    fn arg_words(&self, call: &Call, slot: SlotName) -> Result<Vec<ArgWord>, TypingError> {
        arg_words(call, slot)
    }
    fn bad_arg(&self, call: &Call, slot: SlotName, reason: ArgumentFault) -> TypingError {
        bad_arg(call, slot, reason)
    }
    fn bad_op_arg(&self, call: &Call, op: OpName<'_>, reason: ArgumentFault) -> TypingError {
        self.bad_op_arg(call, op, reason)
    }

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

/// Render [`ArgumentFault`] wording and construct [`TypingError::BadArgument`].
fn build_bad_argument(call: &Call, argument: OpName<'_>, reason: ArgumentFault) -> TypingError {
    let operation: &str = call.name.as_ref();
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

/// Resolve a [`ColumnReference`] against single-source fields or join sides.
fn resolve_col_ref<'f>(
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
const fn kinds_equal_compatible(left: CellKind, right: CellKind) -> KindCompat {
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
fn check_span_only_key(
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
fn has_file_or_node(fields: &[ColumnDescription]) -> ColumnPresence {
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
fn has_span(fields: &[ColumnDescription]) -> ColumnPresence {
    if fields.iter().any(|col| col.kind == CellKind::Span) {
        ColumnPresence::Present
    } else {
        ColumnPresence::Absent
    }
}

/// Compute output scope from combined input scope and keying columns.
fn scope_from_keys(input_scope: StepScope, keys: &[ColumnDescription]) -> StepScope {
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
const fn join_scopes(left: StepScope, right: StepScope) -> StepScope {
    if matches!(left, StepScope::CrossFile) || matches!(right, StepScope::CrossFile) {
        StepScope::CrossFile
    } else {
        StepScope::PerFile
    }
}

/// Construct an open-vocabulary [`ColumnDescription`].
fn open_col(name: ArgWord, kind: CellKind) -> ColumnDescription {
    ColumnDescription {
        name: ColumnName::from(name.0),
        kind,
        words: Vocabulary::Open,
    }
}

/// Extract an optional borrowed alias wrapper.
fn alias_text(alias: &SourceAlias) -> Option<JoinSideAlias<'_>> {
    match alias {
        SourceAlias::Unwritten => None,
        SourceAlias::Written(name) => Some(JoinSideAlias(name.as_ref())),
    }
}

/// Find a column by name or return [`TypingError::UnknownColumn`].
fn find_column<'f>(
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
fn ensure_new_column(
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
fn check_unique_args(
    call: &Call,
    allowed: &[SlotName],
    error_kind: UniqueArgError,
) -> Result<(), TypingError> {
    for (idx, arg) in call.arguments.iter().enumerate() {
        let name: &str = arg.name.as_ref();
        let repeated = call.arguments.iter().take(idx).any(|earlier| {
            let earlier_name: &str = earlier.name.as_ref();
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
fn has_call_arg(call: &Call, slot: SlotName) -> ArgPresence {
    if call.arguments.iter().any(|arg| {
        let name: &str = arg.name.as_ref();
        name == slot.0
    }) {
        ArgPresence::Present
    } else {
        ArgPresence::Absent
    }
}

/// Find the last occurrence of argument `slot` in `call` or return `BadArgument(Missing)`.
fn find_arg(call: &Call, slot: SlotName) -> Result<&Argument, TypingError> {
    call.arguments
        .iter()
        .rev()
        .find(|arg| {
            let name: &str = arg.name.as_ref();
            name == slot.0
        })
        .ok_or_else(|| bad_arg(call, slot, ArgumentFault::Missing))
}

/// Extract a single text/word spelling from an [`ArgumentValue`].
fn value_word(value: &ArgumentValue) -> Option<ArgWord> {
    let text: &str = match value {
        ArgumentValue::Text(lit) => lit.as_ref(),
        ArgumentValue::Word(word) => word.as_ref(),
        ArgumentValue::Step(step) => step.0.as_ref(),
        ArgumentValue::Number(_)
        | ArgumentValue::Parameter(_)
        | ArgumentValue::List(_)
        | ArgumentValue::Map(_) => return None,
    };
    Some(ArgWord(text.to_owned()))
}

/// Read a single word/text argument from `call`.
fn arg_word(call: &Call, slot: SlotName) -> Result<ArgWord, TypingError> {
    let arg = find_arg(call, slot)?;
    value_word(&arg.value).ok_or_else(|| bad_arg(call, slot, ArgumentFault::ExpectedName))
}

/// Read a list of word/text arguments from `call`.
fn arg_words(call: &Call, slot: SlotName) -> Result<Vec<ArgWord>, TypingError> {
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
fn bad_arg(call: &Call, slot: SlotName, reason: ArgumentFault) -> TypingError {
    build_bad_argument(call, OpName(slot.0), reason)
}

impl<I: Instruments> ChecksService<I> {
    /// Build [`TypingError::BadArgument`] when the argument name is the operator name itself.
    fn bad_op_arg(&self, call: &Call, op: OpName<'_>, reason: ArgumentFault) -> TypingError {
        build_bad_argument(call, op, reason)
    }
}
