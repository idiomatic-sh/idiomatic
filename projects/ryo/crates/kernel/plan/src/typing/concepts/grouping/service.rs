//! Typing for grouping, ordering, semantic rendering, and span projection calls.
use crate::typing::concepts::resolve::interface::ResolveServicePort;
use crate::typing::types::CallInputs;
use crate::typing::types::StepLabel;

use crate::typing::concepts::checks::interface::ChecksServicePort;

use super::interface::GroupingServicePort;
use crate::arguments::constants::{
    ARG_BY, ARG_CONTEXT, ARG_COUNT, ARG_DIGEST, ARG_DISTINCT, ARG_END, ARG_END_OUTPUT, ARG_FROM,
    ARG_KEYS, ARG_LITERALS, ARG_MAX_LINE, ARG_NODE, ARG_ORDER, ARG_OUTPUT, ARG_POSITION, ARG_RANK,
    ARG_SPAN, ARG_START, ARG_START_OUTPUT, ARG_STEP, ARG_TAB_WIDTH, ARG_TEXTS,
};
use crate::lower::errors::WrittenText;

use crate::typing::constants::RENDER_CONTEXTS;
use crate::typing::constants::{
    OP_GROUP_COUNT, OP_GROUP_DIGEST, OP_GROUP_MAX, OP_GROUP_MIN, OP_GROUP_ORDINAL,
};
use crate::typing::errors::TypingError;
use crate::typing::types::{
    ArgPresence, ColumnKey, NativeEdges, OpName, SlotName, TypedStep, TypingState, UniqueArgError,
};
use instrumentation::Instruments;
use ryo_operators::prepare::types::StepScope;
use ryo_ryoql::query_syntax::types::ArgumentValue;
use ryo_ryoql::query_syntax::types::Call;
use ryo_ryoql::query_tokens::types::StepName;
use ryo_table::table::types::CellKind;

/// Infer types for grouping, ordering, rendering and span operators.
#[derive(Debug)]
pub(super) struct GroupingService<I, ChecksOps, ResolveOps> {
    /// Shared reference and argument policies.
    inputs: CallInputs<ChecksOps, ResolveOps>,

    /// Shared with the typing service.
    instruments: I,
}

impl<ChecksOps: ChecksServicePort, ResolveOps: ResolveServicePort, I: Instruments>
    GroupingService<I, ChecksOps, ResolveOps>
{
    /// Bind the query's recorder and direct dependencies.
    pub(super) const fn new(checks: ChecksOps, resolve: ResolveOps, instruments: I) -> Self {
        Self {
            inputs: CallInputs { checks, resolve },
            instruments,
        }
    }
}

impl<ChecksOps: ChecksServicePort, ResolveOps: ResolveServicePort, I: Instruments>
    GroupingServicePort for GroupingService<I, ChecksOps, ResolveOps>
{
    /// Type `span-bounds`.
    fn type_span_bounds(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let point = concat!(module_path!(), stringify!(::type_span_bounds)).into();
        self.instruments.measure(point, || {
            self.inputs.checks.check_unique_args(
                call,
                &[
                    SlotName(ARG_FROM),
                    SlotName(ARG_SPAN),
                    SlotName(ARG_START_OUTPUT),
                    SlotName(ARG_END_OUTPUT),
                ],
                UniqueArgError::SpanBounds,
            )?;
            let mut from = self
                .inputs
                .resolve
                .call_input(state, call, SlotName(ARG_FROM))?;
            let span_name = self.inputs.checks.arg_word(call, SlotName(ARG_SPAN))?;
            let span =
                self.inputs
                    .checks
                    .find_column(&from.fields, ColumnKey(&span_name.0), call.span)?;
            if span.kind != CellKind::Span {
                return Err(TypingError::KindMismatch { span: call.span });
            }
            let start_out = self
                .inputs
                .checks
                .arg_word(call, SlotName(ARG_START_OUTPUT))?;
            let end_out = self
                .inputs
                .checks
                .arg_word(call, SlotName(ARG_END_OUTPUT))?;
            self.inputs.checks.ensure_new_column(
                &from.fields,
                ColumnKey(&start_out.0),
                call.span,
            )?;
            self.inputs
                .checks
                .ensure_new_column(&from.fields, ColumnKey(&end_out.0), call.span)?;
            if start_out == end_out {
                return Err(TypingError::DuplicateOutput {
                    name: WrittenText::from(end_out.0),
                    span: call.span,
                });
            }
            from.fields
                .push(self.inputs.checks.open_col(start_out, CellKind::Number));
            from.fields
                .push(self.inputs.checks.open_col(end_out, CellKind::Number));
            Ok(TypedStep {
                name: StepLabel::Named(name.clone()),
                fields: from.fields,
                scope: from.scope,
                native_edges: NativeEdges::Other,
            })
        })
    }

    /// Type `group-count`, `group-digest`, `group-min`, `group-max`, `group-ordinal`, and `order`.
    fn type_group_or_order(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        op: OpName<'_>,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let checks = &self.inputs.checks;
        let mut from = self
            .inputs
            .resolve
            .call_input(state, call, SlotName(ARG_FROM))?;
        let key_names = checks.arg_words(call, SlotName(ARG_KEYS))?;
        let mut key_cols = Vec::with_capacity(key_names.0.len());
        for key in &key_names.0 {
            key_cols.push(
                checks
                    .find_column(&from.fields, ColumnKey(&key.0), call.span)?
                    .clone(),
            );
        }
        checks.check_span_only_key(from.scope, &key_cols, state.span)?;
        let fields = match op.0 {
            OP_GROUP_COUNT => {
                if checks.has_call_arg(call, SlotName(ARG_DISTINCT)) == ArgPresence::Present {
                    let distinct_name = checks.arg_word(call, SlotName(ARG_DISTINCT))?;
                    let _distinct =
                        checks.find_column(&from.fields, ColumnKey(&distinct_name.0), call.span)?;
                }
                let count = checks.arg_word(call, SlotName(ARG_COUNT))?;
                checks.ensure_new_column(&key_cols, ColumnKey(&count.0), call.span)?;
                let mut out = key_cols.clone();
                out.push(checks.open_col(count, CellKind::Number));
                out
            }
            OP_GROUP_DIGEST => {
                let distinct_name = checks.arg_word(call, SlotName(ARG_DISTINCT))?;
                let _distinct =
                    checks.find_column(&from.fields, ColumnKey(&distinct_name.0), call.span)?;
                let digest = checks.arg_word(call, SlotName(ARG_DIGEST))?;
                let count = checks.arg_word(call, SlotName(ARG_COUNT))?;
                checks.ensure_new_column(&key_cols, ColumnKey(&digest.0), call.span)?;
                checks.ensure_new_column(&key_cols, ColumnKey(&count.0), call.span)?;
                if digest == count {
                    return Err(TypingError::DuplicateOutput {
                        name: WrittenText::from(count.0),
                        span: call.span,
                    });
                }
                let mut out = key_cols.clone();
                out.push(checks.open_col(digest, CellKind::Number));
                out.push(checks.open_col(count, CellKind::Number));
                out
            }
            OP_GROUP_MIN | OP_GROUP_MAX => {
                let ord = checks.arg_word(call, SlotName(ARG_ORDER))?;
                let ord_col = checks.find_column(&from.fields, ColumnKey(&ord.0), call.span)?;
                if ord_col.kind != CellKind::Number {
                    return Err(TypingError::OrderNotNumber {
                        operator: WrittenText::from(op.0.to_owned()),
                        column: WrittenText::from(ord.0),
                        span: call.span,
                    });
                }
                from.fields
            }
            OP_GROUP_ORDINAL => {
                let ord = checks.arg_word(call, SlotName(ARG_ORDER))?;
                let ord_col = checks.find_column(&from.fields, ColumnKey(&ord.0), call.span)?;
                if ord_col.kind != CellKind::Number {
                    return Err(TypingError::OrderNotNumber {
                        operator: WrittenText::from(op.0.to_owned()),
                        column: WrittenText::from(ord.0),
                        span: call.span,
                    });
                }
                let output = checks.arg_word(call, SlotName(ARG_OUTPUT))?;
                checks.ensure_new_column(&from.fields, ColumnKey(&output.0), call.span)?;
                from.fields.push(checks.open_col(output, CellKind::Number));
                from.fields
            }
            _ => {
                let pos_name = checks.arg_word(call, SlotName(ARG_POSITION))?;
                let _pos = checks.find_column(&from.fields, ColumnKey(&pos_name.0), call.span)?;
                let rank = checks.arg_word(call, SlotName(ARG_RANK))?;
                let step = checks.arg_word(call, SlotName(ARG_STEP))?;
                checks.ensure_new_column(&from.fields, ColumnKey(&rank.0), call.span)?;
                checks.ensure_new_column(&from.fields, ColumnKey(&step.0), call.span)?;
                let _by_arg = checks.find_arg(call, SlotName(ARG_BY))?;
                from.fields.push(checks.open_col(rank, CellKind::Number));
                from.fields.push(checks.open_col(step, CellKind::Number));
                from.fields
            }
        };
        let scope = checks.scope_from_keys(from.scope, &key_cols);
        Ok(TypedStep {
            name: StepLabel::Named(name.clone()),
            fields,
            scope,
            native_edges: NativeEdges::Other,
        })
    }

    /// Type `render-syntax`.
    fn type_render_syntax(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        self.inputs.checks.check_unique_args(
            call,
            &[
                SlotName(ARG_FROM),
                SlotName(ARG_NODE),
                SlotName(ARG_CONTEXT),
                SlotName(ARG_OUTPUT),
            ],
            UniqueArgError::Semantic,
        )?;
        let mut from = self
            .inputs
            .resolve
            .call_input(state, call, SlotName(ARG_FROM))?;
        if from.scope != StepScope::PerFile {
            return Err(TypingError::CrossFileSemantic { span: call.span });
        }
        let node_name = self.inputs.checks.arg_word(call, SlotName(ARG_NODE))?;
        let node =
            self.inputs
                .checks
                .find_column(&from.fields, ColumnKey(&node_name.0), call.span)?;
        if node.kind != CellKind::Node {
            return Err(TypingError::KindMismatch { span: call.span });
        }
        let context = self.inputs.checks.arg_word(call, SlotName(ARG_CONTEXT))?;
        if !RENDER_CONTEXTS.contains(&context.0.as_str()) {
            return Err(TypingError::InvalidSemanticLiteral { span: call.span });
        }
        let output = self.inputs.checks.arg_word(call, SlotName(ARG_OUTPUT))?;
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

    /// Type `fits-rendered`.
    fn type_fits_rendered(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        self.inputs.checks.check_unique_args(
            call,
            &[
                SlotName(ARG_FROM),
                SlotName(ARG_TEXTS),
                SlotName(ARG_LITERALS),
                SlotName(ARG_SPAN),
                SlotName(ARG_MAX_LINE),
                SlotName(ARG_TAB_WIDTH),
            ],
            UniqueArgError::Semantic,
        )?;
        let from = self
            .inputs
            .resolve
            .call_input(state, call, SlotName(ARG_FROM))?;
        if from.scope != StepScope::PerFile {
            return Err(TypingError::CrossFileSemantic { span: call.span });
        }
        let texts = self.inputs.checks.arg_words(call, SlotName(ARG_TEXTS))?;
        let literals = self.inputs.checks.arg_words(call, SlotName(ARG_LITERALS))?;
        if texts.0.is_empty() || literals.0.len() != texts.0.len() + 1 {
            return Err(TypingError::InvalidSemanticLiteral { span: call.span });
        }
        for col_name in &texts.0 {
            let col =
                self.inputs
                    .checks
                    .find_column(&from.fields, ColumnKey(&col_name.0), call.span)?;
            if col.kind != CellKind::Symbol {
                return Err(TypingError::KindMismatch { span: call.span });
            }
        }
        let span_name = self.inputs.checks.arg_word(call, SlotName(ARG_SPAN))?;
        let span_col =
            self.inputs
                .checks
                .find_column(&from.fields, ColumnKey(&span_name.0), call.span)?;
        if span_col.kind != CellKind::Span {
            return Err(TypingError::KindMismatch { span: call.span });
        }
        let ArgumentValue::Number(max_line) = &self
            .inputs
            .checks
            .find_arg(call, SlotName(ARG_MAX_LINE))?
            .value
        else {
            return Err(TypingError::InvalidSemanticLiteral { span: call.span });
        };
        let ArgumentValue::Number(tab_width) = &self
            .inputs
            .checks
            .find_arg(call, SlotName(ARG_TAB_WIDTH))?
            .value
        else {
            return Err(TypingError::InvalidSemanticLiteral { span: call.span });
        };
        if i64::from(*max_line) <= 0 || i64::from(*tab_width) <= 0 {
            return Err(TypingError::InvalidSemanticLiteral { span: call.span });
        }
        Ok(TypedStep {
            name: StepLabel::Named(name.clone()),
            fields: from.fields,
            scope: from.scope,
            native_edges: NativeEdges::Other,
        })
    }

    /// Type `span-between`.
    fn type_span_between(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        self.inputs.checks.check_unique_args(
            call,
            &[
                SlotName(ARG_FROM),
                SlotName(ARG_START),
                SlotName(ARG_END),
                SlotName(ARG_OUTPUT),
            ],
            UniqueArgError::Span,
        )?;
        let mut from = self
            .inputs
            .resolve
            .call_input(state, call, SlotName(ARG_FROM))?;
        if from.scope != StepScope::PerFile {
            return Err(TypingError::CrossFileSpan { span: call.span });
        }
        let start_name = self.inputs.checks.arg_word(call, SlotName(ARG_START))?;
        let end_name = self.inputs.checks.arg_word(call, SlotName(ARG_END))?;
        let start =
            self.inputs
                .checks
                .find_column(&from.fields, ColumnKey(&start_name.0), call.span)?;
        let end =
            self.inputs
                .checks
                .find_column(&from.fields, ColumnKey(&end_name.0), call.span)?;
        if start.kind != CellKind::Span || end.kind != CellKind::Span {
            return Err(TypingError::KindMismatch { span: call.span });
        }
        let output = self.inputs.checks.arg_word(call, SlotName(ARG_OUTPUT))?;
        self.inputs
            .checks
            .ensure_new_column(&from.fields, ColumnKey(&output.0), call.span)?;
        from.fields
            .push(self.inputs.checks.open_col(output, CellKind::Span));
        Ok(TypedStep {
            name: StepLabel::Named(name.clone()),
            fields: from.fields,
            scope: from.scope,
            native_edges: NativeEdges::Other,
        })
    }
}
