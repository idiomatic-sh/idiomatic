//! Typing for table reshaping operators: `project`, `extend`, `rows`, `rank`, `words`, `prefixes`, `capture`, `subtree-class`.
use crate::typing::concepts::resolve::interface::ResolveServicePort;
use crate::typing::types::CallInputs;
use crate::typing::types::StepLabel;

use crate::typing::concepts::checks::interface::ChecksServicePort;

use super::interface::ReshapeServicePort;
use crate::arguments::constants::{
    ARG_CAPTURES, ARG_COLUMN, ARG_COLUMNS, ARG_FROM, ARG_LABELS, ARG_LEAVES, ARG_OUTPUT, ARG_PATH,
    ARG_PATTERN, ARG_RELATION, ARG_SETS, ARG_TEXT, ARG_VALUES, ARG_WORD,
};

use crate::typing::constants::{
    OP_CAPTURE, OP_EXTEND, OP_PREFIXES, OP_PROJECT, OP_RANK, OP_ROWS, OP_WORDS,
};
use crate::typing::errors::TypingError;
use crate::typing::types::{
    ArgWord, ArgumentFault, ColumnKey, ColumnPresence, NativeEdges, OpName, SlotName, TypedStep,
    TypingState,
};
use instrumentation::Instruments;
use ryo_operators::prepare::types::StepScope;
use ryo_ryoql::query_syntax::types::ArgumentValue;
use ryo_ryoql::query_syntax::types::Call;
use ryo_ryoql::query_tokens::types::StepName;
use ryo_ryoql::ryo_ql_syntax::types::ParameterType;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::Count;

/// Derive the output schema for a table reshaping call.
#[derive(Debug)]
pub(super) struct ReshapeService<I, ChecksOps, ResolveOps> {
    /// Shared reference and argument policies.
    inputs: CallInputs<ChecksOps, ResolveOps>,

    /// Shared with the typing service.
    instruments: I,
}

impl<ChecksOps: ChecksServicePort, ResolveOps: ResolveServicePort, I: Instruments>
    ReshapeService<I, ChecksOps, ResolveOps>
{
    /// Bind the query's recorder and direct dependencies.
    pub(super) const fn new(checks: ChecksOps, resolve: ResolveOps, instruments: I) -> Self {
        Self {
            inputs: CallInputs { checks, resolve },
            instruments,
        }
    }
    /// Type `extend`.
    fn type_extend(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let mut from = self
            .inputs
            .resolve
            .call_input(state, call, SlotName(ARG_FROM))?;
        let ArgumentValue::Map(entries) = &self
            .inputs
            .checks
            .find_arg(call, SlotName(ARG_VALUES))?
            .value
        else {
            return Err(self.inputs.checks.bad_arg(
                call,
                SlotName(ARG_VALUES),
                ArgumentFault::ExpectedMap,
            ));
        };
        for entry in entries {
            let col_name_str: &str = entry.name.as_ref();
            let col_name = ArgWord(col_name_str.to_owned());
            self.inputs.checks.ensure_new_column(
                &from.fields,
                ColumnKey(&col_name.0),
                call.span,
            )?;
            let kind = match &entry.value {
                ArgumentValue::Number(_) => CellKind::Number,
                ArgumentValue::Text(_) | ArgumentValue::Word(_) => CellKind::Symbol,
                ArgumentValue::Parameter(param) => {
                    let param_name: &str = param.as_ref();
                    let declared = state
                        .query
                        .parameters
                        .iter()
                        .find(|decl| decl.name.as_ref() == param_name)
                        .ok_or_else(|| {
                            self.inputs.checks.bad_arg(
                                call,
                                SlotName(ARG_VALUES),
                                ArgumentFault::Undeclared,
                            )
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
                    return Err(self.inputs.checks.bad_arg(
                        call,
                        SlotName(ARG_VALUES),
                        ArgumentFault::NumbersAndParametersOnly,
                    ));
                }
            };
            from.fields
                .push(self.inputs.checks.open_col(col_name, kind));
        }
        Ok(TypedStep {
            name: StepLabel::Named(name.clone()),
            fields: from.fields,
            scope: from.scope,
            native_edges: NativeEdges::Other,
        })
    }
    /// Type `rows`.
    fn type_rows(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let col_names = self.inputs.checks.arg_words(call, SlotName(ARG_COLUMNS))?;
        let from_arg = self.inputs.checks.find_arg(call, SlotName(ARG_FROM))?;
        match &from_arg.value {
            ArgumentValue::List(rows) => {
                for (idx, row) in rows.iter().enumerate() {
                    if let ArgumentValue::List(cells) = row
                        && cells.len() != col_names.0.len()
                    {
                        return Err(TypingError::WrittenRowWidth {
                            row: Count::from(idx + 1),
                            expected: Count::from(col_names.0.len()),
                            found: Count::from(cells.len()),
                            span: call.span,
                        });
                    }
                }
            }
            ArgumentValue::Parameter(param) => {
                let param_name: &str = param.as_ref();
                let declared = state
                    .query
                    .parameters
                    .iter()
                    .find(|decl| decl.name.as_ref() == param_name)
                    .ok_or_else(|| {
                        self.inputs.checks.bad_arg(
                            call,
                            SlotName(ARG_FROM),
                            ArgumentFault::Undeclared,
                        )
                    })?;
                if declared.kind != ParameterType::Tables {
                    return Err(self.inputs.checks.bad_arg(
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
                return Err(self.inputs.checks.bad_arg(
                    call,
                    SlotName(ARG_FROM),
                    ArgumentFault::ExpectedRows,
                ));
            }
        }
        let fields = col_names
            .0
            .into_iter()
            .map(|col| self.inputs.checks.open_col(col, CellKind::Symbol))
            .collect();
        Ok(TypedStep {
            name: StepLabel::Named(name.clone()),
            fields,
            scope: StepScope::CrossFile,
            native_edges: NativeEdges::Other,
        })
    }
    /// Type `rank`.
    fn type_rank(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let mut from = self
            .inputs
            .resolve
            .call_input(state, call, SlotName(ARG_FROM))?;
        let col_name = self.inputs.checks.arg_word(call, SlotName(ARG_COLUMN))?;
        let col =
            self.inputs
                .checks
                .find_column(&from.fields, ColumnKey(&col_name.0), call.span)?;
        if !matches!(col.kind, CellKind::Symbol | CellKind::File) {
            return Err(self.inputs.checks.bad_arg(
                call,
                SlotName(ARG_COLUMN),
                ArgumentFault::ExpectedTextColumn,
            ));
        }
        if let ArgumentValue::Parameter(param) =
            &self.inputs.checks.find_arg(call, SlotName(ARG_SETS))?.value
        {
            let param_name: &str = param.as_ref();
            let declared = state
                .query
                .parameters
                .iter()
                .find(|decl| decl.name.as_ref() == param_name)
                .ok_or_else(|| {
                    self.inputs
                        .checks
                        .bad_arg(call, SlotName(ARG_SETS), ArgumentFault::Undeclared)
                })?;
            if declared.kind != ParameterType::TextSets {
                return Err(self.inputs.checks.bad_arg(
                    call,
                    SlotName(ARG_SETS),
                    ArgumentFault::ExpectedTextSets,
                ));
            }
        }
        let output = self.inputs.checks.arg_word(call, SlotName(ARG_OUTPUT))?;
        self.inputs
            .checks
            .ensure_new_column(&from.fields, ColumnKey(&output.0), call.span)?;
        from.fields
            .push(self.inputs.checks.open_col(output, CellKind::Number));
        Ok(TypedStep {
            name: StepLabel::Named(name.clone()),
            fields: from.fields,
            scope: from.scope,
            native_edges: NativeEdges::Other,
        })
    }
    /// Type `words` and `prefixes`, which validate a text input column and append one symbol column.
    fn type_text_append(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
        input_slot: SlotName,
        output_slot: SlotName,
    ) -> Result<TypedStep, TypingError> {
        let mut from = self
            .inputs
            .resolve
            .call_input(state, call, SlotName(ARG_FROM))?;
        let text_name = self.inputs.checks.arg_word(call, input_slot)?;
        let text_col =
            self.inputs
                .checks
                .find_column(&from.fields, ColumnKey(&text_name.0), call.span)?;
        if !matches!(text_col.kind, CellKind::Symbol | CellKind::File) {
            return Err(self.inputs.checks.bad_arg(
                call,
                input_slot,
                ArgumentFault::ExpectedTextColumn,
            ));
        }
        let output = self.inputs.checks.arg_word(call, output_slot)?;
        self.inputs
            .checks
            .ensure_new_column(&from.fields, ColumnKey(&output.0), call.span)?;
        from.fields
            .push(self.inputs.checks.open_col(output, CellKind::Symbol));
        Ok(TypedStep {
            name: StepLabel::Named(name.clone()),
            fields: from.fields,
            scope: from.scope,
            native_edges: NativeEdges::Other,
        })
    }
}

impl<ChecksOps: ChecksServicePort, ResolveOps: ResolveServicePort, I: Instruments>
    ReshapeServicePort for ReshapeService<I, ChecksOps, ResolveOps>
{
    /// Type `project`, `extend`, `rows`, `rank`, `words`, `prefixes`, `capture`, `subtree-class`.
    fn type_reshape(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        op: OpName<'_>,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let checks = &self.inputs.checks;
        let point = concat!(module_path!(), stringify!(::type_reshape)).into();
        self.instruments.measure(point, || match op.0 {
            OP_PROJECT => {
                let from = self
                    .inputs
                    .resolve
                    .call_input(state, call, SlotName(ARG_FROM))?;
                let col_names = checks.arg_words(call, SlotName(ARG_COLUMNS))?;
                let mut fields = Vec::with_capacity(col_names.0.len());
                for col in &col_names.0 {
                    fields.push(
                        checks
                            .find_column(&from.fields, ColumnKey(&col.0), call.span)?
                            .clone(),
                    );
                }
                checks.check_span_only_key(from.scope, &fields, state.span)?;
                let scope = if from.scope == StepScope::PerFile
                    && (checks.has_file_or_node(&fields) == ColumnPresence::Present
                        || checks.has_span(&fields) == ColumnPresence::Present
                        || checks.has_file_or_node(&from.fields) == ColumnPresence::Absent)
                {
                    StepScope::PerFile
                } else {
                    StepScope::CrossFile
                };
                Ok(TypedStep {
                    name: StepLabel::Named(name.clone()),
                    fields,
                    scope,
                    native_edges: NativeEdges::Other,
                })
            }
            OP_EXTEND => self.type_extend(state, name, call),
            OP_ROWS => self.type_rows(state, name, call),
            OP_RANK => self.type_rank(state, name, call),
            OP_WORDS => {
                self.type_text_append(state, name, call, SlotName(ARG_TEXT), SlotName(ARG_WORD))
            }
            OP_PREFIXES => {
                self.type_text_append(state, name, call, SlotName(ARG_TEXT), SlotName(ARG_OUTPUT))
            }
            OP_CAPTURE => {
                let mut from = self
                    .inputs
                    .resolve
                    .call_input(state, call, SlotName(ARG_FROM))?;
                let path_name = checks.arg_word(call, SlotName(ARG_PATH))?;
                let path_col =
                    checks.find_column(&from.fields, ColumnKey(&path_name.0), call.span)?;
                if !matches!(path_col.kind, CellKind::Symbol | CellKind::File) {
                    return Err(checks.bad_arg(
                        call,
                        SlotName(ARG_PATH),
                        ArgumentFault::ExpectedTextColumn,
                    ));
                }
                let _pattern = checks.arg_word(call, SlotName(ARG_PATTERN))?;
                for cap in checks.arg_words(call, SlotName(ARG_CAPTURES))?.0 {
                    checks.ensure_new_column(&from.fields, ColumnKey(&cap.0), call.span)?;
                    from.fields.push(checks.open_col(cap, CellKind::Symbol));
                }
                Ok(TypedStep {
                    name: StepLabel::Named(name.clone()),
                    fields: from.fields,
                    scope: from.scope,
                    native_edges: NativeEdges::Other,
                })
            }
            _ => {
                let mut from = self
                    .inputs
                    .resolve
                    .call_input(state, call, SlotName(ARG_FROM))?;
                let _rel = self
                    .inputs
                    .resolve
                    .call_input(state, call, SlotName(ARG_RELATION))?;
                let _labels = self
                    .inputs
                    .resolve
                    .call_input(state, call, SlotName(ARG_LABELS))?;
                let _leaves = self
                    .inputs
                    .resolve
                    .call_input(state, call, SlotName(ARG_LEAVES))?;
                let output = checks.arg_word(call, SlotName(ARG_OUTPUT))?;
                checks.ensure_new_column(&from.fields, ColumnKey(&output.0), call.span)?;
                from.fields.push(checks.open_col(output, CellKind::Number));
                Ok(TypedStep {
                    name: StepLabel::Named(name.clone()),
                    fields: from.fields,
                    scope: StepScope::CrossFile,
                    native_edges: NativeEdges::Other,
                })
            }
        })
    }
}
