//! Typing for tree axis, edge traversal (`closure`/`follow`/`cycles`), `ordered-dfs`, and `worklist`.
use crate::typing::concepts::resolve::interface::ResolveServicePort;

use crate::typing::concepts::checks::interface::ChecksServicePort;

use super::interface::GraphServicePort;
use crate::arguments::constants::{
    ARG_AFTER, ARG_BEFORE, ARG_DESTINATION, ARG_DIRECTION, ARG_DOMAIN, ARG_EDGE, ARG_EDGES,
    ARG_FROM, ARG_KEYS, ARG_LATTICE, ARG_LOWER, ARG_ORDER, ARG_OUTPUT, ARG_RELATION, ARG_ROOT,
    ARG_SOURCE, ARG_STATE, ARG_UPPER, DIR_ANCESTOR, DIR_CHILD, DIR_DEEP, DIR_DESCENDANT,
    DIR_NEAREST_ANCESTOR, DIR_NEXT_SIBLING, DIR_PARENT, DIR_PREVIOUS_SIBLING,
};

use crate::typing::constants::OP_CYCLES;
use crate::typing::constants::{COL_CHILD, COL_ID, COL_PARENT, COL_RELATED};
use crate::typing::errors::TypingError;
use crate::typing::types::{
    ArgPresence, ArgWord, ArgumentFault, ColumnKey, NativeEdges, OpName, SlotName, TypedStep,
    TypingState,
};
use instrumentation::Instruments;
use ryo_operators::prepare::types::StepScope;
use ryo_ryoql::query_syntax::types::Call;
use ryo_ryoql::query_tokens::types::StepName;
use ryo_table::table::types::CellKind;

/// Infer column types for tree axes and graph traversals.
#[derive(Debug)]
pub(super) struct GraphService<I, ChecksOps, ResolveOps> {
    /// Selected checks operations.
    checks: ChecksOps,
    /// Selected resolve operations.
    resolve: ResolveOps,

    /// Shared with the typing service.
    instruments: I,
}

impl<ChecksOps: ChecksServicePort, ResolveOps: ResolveServicePort, I: Instruments>
    GraphService<I, ChecksOps, ResolveOps>
{
    /// Bind the query's recorder and direct dependencies.
    pub(super) const fn new(checks: ChecksOps, resolve: ResolveOps, instruments: I) -> Self {
        Self {
            checks,
            resolve,
            instruments,
        }
    }
}

impl<ChecksOps: ChecksServicePort, ResolveOps: ResolveServicePort, I: Instruments> GraphServicePort
    for GraphService<I, ChecksOps, ResolveOps>
{
    /// Type `axis`.
    fn type_axis(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let point = concat!(module_path!(), stringify!(::type_axis)).into();
        self.instruments.measure(point, || {
            let mut from = self.resolve.call_input(state, call, SlotName(ARG_FROM))?;
            let relation = self
                .resolve
                .call_input(state, call, SlotName(ARG_RELATION))?;
            let domain = self.resolve.call_input(state, call, SlotName(ARG_DOMAIN))?;
            let dir = self.checks.arg_word(call, SlotName(ARG_DIRECTION))?;
            if !matches!(
                dir.0.as_str(),
                DIR_PARENT
                    | DIR_CHILD
                    | DIR_ANCESTOR
                    | DIR_DESCENDANT
                    | DIR_NEAREST_ANCESTOR
                    | DIR_DEEP
                    | DIR_PREVIOUS_SIBLING
                    | DIR_NEXT_SIBLING
            ) {
                return Err(self.checks.bad_arg(
                    call,
                    SlotName(ARG_DIRECTION),
                    ArgumentFault::ExpectedDirection,
                ));
            }
            if matches!(dir.0.as_str(), DIR_PREVIOUS_SIBLING | DIR_NEXT_SIBLING)
                && relation.native_edges != NativeEdges::Native
            {
                return Err(self.checks.bad_arg(
                    call,
                    SlotName(ARG_RELATION),
                    ArgumentFault::SiblingOverTree,
                ));
            }
            let _from_id = self
                .checks
                .find_column(&from.fields, ColumnKey(COL_ID), call.span)?;
            let _domain_id =
                self.checks
                    .find_column(&domain.fields, ColumnKey(COL_ID), call.span)?;
            let _rel_parent =
                self.checks
                    .find_column(&relation.fields, ColumnKey(COL_PARENT), call.span)?;
            let _rel_child =
                self.checks
                    .find_column(&relation.fields, ColumnKey(COL_CHILD), call.span)?;
            self.checks
                .ensure_new_column(&from.fields, ColumnKey(COL_RELATED), call.span)?;
            from.fields.push(
                self.checks
                    .open_col(ArgWord(COL_RELATED.to_owned()), CellKind::Node),
            );
            let scope = if from.scope == StepScope::PerFile
                && relation.scope == StepScope::PerFile
                && domain.scope == StepScope::PerFile
            {
                StepScope::PerFile
            } else {
                StepScope::CrossFile
            };
            Ok(TypedStep {
                name: Some(name.clone()),
                fields: from.fields,
                scope,
                native_edges: NativeEdges::Other,
            })
        })
    }

    /// Type `closure`, `follow`, and `cycles`.
    fn type_edge_walk(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        op: OpName<'_>,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let edges = self.resolve.call_input(state, call, SlotName(ARG_EDGES))?;
        let src_name = self.checks.arg_word(call, SlotName(ARG_SOURCE))?;
        let dst_name = self.checks.arg_word(call, SlotName(ARG_DESTINATION))?;
        let src = self
            .checks
            .find_column(&edges.fields, ColumnKey(&src_name.0), call.span)?;
        let dst = self
            .checks
            .find_column(&edges.fields, ColumnKey(&dst_name.0), call.span)?;
        if src.kind != dst.kind {
            return Err(TypingError::MixedVertices { span: state.span });
        }
        let mut out = Vec::new();
        if op.0 != OP_CYCLES
            && self.checks.has_call_arg(call, SlotName(ARG_KEYS)) == ArgPresence::Present
        {
            for key in self.checks.arg_words(call, SlotName(ARG_KEYS))? {
                self.checks
                    .ensure_new_column(&out, ColumnKey(&key.0), call.span)?;
                out.push(
                    self.checks
                        .find_column(&edges.fields, ColumnKey(&key.0), call.span)?
                        .clone(),
                );
            }
        }
        out.push(src.clone());
        out.push(dst.clone());
        self.checks
            .check_span_only_key(edges.scope, &out, state.span)?;
        let scope = self.checks.scope_from_keys(edges.scope, &out);
        Ok(TypedStep {
            name: Some(name.clone()),
            fields: out,
            scope,
            native_edges: NativeEdges::Other,
        })
    }

    /// Type `ordered-dfs`.
    fn type_ordered_dfs(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let from = self.resolve.call_input(state, call, SlotName(ARG_FROM))?;
        let edges = self.resolve.call_input(state, call, SlotName(ARG_EDGES))?;
        let root_name = self.checks.arg_word(call, SlotName(ARG_ROOT))?;
        let src_name = self.checks.arg_word(call, SlotName(ARG_SOURCE))?;
        let dst_name = self.checks.arg_word(call, SlotName(ARG_DESTINATION))?;
        let order_name = self.checks.arg_word(call, SlotName(ARG_ORDER))?;
        let edge_name = self.checks.arg_word(call, SlotName(ARG_EDGE))?;
        let root = self
            .checks
            .find_column(&from.fields, ColumnKey(&root_name.0), call.span)?;
        let src = self
            .checks
            .find_column(&edges.fields, ColumnKey(&src_name.0), call.span)?;
        let dst = self
            .checks
            .find_column(&edges.fields, ColumnKey(&dst_name.0), call.span)?;
        let order = self
            .checks
            .find_column(&edges.fields, ColumnKey(&order_name.0), call.span)?;
        let edge = self
            .checks
            .find_column(&edges.fields, ColumnKey(&edge_name.0), call.span)?;
        if root.kind != src.kind || root.kind != dst.kind {
            return Err(self.checks.bad_arg(
                call,
                SlotName(ARG_ROOT),
                ArgumentFault::MatchingGraphEntities,
            ));
        }
        if order.kind != CellKind::Number {
            return Err(self.checks.bad_arg(
                call,
                SlotName(ARG_ORDER),
                ArgumentFault::NumericGraphOrder,
            ));
        }
        let mut fields = Vec::new();
        if self.checks.has_call_arg(call, SlotName(ARG_KEYS)) == ArgPresence::Present {
            for key in self.checks.arg_words(call, SlotName(ARG_KEYS))? {
                let root_key =
                    self.checks
                        .find_column(&from.fields, ColumnKey(&key.0), call.span)?;
                let edge_key =
                    self.checks
                        .find_column(&edges.fields, ColumnKey(&key.0), call.span)?;
                if root_key.kind != edge_key.kind {
                    return Err(self.checks.bad_arg(
                        call,
                        SlotName(ARG_KEYS),
                        ArgumentFault::MatchingGraphKeys,
                    ));
                }
                fields.push(root_key.clone());
            }
        }
        for col in [root, src, dst, edge] {
            fields.push(col.clone());
        }
        let output = self.checks.arg_word(call, SlotName(ARG_OUTPUT))?;
        self.checks
            .ensure_new_column(&fields, ColumnKey(&output.0), call.span)?;
        fields.push(self.checks.open_col(output, CellKind::Number));
        let input_scope = self.checks.join_scopes(from.scope, edges.scope);
        self.checks
            .check_span_only_key(input_scope, &fields, state.span)?;
        let scope = self.checks.scope_from_keys(input_scope, &fields);
        Ok(TypedStep {
            name: Some(name.clone()),
            fields,
            scope,
            native_edges: NativeEdges::Other,
        })
    }

    /// Type `worklist`.
    fn type_worklist(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let from = self.resolve.call_input(state, call, SlotName(ARG_FROM))?;
        let edges = self.resolve.call_input(state, call, SlotName(ARG_EDGES))?;
        let lattice = self
            .resolve
            .call_input(state, call, SlotName(ARG_LATTICE))?;
        let root_name = self.checks.arg_word(call, SlotName(ARG_ROOT))?;
        let state_name = self.checks.arg_word(call, SlotName(ARG_STATE))?;
        let src_name = self.checks.arg_word(call, SlotName(ARG_SOURCE))?;
        let dst_name = self.checks.arg_word(call, SlotName(ARG_DESTINATION))?;
        let order_name = self.checks.arg_word(call, SlotName(ARG_ORDER))?;
        let before_name = self.checks.arg_word(call, SlotName(ARG_BEFORE))?;
        let after_name = self.checks.arg_word(call, SlotName(ARG_AFTER))?;
        let lower_name = self.checks.arg_word(call, SlotName(ARG_LOWER))?;
        let upper_name = self.checks.arg_word(call, SlotName(ARG_UPPER))?;
        let root = self
            .checks
            .find_column(&from.fields, ColumnKey(&root_name.0), call.span)?;
        let state_col =
            self.checks
                .find_column(&from.fields, ColumnKey(&state_name.0), call.span)?;
        let src = self
            .checks
            .find_column(&edges.fields, ColumnKey(&src_name.0), call.span)?;
        let dst = self
            .checks
            .find_column(&edges.fields, ColumnKey(&dst_name.0), call.span)?;
        let order = self
            .checks
            .find_column(&edges.fields, ColumnKey(&order_name.0), call.span)?;
        let before =
            self.checks
                .find_column(&edges.fields, ColumnKey(&before_name.0), call.span)?;
        let after = self
            .checks
            .find_column(&edges.fields, ColumnKey(&after_name.0), call.span)?;
        let lower =
            self.checks
                .find_column(&lattice.fields, ColumnKey(&lower_name.0), call.span)?;
        let upper =
            self.checks
                .find_column(&lattice.fields, ColumnKey(&upper_name.0), call.span)?;
        let entity = root.kind;
        if src.kind != entity || dst.kind != entity {
            return Err(self.checks.bad_arg(
                call,
                SlotName(ARG_ROOT),
                ArgumentFault::MatchingGraphEntities,
            ));
        }
        if order.kind != CellKind::Number {
            return Err(self.checks.bad_arg(
                call,
                SlotName(ARG_ORDER),
                ArgumentFault::NumericGraphOrder,
            ));
        }
        let state_kind = state_col.kind;
        if before.kind != state_kind
            || after.kind != state_kind
            || lower.kind != state_kind
            || upper.kind != state_kind
        {
            return Err(self.checks.bad_arg(
                call,
                SlotName(ARG_STATE),
                ArgumentFault::MatchingStates,
            ));
        }
        let mut fields = Vec::new();
        if self.checks.has_call_arg(call, SlotName(ARG_KEYS)) == ArgPresence::Present {
            for key in self.checks.arg_words(call, SlotName(ARG_KEYS))? {
                let root_key =
                    self.checks
                        .find_column(&from.fields, ColumnKey(&key.0), call.span)?;
                let edge_key =
                    self.checks
                        .find_column(&edges.fields, ColumnKey(&key.0), call.span)?;
                if root_key.kind != edge_key.kind {
                    return Err(self.checks.bad_arg(
                        call,
                        SlotName(ARG_KEYS),
                        ArgumentFault::MatchingGraphKeys,
                    ));
                }
                fields.push(root_key.clone());
            }
        }
        for col in [root, src, dst, order, before] {
            fields.push(col.clone());
        }
        let output = self.checks.arg_word(call, SlotName(ARG_OUTPUT))?;
        self.checks
            .ensure_new_column(&fields, ColumnKey(&output.0), call.span)?;
        fields.push(self.checks.open_col(output, state_kind));
        let input_scope = self.checks.join_scopes(
            self.checks.join_scopes(from.scope, edges.scope),
            lattice.scope,
        );
        self.checks
            .check_span_only_key(input_scope, &fields, state.span)?;
        let scope = self.checks.scope_from_keys(input_scope, &fields);
        Ok(TypedStep {
            name: Some(name.clone()),
            fields,
            scope,
            native_edges: NativeEdges::Other,
        })
    }
}
