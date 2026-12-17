//! Call operator dispatch plus set operations, `antijoin`, `as-of`, `ordered-match`, and `join`.
use crate::typing::concepts::resolve::interface::ResolveServicePort;

use crate::typing::concepts::checks::interface::ChecksServicePort;

use super::interface::CallsServicePort;
use crate::arguments::constants::{
    ARG_BOUND, ARG_LEFT, ARG_LEFT_ON, ARG_LEFT_ORDER, ARG_OUTPUT, ARG_RIGHT, ARG_RIGHT_ON,
    ARG_RIGHT_ORDER, BOUND_AFTER, BOUND_AT_OR_AFTER, BOUND_AT_OR_BEFORE, BOUND_BEFORE,
};
use crate::lower::errors::WrittenText;

use crate::typing::concepts::graph::interface::GraphServicePort;
use crate::typing::concepts::grouping::interface::GroupingServicePort;
use crate::typing::concepts::pattern_typing::interface::PatternTypingServicePort;
use crate::typing::concepts::reshape::interface::ReshapeServicePort;

use crate::typing::constants::OP_SELECT;
use crate::typing::constants::{
    OP_ANTIJOIN, OP_AS_OF, OP_AXIS, OP_CAPTURE, OP_CLOSURE, OP_CYCLES, OP_DIFFERENCE, OP_EXTEND,
    OP_FITS_RENDERED, OP_FOLLOW, OP_GROUP_COUNT, OP_GROUP_DIGEST, OP_GROUP_MAX, OP_GROUP_MIN,
    OP_GROUP_ORDINAL, OP_INTERSECTION, OP_JOIN, OP_ORDER, OP_ORDERED_DFS, OP_ORDERED_MATCH,
    OP_PREFIXES, OP_PROJECT, OP_RANK, OP_RENDER_SYNTAX, OP_REPLACE, OP_ROWS, OP_SOURCE_MATCHES,
    OP_SPAN_BETWEEN, OP_SPAN_BOUNDS, OP_SUBTREE_CLASS, OP_UNION, OP_WORDS, OP_WORKLIST,
};
use crate::typing::errors::TypingError;
use crate::typing::types::{
    ArgumentFault, ColumnKey, KindCompat, NativeEdges, OpName, SlotName, TypedStep, TypingState,
};
use instrumentation::Instruments;
use ryo_relations::description::types::ColumnDescription;
use ryo_ryoql::query_syntax::types::ArgumentValue;
use ryo_ryoql::query_syntax::types::Call;
use ryo_ryoql::query_tokens::types::StepName;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;

/// Dispatch operator calls and report their output columns.
#[derive(Debug)]
pub(super) struct CallsService<I, G, B, P, R, ChecksOps, ResolveOps> {
    /// Selected checks operations.
    checks: ChecksOps,
    /// Selected resolve operations.
    resolve: ResolveOps,

    /// Shared with the typing service.
    instruments: I,
    /// Validate pattern matching and replacement calls.
    patterns: P,
    /// Validate tree axes and graph traversals.
    graph: G,
    /// Check grouping, ordering, rendering and span calls.
    grouping: B,
    /// Derive column types and order for table reshaping operators.
    reshape: R,
}

impl<
    ChecksOps: ChecksServicePort,
    ResolveOps: ResolveServicePort,
    I: Instruments,
    G: GraphServicePort,
    B: GroupingServicePort,
    P: PatternTypingServicePort,
    R: ReshapeServicePort,
> CallsService<I, G, B, P, R, ChecksOps, ResolveOps>
{
    /// Bind the query's recorder and direct dependencies.
    pub(super) const fn new(
        checks: ChecksOps,
        resolve: ResolveOps,
        instruments: I,
        graph: G,
        grouping: B,
        patterns: P,
        reshape: R,
    ) -> Self {
        Self {
            checks,
            resolve,
            instruments,
            patterns,
            graph,
            grouping,
            reshape,
        }
    }
}

impl<
    ChecksOps: ChecksServicePort,
    ResolveOps: ResolveServicePort,
    I: Instruments,
    G: GraphServicePort,
    B: GroupingServicePort,
    P: PatternTypingServicePort,
    R: ReshapeServicePort,
> CallsServicePort for CallsService<I, G, B, P, R, ChecksOps, ResolveOps>
{
    /// Type an operator [`Call`] statement.
    fn type_call(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let point = concat!(module_path!(), stringify!(::type_call)).into();
        self.instruments.measure(point, || {
            let op: &str = call.name.as_ref();
            match op {
                OP_RENDER_SYNTAX => self.grouping.type_render_syntax(state, name, call),
                OP_FITS_RENDERED => self.grouping.type_fits_rendered(state, name, call),
                OP_SPAN_BETWEEN => self.grouping.type_span_between(state, name, call),
                OP_SPAN_BOUNDS => self.grouping.type_span_bounds(state, name, call),
                OP_SOURCE_MATCHES => self.patterns.type_source_matches(state, name, call),
                OP_REPLACE => self.patterns.type_replace(state, name, call),
                OP_UNION | OP_INTERSECTION | OP_DIFFERENCE => self.type_set_op(state, name, call),
                OP_ANTIJOIN => self.type_antijoin(state, name, call),
                OP_AS_OF | OP_ORDERED_MATCH | OP_JOIN => {
                    self.type_ordered_or_join(state, name, OpName(op), call)
                }
                OP_AXIS => self.graph.type_axis(state, name, call),
                OP_CLOSURE | OP_FOLLOW | OP_CYCLES => {
                    self.graph.type_edge_walk(state, name, OpName(op), call)
                }
                OP_ORDERED_DFS => self.graph.type_ordered_dfs(state, name, call),
                OP_WORKLIST => self.graph.type_worklist(state, name, call),
                OP_GROUP_COUNT | OP_GROUP_DIGEST | OP_GROUP_MIN | OP_GROUP_MAX
                | OP_GROUP_ORDINAL | OP_ORDER => {
                    self.grouping
                        .type_group_or_order(state, name, OpName(op), call)
                }
                OP_PROJECT | OP_EXTEND | OP_ROWS | OP_RANK | OP_WORDS | OP_PREFIXES
                | OP_CAPTURE | OP_SUBTREE_CLASS => {
                    self.reshape.type_reshape(state, name, OpName(op), call)
                }
                OP_SELECT => Err(self
                    .checks
                    .bad_op_arg(call, OpName(op), ArgumentFault::NotACall)),
                _ => Err(self
                    .checks
                    .bad_op_arg(call, OpName(op), ArgumentFault::NoSuchOperation)),
            }
        })
    }
}

impl<
    ChecksOps: ChecksServicePort,
    ResolveOps: ResolveServicePort,
    I: Instruments,
    G: GraphServicePort,
    B: GroupingServicePort,
    P: PatternTypingServicePort,
    R: ReshapeServicePort,
> CallsService<I, G, B, P, R, ChecksOps, ResolveOps>
{
    /// Type `union`, `intersection`, and `difference` (matching columns by name regardless of order).
    fn type_set_op(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let left = self.resolve.call_input(state, call, SlotName(ARG_LEFT))?;
        let right = self.resolve.call_input(state, call, SlotName(ARG_RIGHT))?;
        let same = left.fields.len() == right.fields.len()
            && left.fields.iter().all(|lhs| {
                right
                    .fields
                    .iter()
                    .any(|rhs| rhs.name == lhs.name && rhs.kind == lhs.kind)
            });
        if !same {
            return Err(self
                .checks
                .bad_arg(call, SlotName(ARG_RIGHT), ArgumentFault::SameColumns));
        }
        let input_scope = self.checks.join_scopes(left.scope, right.scope);
        self.checks
            .check_span_only_key(input_scope, &left.fields, state.span)?;
        let scope = self.checks.scope_from_keys(input_scope, &left.fields);
        Ok(TypedStep {
            name: Some(name.clone()),
            fields: left.fields,
            scope,
            native_edges: NativeEdges::Other,
        })
    }
    /// Type `antijoin`.
    fn type_antijoin(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let left = self.resolve.call_input(state, call, SlotName(ARG_LEFT))?;
        let right = self.resolve.call_input(state, call, SlotName(ARG_RIGHT))?;
        let left_on = self.checks.arg_words(call, SlotName(ARG_LEFT_ON))?;
        let right_on = self.checks.arg_words(call, SlotName(ARG_RIGHT_ON))?;
        if left_on.is_empty() || left_on.len() != right_on.len() {
            return Err(self.checks.bad_arg(
                call,
                SlotName(ARG_RIGHT_ON),
                ArgumentFault::MatchingKeys,
            ));
        }
        let mut key_cols = Vec::with_capacity(left_on.len());
        for (l_name, r_name) in left_on.iter().zip(&right_on) {
            let l_col = self
                .checks
                .find_column(&left.fields, ColumnKey(&l_name.0), call.span)?;
            let r_col = self
                .checks
                .find_column(&right.fields, ColumnKey(&r_name.0), call.span)?;
            if self.checks.kinds_equal_compatible(l_col.kind, r_col.kind)
                == KindCompat::Incompatible
            {
                return Err(TypingError::KindMismatch { span: call.span });
            }
            key_cols.push(l_col.clone());
        }
        let input_scope = self.checks.join_scopes(left.scope, right.scope);
        self.checks
            .check_span_only_key(input_scope, &key_cols, state.span)?;
        let scope = self.checks.scope_from_keys(input_scope, &key_cols);
        Ok(TypedStep {
            name: Some(name.clone()),
            fields: left.fields,
            scope,
            native_edges: NativeEdges::Other,
        })
    }
    /// Type `as-of`, `ordered-match`, and `join`.
    fn type_ordered_or_join(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        op: OpName<'_>,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let left = self.resolve.call_input(state, call, SlotName(ARG_LEFT))?;
        let right = self.resolve.call_input(state, call, SlotName(ARG_RIGHT))?;
        let left_on = self.checks.arg_words(call, SlotName(ARG_LEFT_ON))?;
        let right_on = self.checks.arg_words(call, SlotName(ARG_RIGHT_ON))?;
        if left_on.is_empty() || left_on.len() != right_on.len() {
            return Err(self.checks.bad_arg(
                call,
                SlotName(ARG_RIGHT_ON),
                ArgumentFault::MatchingKeys,
            ));
        }
        let mut key_cols = Vec::with_capacity(left_on.len());
        for (l_name, r_name) in left_on.iter().zip(&right_on) {
            let l_col = self
                .checks
                .find_column(&left.fields, ColumnKey(&l_name.0), call.span)?;
            let r_col = self
                .checks
                .find_column(&right.fields, ColumnKey(&r_name.0), call.span)?;
            if self.checks.kinds_equal_compatible(l_col.kind, r_col.kind)
                == KindCompat::Incompatible
            {
                return Err(TypingError::KindMismatch { span: call.span });
            }
            key_cols.push(l_col.clone());
        }
        if op.0 == OP_AS_OF || op.0 == OP_ORDERED_MATCH {
            let l_ord = self.checks.arg_word(call, SlotName(ARG_LEFT_ORDER))?;
            let r_ord = self.checks.arg_word(call, SlotName(ARG_RIGHT_ORDER))?;
            let l_col = self
                .checks
                .find_column(&left.fields, ColumnKey(&l_ord.0), call.span)?;
            if l_col.kind != CellKind::Number {
                return Err(TypingError::OrderNotNumber {
                    operator: WrittenText::from(op.0.to_owned()),
                    column: WrittenText::from(l_ord.0),
                    span: call.span,
                });
            }
            let r_col = self
                .checks
                .find_column(&right.fields, ColumnKey(&r_ord.0), call.span)?;
            if r_col.kind != CellKind::Number {
                return Err(TypingError::OrderNotNumber {
                    operator: WrittenText::from(op.0.to_owned()),
                    column: WrittenText::from(r_ord.0),
                    span: call.span,
                });
            }
        }
        if op.0 == OP_AS_OF {
            let bound = self.checks.arg_word(call, SlotName(ARG_BOUND))?;
            if !matches!(
                bound.0.as_str(),
                BOUND_BEFORE | BOUND_AT_OR_BEFORE | BOUND_AFTER | BOUND_AT_OR_AFTER
            ) {
                return Err(self.checks.bad_arg(
                    call,
                    SlotName(ARG_BOUND),
                    ArgumentFault::ExpectedBound,
                ));
            }
        }
        let fields = self.parse_join_output_map(call, &left.fields, &right.fields)?;
        let input_scope = self.checks.join_scopes(left.scope, right.scope);
        self.checks
            .check_span_only_key(input_scope, &key_cols, state.span)?;
        let scope = self.checks.scope_from_keys(input_scope, &key_cols);
        Ok(TypedStep {
            name: Some(name.clone()),
            fields,
            scope,
            native_edges: NativeEdges::Other,
        })
    }
    /// Parse the `output` map of `as-of`, `ordered-match`, or `join` into projected columns.
    fn parse_join_output_map(
        &self,
        call: &Call,
        left_fields: &[ColumnDescription],
        right_fields: &[ColumnDescription],
    ) -> Result<Vec<ColumnDescription>, TypingError> {
        let ArgumentValue::Map(entries) = &self.checks.find_arg(call, SlotName(ARG_OUTPUT))?.value
        else {
            return Err(self.checks.bad_arg(
                call,
                SlotName(ARG_OUTPUT),
                ArgumentFault::ExpectedMap,
            ));
        };
        let mut fields = Vec::with_capacity(entries.len());
        for entry in entries {
            let ArgumentValue::List(pair) = &entry.value else {
                return Err(self.checks.bad_arg(
                    call,
                    SlotName(ARG_OUTPUT),
                    ArgumentFault::ExpectedSideAndColumn,
                ));
            };
            let [first_val, second_val] = pair.as_slice() else {
                return Err(self.checks.bad_arg(
                    call,
                    SlotName(ARG_OUTPUT),
                    ArgumentFault::ExpectedSideAndColumn,
                ));
            };
            let side = self.checks.value_word(first_val).ok().ok_or_else(|| {
                self.checks.bad_arg(
                    call,
                    SlotName(ARG_OUTPUT),
                    ArgumentFault::ExpectedSideAndColumn,
                )
            })?;
            let col_name = self.checks.value_word(second_val).ok().ok_or_else(|| {
                self.checks.bad_arg(
                    call,
                    SlotName(ARG_OUTPUT),
                    ArgumentFault::ExpectedSideAndColumn,
                )
            })?;
            let src_fields = match side.0.as_str() {
                ARG_LEFT => left_fields,
                ARG_RIGHT => right_fields,
                _ => {
                    return Err(self.checks.bad_arg(
                        call,
                        SlotName(ARG_OUTPUT),
                        ArgumentFault::ExpectedSide,
                    ));
                }
            };
            let mut out_col = self
                .checks
                .find_column(src_fields, ColumnKey(&col_name.0), call.span)?
                .clone();
            let entry_name: &str = entry.name.as_ref();
            out_col.name = ColumnName::from(entry_name.to_owned());
            fields.push(out_col);
        }
        Ok(fields)
    }
}
