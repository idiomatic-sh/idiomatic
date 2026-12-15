//! Typing for tree axis, edge traversal (`closure`/`follow`/`cycles`), `ordered-dfs`, and `worklist`.

use super::interface::GraphServicePort;
use crate::expansion::constants::{
    ARG_AFTER, ARG_BEFORE, ARG_DESTINATION, ARG_DIRECTION, ARG_DOMAIN, ARG_EDGE, ARG_EDGES,
    ARG_FROM, ARG_KEYS, ARG_LATTICE, ARG_LOWER, ARG_ORDER, ARG_OUTPUT, ARG_RELATION, ARG_ROOT,
    ARG_SOURCE, ARG_STATE, ARG_UPPER, DIR_ANCESTOR, DIR_CHILD, DIR_DEEP, DIR_DESCENDANT,
    DIR_NEAREST_ANCESTOR, DIR_NEXT_SIBLING, DIR_PARENT, DIR_PREVIOUS_SIBLING, OP_CYCLES,
};
use crate::typing::concepts::checks::service::{
    arg_word, arg_words, bad_arg, check_span_only_key, ensure_new_column, find_column,
    has_call_arg, join_scopes, open_col, scope_from_keys,
};
use crate::typing::concepts::resolve::service::call_input;
use crate::typing::constants::{COL_CHILD, COL_ID, COL_PARENT, COL_RELATED};
use crate::typing::errors::TypingError;
use crate::typing::types::ArgumentFault;
use crate::typing::types::{
    ArgPresence, ArgWord, ColumnKey, NativeEdges, OpName, SlotName, TypedStep, TypingState,
};
use instrumentation::Instruments;
use ryo_operators::StepScope;
use ryo_ryoql::{Call, StepName};
use ryo_table::table::types::CellKind;

/// Infer column types for tree axes and graph traversals.
#[derive(Debug)]
pub(super) struct GraphService<'i, I> {
    /// Shared with the typing service.
    instruments: &'i I,
}

impl<'i, I: Instruments> GraphService<'i, I> {
    /// Bind the query's recorder and direct dependencies.
    pub(super) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> GraphServicePort for GraphService<'_, I> {
    /// Type `axis`.
    fn type_axis(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError> {
        let point = concat!(module_path!(), stringify!(::type_axis)).into();
        self.instruments.measure(point, || {
            let mut from = call_input(state, call, SlotName(ARG_FROM))?;
            let relation = call_input(state, call, SlotName(ARG_RELATION))?;
            let domain = call_input(state, call, SlotName(ARG_DOMAIN))?;
            let dir = arg_word(call, SlotName(ARG_DIRECTION))?;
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
                return Err(bad_arg(
                    call,
                    SlotName(ARG_DIRECTION),
                    ArgumentFault::ExpectedDirection,
                ));
            }
            if matches!(dir.0.as_str(), DIR_PREVIOUS_SIBLING | DIR_NEXT_SIBLING)
                && relation.native_edges != NativeEdges::Native
            {
                return Err(bad_arg(
                    call,
                    SlotName(ARG_RELATION),
                    ArgumentFault::SiblingOverTree,
                ));
            }
            let _from_id = find_column(&from.fields, ColumnKey(COL_ID), call.span)?;
            let _domain_id = find_column(&domain.fields, ColumnKey(COL_ID), call.span)?;
            let _rel_parent = find_column(&relation.fields, ColumnKey(COL_PARENT), call.span)?;
            let _rel_child = find_column(&relation.fields, ColumnKey(COL_CHILD), call.span)?;
            ensure_new_column(&from.fields, ColumnKey(COL_RELATED), call.span)?;
            from.fields
                .push(open_col(ArgWord(COL_RELATED.to_owned()), CellKind::Node));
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
        let edges = call_input(state, call, SlotName(ARG_EDGES))?;
        let src_name = arg_word(call, SlotName(ARG_SOURCE))?;
        let dst_name = arg_word(call, SlotName(ARG_DESTINATION))?;
        let src = find_column(&edges.fields, ColumnKey(&src_name.0), call.span)?;
        let dst = find_column(&edges.fields, ColumnKey(&dst_name.0), call.span)?;
        if src.kind != dst.kind {
            return Err(TypingError::MixedVertices { span: state.span });
        }
        let mut out = Vec::new();
        if op.0 != OP_CYCLES && has_call_arg(call, SlotName(ARG_KEYS)) == ArgPresence::Present {
            for key in arg_words(call, SlotName(ARG_KEYS))? {
                ensure_new_column(&out, ColumnKey(&key.0), call.span)?;
                out.push(find_column(&edges.fields, ColumnKey(&key.0), call.span)?.clone());
            }
        }
        out.push(src.clone());
        out.push(dst.clone());
        check_span_only_key(edges.scope, &out, state.span)?;
        let scope = scope_from_keys(edges.scope, &out);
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
        let from = call_input(state, call, SlotName(ARG_FROM))?;
        let edges = call_input(state, call, SlotName(ARG_EDGES))?;
        let root_name = arg_word(call, SlotName(ARG_ROOT))?;
        let src_name = arg_word(call, SlotName(ARG_SOURCE))?;
        let dst_name = arg_word(call, SlotName(ARG_DESTINATION))?;
        let order_name = arg_word(call, SlotName(ARG_ORDER))?;
        let edge_name = arg_word(call, SlotName(ARG_EDGE))?;
        let root = find_column(&from.fields, ColumnKey(&root_name.0), call.span)?;
        let src = find_column(&edges.fields, ColumnKey(&src_name.0), call.span)?;
        let dst = find_column(&edges.fields, ColumnKey(&dst_name.0), call.span)?;
        let order = find_column(&edges.fields, ColumnKey(&order_name.0), call.span)?;
        let edge = find_column(&edges.fields, ColumnKey(&edge_name.0), call.span)?;
        if root.kind != src.kind || root.kind != dst.kind {
            return Err(bad_arg(
                call,
                SlotName(ARG_ROOT),
                ArgumentFault::MatchingGraphEntities,
            ));
        }
        if order.kind != CellKind::Number {
            return Err(bad_arg(
                call,
                SlotName(ARG_ORDER),
                ArgumentFault::NumericGraphOrder,
            ));
        }
        let mut fields = Vec::new();
        if has_call_arg(call, SlotName(ARG_KEYS)) == ArgPresence::Present {
            for key in arg_words(call, SlotName(ARG_KEYS))? {
                let root_key = find_column(&from.fields, ColumnKey(&key.0), call.span)?;
                let edge_key = find_column(&edges.fields, ColumnKey(&key.0), call.span)?;
                if root_key.kind != edge_key.kind {
                    return Err(bad_arg(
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
        let output = arg_word(call, SlotName(ARG_OUTPUT))?;
        ensure_new_column(&fields, ColumnKey(&output.0), call.span)?;
        fields.push(open_col(output, CellKind::Number));
        let input_scope = join_scopes(from.scope, edges.scope);
        check_span_only_key(input_scope, &fields, state.span)?;
        let scope = scope_from_keys(input_scope, &fields);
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
        let from = call_input(state, call, SlotName(ARG_FROM))?;
        let edges = call_input(state, call, SlotName(ARG_EDGES))?;
        let lattice = call_input(state, call, SlotName(ARG_LATTICE))?;
        let root_name = arg_word(call, SlotName(ARG_ROOT))?;
        let state_name = arg_word(call, SlotName(ARG_STATE))?;
        let src_name = arg_word(call, SlotName(ARG_SOURCE))?;
        let dst_name = arg_word(call, SlotName(ARG_DESTINATION))?;
        let order_name = arg_word(call, SlotName(ARG_ORDER))?;
        let before_name = arg_word(call, SlotName(ARG_BEFORE))?;
        let after_name = arg_word(call, SlotName(ARG_AFTER))?;
        let lower_name = arg_word(call, SlotName(ARG_LOWER))?;
        let upper_name = arg_word(call, SlotName(ARG_UPPER))?;
        let root = find_column(&from.fields, ColumnKey(&root_name.0), call.span)?;
        let state_col = find_column(&from.fields, ColumnKey(&state_name.0), call.span)?;
        let src = find_column(&edges.fields, ColumnKey(&src_name.0), call.span)?;
        let dst = find_column(&edges.fields, ColumnKey(&dst_name.0), call.span)?;
        let order = find_column(&edges.fields, ColumnKey(&order_name.0), call.span)?;
        let before = find_column(&edges.fields, ColumnKey(&before_name.0), call.span)?;
        let after = find_column(&edges.fields, ColumnKey(&after_name.0), call.span)?;
        let lower = find_column(&lattice.fields, ColumnKey(&lower_name.0), call.span)?;
        let upper = find_column(&lattice.fields, ColumnKey(&upper_name.0), call.span)?;
        let entity = root.kind;
        if src.kind != entity || dst.kind != entity {
            return Err(bad_arg(
                call,
                SlotName(ARG_ROOT),
                ArgumentFault::MatchingGraphEntities,
            ));
        }
        if order.kind != CellKind::Number {
            return Err(bad_arg(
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
            return Err(bad_arg(
                call,
                SlotName(ARG_STATE),
                ArgumentFault::MatchingStates,
            ));
        }
        let mut fields = Vec::new();
        if has_call_arg(call, SlotName(ARG_KEYS)) == ArgPresence::Present {
            for key in arg_words(call, SlotName(ARG_KEYS))? {
                let root_key = find_column(&from.fields, ColumnKey(&key.0), call.span)?;
                let edge_key = find_column(&edges.fields, ColumnKey(&key.0), call.span)?;
                if root_key.kind != edge_key.kind {
                    return Err(bad_arg(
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
        let output = arg_word(call, SlotName(ARG_OUTPUT))?;
        ensure_new_column(&fields, ColumnKey(&output.0), call.span)?;
        fields.push(open_col(output, state_kind));
        let input_scope = join_scopes(join_scopes(from.scope, edges.scope), lattice.scope);
        check_span_only_key(input_scope, &fields, state.span)?;
        let scope = scope_from_keys(input_scope, &fields);
        Ok(TypedStep {
            name: Some(name.clone()),
            fields,
            scope,
            native_edges: NativeEdges::Other,
        })
    }
}
