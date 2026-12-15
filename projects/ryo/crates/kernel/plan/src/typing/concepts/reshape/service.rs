//! Typing for table reshaping operators: `project`, `extend`, `rows`, `rank`, `words`, `prefixes`, `capture`, `subtree-class`.
use super::interface::ReshapeServicePort;
use crate::arguments::constants::{
    ARG_CAPTURES, ARG_COLUMN, ARG_COLUMNS, ARG_FROM, ARG_LABELS, ARG_LEAVES, ARG_OUTPUT, ARG_PATH,
    ARG_PATTERN, ARG_RELATION, ARG_SETS, ARG_TEXT, ARG_VALUES, ARG_WORD,
};
use crate::expansion::constants::{
    OP_CAPTURE, OP_EXTEND, OP_PREFIXES, OP_PROJECT, OP_RANK, OP_ROWS, OP_WORDS,
};
use crate::typing::concepts::checks::service as checks;
use crate::typing::concepts::resolve::service as resolve;
use crate::typing::errors::TypingError;
use crate::typing::types::{
    ArgWord, ArgumentFault, ColumnKey, ColumnPresence, NativeEdges, OpName, SlotName, TypedStep,
    TypingState,
};
use instrumentation::Instruments;
use ryo_operators::StepScope;
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax;
use ryo_ryoql::{ArgumentValue, Call, ParameterType, StepName};
use ryo_table::table::types::{CellKind, Count};

/// Derive the output schema for a table reshaping call.
#[derive(Debug)]
pub(super) struct ReshapeService<'i, I> {
    /// Shared with the typing service.
    instruments: &'i I,
}

impl<'i, I: Instruments> ReshapeService<'i, I> {
    /// Bind the query's recorder and direct dependencies.
    pub(super) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> ReshapeServicePort for ReshapeService<'_, I> {
    /// Type `project`, `extend`, `rows`, `rank`, `words`, `prefixes`, `capture`, `subtree-class`.
    fn type_reshape(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        op: OpName<'_>,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let point = concat!(module_path!(), stringify!(::type_reshape)).into();
        self.instruments.measure(point, || match op.0 {
            OP_PROJECT => {
                let from = resolve::call_input(state, call, SlotName(ARG_FROM))?;
                let col_names = checks::arg_words(call, SlotName(ARG_COLUMNS))?;
                let mut fields = Vec::with_capacity(col_names.len());
                for col in &col_names {
                    fields.push(
                        checks::find_column(&from.fields, ColumnKey(&col.0), call.span)?.clone(),
                    );
                }
                checks::check_span_only_key(from.scope, &fields, state.span)?;
                let scope = if from.scope == StepScope::PerFile
                    && (checks::has_file_or_node(&fields) == ColumnPresence::Present
                        || checks::has_span(&fields) == ColumnPresence::Present
                        || checks::has_file_or_node(&from.fields) == ColumnPresence::Absent)
                {
                    StepScope::PerFile
                } else {
                    StepScope::CrossFile
                };
                Ok(TypedStep {
                    name: Some(name.clone()),
                    fields,
                    scope,
                    native_edges: NativeEdges::Other,
                })
            }
            OP_EXTEND => type_extend(state, name, call),
            OP_ROWS => type_rows(state, name, call),
            OP_RANK => type_rank(state, name, call),
            OP_WORDS => type_text_append(state, name, call, SlotName(ARG_TEXT), SlotName(ARG_WORD)),
            OP_PREFIXES => {
                type_text_append(state, name, call, SlotName(ARG_TEXT), SlotName(ARG_OUTPUT))
            }
            OP_CAPTURE => {
                let mut from = resolve::call_input(state, call, SlotName(ARG_FROM))?;
                let path_name = checks::arg_word(call, SlotName(ARG_PATH))?;
                let path_col =
                    checks::find_column(&from.fields, ColumnKey(&path_name.0), call.span)?;
                if !matches!(path_col.kind, CellKind::Symbol | CellKind::File) {
                    return Err(checks::bad_arg(
                        call,
                        SlotName(ARG_PATH),
                        ArgumentFault::ExpectedTextColumn,
                    ));
                }
                let _pattern = checks::arg_word(call, SlotName(ARG_PATTERN))?;
                for cap in checks::arg_words(call, SlotName(ARG_CAPTURES))? {
                    checks::ensure_new_column(&from.fields, ColumnKey(&cap.0), call.span)?;
                    from.fields.push(checks::open_col(cap, CellKind::Symbol));
                }
                Ok(TypedStep {
                    name: Some(name.clone()),
                    fields: from.fields,
                    scope: from.scope,
                    native_edges: NativeEdges::Other,
                })
            }
            _ => {
                let mut from = resolve::call_input(state, call, SlotName(ARG_FROM))?;
                let _rel = resolve::call_input(state, call, SlotName(ARG_RELATION))?;
                let _labels = resolve::call_input(state, call, SlotName(ARG_LABELS))?;
                let _leaves = resolve::call_input(state, call, SlotName(ARG_LEAVES))?;
                let output = checks::arg_word(call, SlotName(ARG_OUTPUT))?;
                checks::ensure_new_column(&from.fields, ColumnKey(&output.0), call.span)?;
                from.fields.push(checks::open_col(output, CellKind::Number));
                Ok(TypedStep {
                    name: Some(name.clone()),
                    fields: from.fields,
                    scope: StepScope::CrossFile,
                    native_edges: NativeEdges::Other,
                })
            }
        })
    }
}

/// Type `extend`.
fn type_extend(
    state: &TypingState<'_>,
    name: &StepName,
    call: &Call,
) -> Result<TypedStep, TypingError> {
    let mut from = resolve::call_input(state, call, SlotName(ARG_FROM))?;
    let ArgumentValue::Map(entries) = &checks::find_arg(call, SlotName(ARG_VALUES))?.value else {
        return Err(checks::bad_arg(
            call,
            SlotName(ARG_VALUES),
            ArgumentFault::ExpectedMap,
        ));
    };
    for entry in entries {
        let col_name_str: &str = ryo_ql_syntax::argument_name_text(&entry.name).into();
        let col_name = ArgWord(col_name_str.to_owned());
        checks::ensure_new_column(&from.fields, ColumnKey(&col_name.0), call.span)?;
        let kind = match &entry.value {
            ArgumentValue::Number(_) => CellKind::Number,
            ArgumentValue::Text(_) | ArgumentValue::Word(_) => CellKind::Symbol,
            ArgumentValue::Parameter(param) => {
                let param_name: &str = ryo_ql_syntax::written_parameter_text(param).into();
                let declared = state
                    .query
                    .parameters
                    .iter()
                    .find(|decl| decl.name.as_ref() == param_name)
                    .ok_or_else(|| {
                        checks::bad_arg(call, SlotName(ARG_VALUES), ArgumentFault::Undeclared)
                    })?;
                match declared.kind {
                    ParameterType::Number => CellKind::Number,
                    ParameterType::Flag => CellKind::Flag,
                    ParameterType::Text
                    | ParameterType::Numbers
                    | ParameterType::Texts
                    | ParameterType::TextSets
                    | ParameterType::Tables => CellKind::Symbol,
                }
            }
            ArgumentValue::Step(_) | ArgumentValue::List(_) | ArgumentValue::Map(_) => {
                return Err(checks::bad_arg(
                    call,
                    SlotName(ARG_VALUES),
                    ArgumentFault::NumbersAndParametersOnly,
                ));
            }
        };
        from.fields.push(checks::open_col(col_name, kind));
    }
    Ok(TypedStep {
        name: Some(name.clone()),
        fields: from.fields,
        scope: from.scope,
        native_edges: NativeEdges::Other,
    })
}

/// Type `rows`.
fn type_rows(
    state: &TypingState<'_>,
    name: &StepName,
    call: &Call,
) -> Result<TypedStep, TypingError> {
    let col_names = checks::arg_words(call, SlotName(ARG_COLUMNS))?;
    let from_arg = checks::find_arg(call, SlotName(ARG_FROM))?;
    match &from_arg.value {
        ArgumentValue::List(rows) => {
            for (idx, row) in rows.iter().enumerate() {
                if let ArgumentValue::List(cells) = row
                    && cells.len() != col_names.len()
                {
                    return Err(TypingError::WrittenRowWidth {
                        row: Count::from(idx + 1),
                        expected: Count::from(col_names.len()),
                        found: Count::from(cells.len()),
                        span: call.span,
                    });
                }
            }
        }
        ArgumentValue::Parameter(param) => {
            let param_name: &str = ryo_ql_syntax::written_parameter_text(param).into();
            let declared = state
                .query
                .parameters
                .iter()
                .find(|decl| decl.name.as_ref() == param_name)
                .ok_or_else(|| {
                    checks::bad_arg(call, SlotName(ARG_FROM), ArgumentFault::Undeclared)
                })?;
            if declared.kind != ParameterType::Tables {
                return Err(checks::bad_arg(
                    call,
                    SlotName(ARG_FROM),
                    ArgumentFault::ExpectedTables,
                ));
            }
        }
        ArgumentValue::Text(_)
        | ArgumentValue::Number(_)
        | ArgumentValue::Word(_)
        | ArgumentValue::Step(_)
        | ArgumentValue::Map(_) => {
            return Err(checks::bad_arg(
                call,
                SlotName(ARG_FROM),
                ArgumentFault::ExpectedRows,
            ));
        }
    }
    let fields = col_names
        .into_iter()
        .map(|col| checks::open_col(col, CellKind::Symbol))
        .collect();
    Ok(TypedStep {
        name: Some(name.clone()),
        fields,
        scope: StepScope::CrossFile,
        native_edges: NativeEdges::Other,
    })
}

/// Type `rank`.
fn type_rank(
    state: &TypingState<'_>,
    name: &StepName,
    call: &Call,
) -> Result<TypedStep, TypingError> {
    let mut from = resolve::call_input(state, call, SlotName(ARG_FROM))?;
    let col_name = checks::arg_word(call, SlotName(ARG_COLUMN))?;
    let col = checks::find_column(&from.fields, ColumnKey(&col_name.0), call.span)?;
    if !matches!(col.kind, CellKind::Symbol | CellKind::File) {
        return Err(checks::bad_arg(
            call,
            SlotName(ARG_COLUMN),
            ArgumentFault::ExpectedTextColumn,
        ));
    }
    if let ArgumentValue::Parameter(param) = &checks::find_arg(call, SlotName(ARG_SETS))?.value {
        let param_name: &str = ryo_ql_syntax::written_parameter_text(param).into();
        let declared = state
            .query
            .parameters
            .iter()
            .find(|decl| decl.name.as_ref() == param_name)
            .ok_or_else(|| checks::bad_arg(call, SlotName(ARG_SETS), ArgumentFault::Undeclared))?;
        if declared.kind != ParameterType::TextSets {
            return Err(checks::bad_arg(
                call,
                SlotName(ARG_SETS),
                ArgumentFault::ExpectedTextSets,
            ));
        }
    }
    let output = checks::arg_word(call, SlotName(ARG_OUTPUT))?;
    checks::ensure_new_column(&from.fields, ColumnKey(&output.0), call.span)?;
    from.fields.push(checks::open_col(output, CellKind::Number));
    Ok(TypedStep {
        name: Some(name.clone()),
        fields: from.fields,
        scope: from.scope,
        native_edges: NativeEdges::Other,
    })
}

/// Type `words` and `prefixes`, which validate a text input column and append one symbol column.
fn type_text_append(
    state: &TypingState<'_>,
    name: &StepName,
    call: &Call,
    input_slot: SlotName,
    output_slot: SlotName,
) -> Result<TypedStep, TypingError> {
    let mut from = resolve::call_input(state, call, SlotName(ARG_FROM))?;
    let text_name = checks::arg_word(call, input_slot)?;
    let text_col = checks::find_column(&from.fields, ColumnKey(&text_name.0), call.span)?;
    if !matches!(text_col.kind, CellKind::Symbol | CellKind::File) {
        return Err(checks::bad_arg(
            call,
            input_slot,
            ArgumentFault::ExpectedTextColumn,
        ));
    }
    let output = checks::arg_word(call, output_slot)?;
    checks::ensure_new_column(&from.fields, ColumnKey(&output.0), call.span)?;
    from.fields.push(checks::open_col(output, CellKind::Symbol));
    Ok(TypedStep {
        name: Some(name.clone()),
        fields: from.fields,
        scope: from.scope,
        native_edges: NativeEdges::Other,
    })
}
