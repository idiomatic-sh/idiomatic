//! Iterative O(N) Pass-2 lowering from validated `Selector` arenas into canonical `QueryClause` and `QuerySpec`.

use super::super::types::{
    AdjacencyIndex, FoldStage, IndexedEdge, LoweredLineTree, LoweredSelectorClause,
    LoweredShapeTree, NormalizedRootSelector, PartitionedAutoConds, PartitionedFileConds,
    PartitionedLineConds, SelectBuildFrame, SelectFoldOutcome, SelfCapture, VisitState,
};
use super::{clause_validate, fold, graph};
use crate::query_builder::schema::LineEdgeAxis;
use crate::query_builder::schema::{
    AutoAnchor, CaptureBinding, ContextEdge, EmitExtent, FileAnchor, LineAnchor, LineEdge,
    QueryClause, QueryEdgeKeySpec, RuleArm, Shape,
};
use crate::query_builder::types::{CaptureName, FileTest, LineScope, SuppressionPolicy};
use crate::query_builder::types::{
    ContextAxis, ContextPath, FactCondition, FactExpr, KindSelection, LexicalTest, NodeTest,
};
use crate::select::constants::{MAX_ARENA_DEPTH, MAX_ARENA_NODES, ROOT_CAPTURE};
use crate::select::errors::ArenaLowerError;
use crate::select::types::{
    ArenaEdge, EmitTarget, InlineJoin, Selector, Stage, StepKey, StepNode, VarBinding,
};
use rustc_hash::FxHashSet;
use ryo_relations::table::types::Count;
use std::mem;

/// Group arena edges by `owner` node index into an owned deterministic O(N + E log E) CSR adjacency index.
fn build_adjacency(node_count: Count, edges: Vec<ArenaEdge>) -> AdjacencyIndex {
    let mut indexed: Vec<IndexedEdge> = edges
        .into_iter()
        .enumerate()
        .map(|(ord, edge)| IndexedEdge {
            owner: edge.owner,
            ordinal: Count(ord),
            edge,
        })
        .collect();
    indexed.sort_unstable_by_key(|item| (item.owner, item.ordinal));
    let mut counts = vec![0_usize; node_count.0];
    let mut sorted = Vec::with_capacity(indexed.len());
    for item in indexed {
        if let Some(slot) = counts.get_mut(item.owner.0) {
            *slot += 1_usize;
        }
        sorted.push(item.edge);
    }
    let mut offsets = Vec::with_capacity(node_count.0 + 1_usize);
    let mut running = 0_usize;
    offsets.push(Count::ZERO);
    for degree in counts {
        running += degree;
        offsets.push(Count(running));
    }
    AdjacencyIndex {
        edges: sorted,
        offsets,
    }
}

/// Resolve the `CaptureBinding` for `node_idx`: only referenced captures allocate a slot.
fn resolve_node_binding(
    node_idx: Count,
    node: &StepNode,
    used_caps: &FxHashSet<CaptureName>,
) -> CaptureBinding {
    if let VarBinding::Bound(var) = node.binding {
        let cap = graph::format_var_capture(var);
        if used_caps.contains(&cap) {
            return CaptureBinding::Named(cap);
        }
    }
    if node_idx == Count::ZERO {
        let root_cap = CaptureName::from(ROOT_CAPTURE);
        if used_caps.contains(&root_cap) {
            return CaptureBinding::Named(root_cap);
        }
    }
    CaptureBinding::Anonymous
}

/// Convert one `InlineJoin` into a lexical line join test.
fn to_lexical_join(join: InlineJoin) -> LexicalTest {
    LexicalTest::Join {
        other: graph::format_var_capture(join.other),
        other_prop: join.other_prop,
        self_prop: join.self_prop,
        comparison: join.comparison,
    }
}

/// Convert one `InlineJoin` into an auto AST join test.
fn to_auto_join(join: InlineJoin) -> NodeTest {
    NodeTest::Join {
        other: graph::format_var_capture(join.other),
        other_prop: join.other_prop,
        self_prop: join.self_prop,
        comparison: join.comparison,
    }
}

/// Resolve the primary capture name for `selector`'s `EmitTarget`.
fn resolve_primary_name(selector: &Selector, used_caps: &FxHashSet<CaptureName>) -> CaptureName {
    match &selector.emit_target {
        EmitTarget::Root | EmitTarget::First | EmitTarget::FullLine => {
            if let Some(root) = selector.arena.nodes.first()
                && let VarBinding::Bound(var) = root.binding
            {
                let cap = graph::format_var_capture(var);
                if used_caps.contains(&cap) {
                    return cap;
                }
            }
            CaptureName::from(ROOT_CAPTURE)
        }
        EmitTarget::Var(v)
        | EmitTarget::FirstVar(v)
        | EmitTarget::LineVar(v)
        | EmitTarget::Span(v, _)
        | EmitTarget::Bounds { primary: v, .. }
        | EmitTarget::Keyed { primary: v, .. } => graph::format_var_capture(*v),
    }
}

/// Partition one plain line node's `conds` into folded `LexicalTest`s and residual `FactCondition`s.
fn partition_line_conds(
    stage: FoldStage,
    self_cap: &SelfCapture,
    conds: Vec<FactCondition>,
    mut tests: Vec<LexicalTest>,
    mut residual: Vec<FactCondition>,
) -> Result<PartitionedLineConds, ArenaLowerError> {
    for cond in conds {
        let outcome = match self_cap {
            SelfCapture::Named(cap) => fold::try_fold_self_cond(stage, cap, &cond),
            SelfCapture::None => SelectFoldOutcome::Residual,
        };
        match outcome {
            SelectFoldOutcome::Auto(auto_test) => {
                tests.push(fold::auto_test_to_lexical(auto_test)?);
            }
            SelectFoldOutcome::File(_) | SelectFoldOutcome::Residual => residual.push(cond),
        }
    }
    Ok(PartitionedLineConds { tests, residual })
}

/// Partition one regex-captured line node's `conds` without folding `FactProperty::Text`.
fn partition_captured_line_conds(
    stage: FoldStage,
    self_cap: &SelfCapture,
    conds: Vec<FactCondition>,
    mut tests: Vec<LexicalTest>,
    mut residual: Vec<FactCondition>,
) -> Result<PartitionedLineConds, ArenaLowerError> {
    for cond in conds {
        let outcome = match self_cap {
            SelfCapture::Named(cap) => fold::try_fold_captured_self_cond(stage, cap, &cond),
            SelfCapture::None => SelectFoldOutcome::Residual,
        };
        match outcome {
            SelectFoldOutcome::Auto(auto_test) => {
                tests.push(fold::auto_test_to_lexical(auto_test)?);
            }
            SelectFoldOutcome::File(_) | SelectFoldOutcome::Residual => residual.push(cond),
        }
    }
    Ok(PartitionedLineConds { tests, residual })
}

/// Partition one plain file node's `conds` into folded `FileTest`s and residual `FactCondition`s.
fn partition_file_conds(
    stage: FoldStage,
    self_cap: &SelfCapture,
    conds: Vec<FactCondition>,
    mut tests: Vec<FileTest>,
    mut residual: Vec<FactCondition>,
) -> PartitionedFileConds {
    for cond in conds {
        let outcome = match self_cap {
            SelfCapture::Named(cap) => fold::try_fold_self_cond(stage, cap, &cond),
            SelfCapture::None => SelectFoldOutcome::Residual,
        };
        match outcome {
            SelectFoldOutcome::File(file_test) => tests.push(file_test),
            SelectFoldOutcome::Auto(_) | SelectFoldOutcome::Residual => residual.push(cond),
        }
    }
    PartitionedFileConds { tests, residual }
}

/// Partition one regex-captured file node's `conds` without folding `FactProperty::Text`.
fn partition_captured_file_conds(
    stage: FoldStage,
    self_cap: &SelfCapture,
    conds: Vec<FactCondition>,
    mut tests: Vec<FileTest>,
    mut residual: Vec<FactCondition>,
) -> PartitionedFileConds {
    for cond in conds {
        let outcome = match self_cap {
            SelfCapture::Named(cap) => fold::try_fold_captured_self_cond(stage, cap, &cond),
            SelfCapture::None => SelectFoldOutcome::Residual,
        };
        match outcome {
            SelectFoldOutcome::File(file_test) => tests.push(file_test),
            SelectFoldOutcome::Auto(_) | SelectFoldOutcome::Residual => residual.push(cond),
        }
    }
    PartitionedFileConds { tests, residual }
}

/// Partition one plain AST node's `conds` into folded `NodeTest`s and residual `FactCondition`s.
fn partition_auto_conds(
    stage: FoldStage,
    self_cap: &SelfCapture,
    conds: Vec<FactCondition>,
    mut tests: Vec<NodeTest>,
    mut residual: Vec<FactCondition>,
) -> PartitionedAutoConds {
    for cond in conds {
        let outcome = match self_cap {
            SelfCapture::Named(cap) => fold::try_fold_self_cond(stage, cap, &cond),
            SelfCapture::None => SelectFoldOutcome::Residual,
        };
        match outcome {
            SelectFoldOutcome::Auto(auto_test) => tests.push(auto_test),
            SelectFoldOutcome::File(_) | SelectFoldOutcome::Residual => residual.push(cond),
        }
    }
    PartitionedAutoConds { tests, residual }
}

/// Partition one regex-captured AST node's `conds` without folding `FactProperty::Text`.
fn partition_captured_auto_conds(
    stage: FoldStage,
    self_cap: &SelfCapture,
    conds: Vec<FactCondition>,
    mut tests: Vec<NodeTest>,
    mut residual: Vec<FactCondition>,
) -> PartitionedAutoConds {
    for cond in conds {
        let outcome = match self_cap {
            SelfCapture::Named(cap) => fold::try_fold_captured_self_cond(stage, cap, &cond),
            SelfCapture::None => SelectFoldOutcome::Residual,
        };
        match outcome {
            SelectFoldOutcome::Auto(auto_test) => tests.push(auto_test),
            SelectFoldOutcome::File(_) | SelectFoldOutcome::Residual => residual.push(cond),
        }
    }
    PartitionedAutoConds { tests, residual }
}

/// Convert any `NodeTest`s attached via wildcard `Branch` targets into `LexicalTest`s on a line node.
fn append_converted_line_tests(
    auto_tests: Vec<NodeTest>,
    mut line_tests: Vec<LexicalTest>,
) -> Result<Vec<LexicalTest>, ArenaLowerError> {
    for test in auto_tests {
        line_tests.push(fold::auto_test_to_lexical(test)?);
    }
    Ok(line_tests)
}

/// Lower a `Stage::Line` arena iteratively into a `LineAnchor` tree with native `LineEdge`s.
fn lower_line_tree(
    mut root_scope: LineScope,
    mut nodes: Vec<StepNode>,
    adj: AdjacencyIndex,
    used_caps: &FxHashSet<CaptureName>,
    captured_nodes: &FxHashSet<Count>,
) -> Result<LoweredLineTree, ArenaLowerError> {
    let node_count = nodes.len();
    let mut visited = vec![VisitState::Unvisited; node_count];
    let Some(root_visit) = visited.first_mut() else {
        return Err(ArenaLowerError::InvalidArena);
    };
    *root_visit = VisitState::Visiting;
    let Some(&root_start) = adj.offsets.first() else {
        return Err(ArenaLowerError::InvalidArena);
    };
    let mut visited_count = 1_usize;
    let mut residual_conds = Vec::new();
    let mut edge_stack: Vec<LineEdge> = Vec::with_capacity(adj.edges.len());
    let mut stack = vec![SelectBuildFrame {
        node_idx: Count::ZERO,
        depth: Count::ZERO,
        next_edge: root_start,
        edge_base: Count::ZERO,
    }];
    loop {
        let Some(top) = stack.last_mut() else {
            return Err(ArenaLowerError::InvalidArena);
        };
        let Some(&end) = adj.offsets.get(top.node_idx.0 + 1_usize) else {
            return Err(ArenaLowerError::InvalidArena);
        };
        if top.next_edge.0 < end.0 {
            let next_depth = top.depth.0 + 1_usize;
            if next_depth > MAX_ARENA_DEPTH {
                return Err(ArenaLowerError::BudgetExceeded);
            }
            let edge_idx = top.next_edge.0;
            top.next_edge.0 += 1_usize;
            let Some(edge) = adj.edges.get(edge_idx) else {
                return Err(ArenaLowerError::InvalidArena);
            };
            let Some(state) = visited.get_mut(edge.target.0) else {
                return Err(ArenaLowerError::InvalidArena);
            };
            if *state != VisitState::Unvisited {
                return Err(ArenaLowerError::CyclicArena);
            }
            *state = VisitState::Visiting;
            visited_count += 1_usize;
            if visited_count > MAX_ARENA_NODES {
                return Err(ArenaLowerError::BudgetExceeded);
            }
            let Some(&child_start) = adj.offsets.get(edge.target.0) else {
                return Err(ArenaLowerError::InvalidArena);
            };
            stack.push(SelectBuildFrame {
                node_idx: edge.target,
                depth: Count(next_depth),
                next_edge: child_start,
                edge_base: Count(edge_stack.len()),
            });
            continue;
        }
        let Some(finished) = stack.pop() else {
            return Err(ArenaLowerError::InvalidArena);
        };
        if let Some(state) = visited.get_mut(finished.node_idx.0) {
            *state = VisitState::Visited;
        }
        let built_edges = edge_stack.split_off(finished.edge_base.0);
        let Some(slot) = nodes.get_mut(finished.node_idx.0) else {
            return Err(ArenaLowerError::InvalidArena);
        };
        let node = mem::replace(slot, graph::blank_node(KindSelection::Any));
        let bind = resolve_node_binding(finished.node_idx, &node, used_caps);
        let self_cap = clause_validate::node_self_capture(finished.node_idx, &node);
        let scope = if finished.node_idx == Count::ZERO {
            mem::replace(&mut root_scope, LineScope::Any)
        } else {
            LineScope::Any
        };
        let tests = append_converted_line_tests(node.auto_tests, node.line_tests)?;
        let PartitionedLineConds {
            mut tests,
            residual,
        } = if captured_nodes.contains(&finished.node_idx) {
            partition_captured_line_conds(
                FoldStage::Line,
                &self_cap,
                node.conds,
                tests,
                residual_conds,
            )?
        } else {
            partition_line_conds(
                FoldStage::Line,
                &self_cap,
                node.conds,
                tests,
                residual_conds,
            )?
        };
        residual_conds = residual;
        tests.extend(node.joins.into_iter().map(to_lexical_join));
        let anchor = LineAnchor {
            scope,
            tests,
            edges: built_edges,
            bind,
        };
        let Some(parent) = stack.last() else {
            return Ok(LoweredLineTree {
                root: anchor,
                residual_conds,
            });
        };
        let completed_edge_idx = parent.next_edge.0.saturating_sub(1_usize);
        let Some(meta) = adj.edges.get(completed_edge_idx) else {
            return Err(ArenaLowerError::InvalidArena);
        };
        let axis = match meta.axis {
            ContextAxis::Prev => LineEdgeAxis::Prev,
            ContextAxis::Next => LineEdgeAxis::Next,
            ContextAxis::Field(_)
            | ContextAxis::Child
            | ContextAxis::Parent
            | ContextAxis::Contains
            | ContextAxis::Ancestor
            | ContextAxis::Nearest
            | ContextAxis::After
            | ContextAxis::Before
            | ContextAxis::Prior
            | ContextAxis::Leading
            | ContextAxis::Declaration
            | ContextAxis::Shadowed => {
                return Err(ArenaLowerError::InvalidLineEdge);
            }
        };
        edge_stack.push(LineEdge {
            axis,
            seal: meta.seal,
            target: Box::new(anchor),
        });
    }
}

/// Lower a `GlobOnly`, `Contents`, or `Ast` arena iteratively into a canonical `Shape` tree.
fn lower_shape_tree(
    stage: &Stage,
    mut nodes: Vec<StepNode>,
    mut adj: AdjacencyIndex,
    used_caps: &FxHashSet<CaptureName>,
    captured_nodes: &FxHashSet<Count>,
) -> Result<LoweredShapeTree, ArenaLowerError> {
    let node_count = nodes.len();
    let mut visited = vec![VisitState::Unvisited; node_count];
    let Some(root_visit) = visited.first_mut() else {
        return Err(ArenaLowerError::InvalidArena);
    };
    *root_visit = VisitState::Visiting;
    let Some(&root_start) = adj.offsets.first() else {
        return Err(ArenaLowerError::InvalidArena);
    };
    let mut visited_count = 1_usize;
    let mut residual_conds = Vec::new();
    let mut edge_stack: Vec<ContextEdge> = Vec::with_capacity(adj.edges.len());
    let mut stack = vec![SelectBuildFrame {
        node_idx: Count::ZERO,
        depth: Count::ZERO,
        next_edge: root_start,
        edge_base: Count::ZERO,
    }];
    loop {
        let Some(top) = stack.last_mut() else {
            return Err(ArenaLowerError::InvalidArena);
        };
        let Some(&end) = adj.offsets.get(top.node_idx.0 + 1_usize) else {
            return Err(ArenaLowerError::InvalidArena);
        };
        if top.next_edge.0 < end.0 {
            let next_depth = top.depth.0 + 1_usize;
            if next_depth > MAX_ARENA_DEPTH {
                return Err(ArenaLowerError::BudgetExceeded);
            }
            let edge_idx = top.next_edge.0;
            top.next_edge.0 += 1_usize;
            let Some(edge) = adj.edges.get(edge_idx) else {
                return Err(ArenaLowerError::InvalidArena);
            };
            let Some(state) = visited.get_mut(edge.target.0) else {
                return Err(ArenaLowerError::InvalidArena);
            };
            if *state != VisitState::Unvisited {
                return Err(ArenaLowerError::CyclicArena);
            }
            *state = VisitState::Visiting;
            visited_count += 1_usize;
            if visited_count > MAX_ARENA_NODES {
                return Err(ArenaLowerError::BudgetExceeded);
            }
            let Some(&child_start) = adj.offsets.get(edge.target.0) else {
                return Err(ArenaLowerError::InvalidArena);
            };
            stack.push(SelectBuildFrame {
                node_idx: edge.target,
                depth: Count(next_depth),
                next_edge: child_start,
                edge_base: Count(edge_stack.len()),
            });
            continue;
        }
        let Some(finished) = stack.pop() else {
            return Err(ArenaLowerError::InvalidArena);
        };
        if let Some(state) = visited.get_mut(finished.node_idx.0) {
            *state = VisitState::Visited;
        }
        let built_edges = edge_stack.split_off(finished.edge_base.0);
        let Some(slot) = nodes.get_mut(finished.node_idx.0) else {
            return Err(ArenaLowerError::InvalidArena);
        };
        let node = mem::replace(slot, graph::blank_node(KindSelection::Any));
        let bind = resolve_node_binding(finished.node_idx, &node, used_caps);
        let self_cap = clause_validate::node_self_capture(finished.node_idx, &node);
        let node_stage = clause_validate::effective_node_stage(stage, finished.node_idx);
        let shape = if finished.node_idx == Count::ZERO
            && matches!(stage, Stage::GlobOnly | Stage::Contents)
        {
            let PartitionedFileConds {
                tests: file_tests,
                residual,
            } = if captured_nodes.contains(&finished.node_idx) {
                partition_captured_file_conds(
                    node_stage,
                    &self_cap,
                    node.conds,
                    node.file_tests,
                    residual_conds,
                )
            } else {
                partition_file_conds(
                    node_stage,
                    &self_cap,
                    node.conds,
                    node.file_tests,
                    residual_conds,
                )
            };
            residual_conds = residual;
            Shape::File(Box::new(FileAnchor {
                tests: file_tests,
                edges: built_edges,
                bind,
            }))
        } else {
            let PartitionedAutoConds {
                tests: mut auto_tests,
                residual,
            } = if captured_nodes.contains(&finished.node_idx) {
                partition_captured_auto_conds(
                    node_stage,
                    &self_cap,
                    node.conds,
                    node.auto_tests,
                    residual_conds,
                )
            } else {
                partition_auto_conds(
                    node_stage,
                    &self_cap,
                    node.conds,
                    node.auto_tests,
                    residual_conds,
                )
            };
            residual_conds = residual;
            auto_tests.extend(node.joins.into_iter().map(to_auto_join));
            Shape::Auto(Box::new(AutoAnchor {
                auto_kinds: node.kinds,
                auto_tests,
                auto_edges: built_edges,
                auto_bind: bind,
            }))
        };
        let Some(parent) = stack.last() else {
            return Ok(LoweredShapeTree {
                root: shape,
                residual_conds,
            });
        };
        let completed_edge_idx = parent.next_edge.0.saturating_sub(1_usize);
        let Some(meta) = adj.edges.get_mut(completed_edge_idx) else {
            return Err(ArenaLowerError::InvalidArena);
        };
        let axis = mem::replace(&mut meta.axis, ContextAxis::Child);
        let path = mem::replace(&mut meta.path, ContextPath::Direct);
        let key = match meta.key {
            StepKey::Auto => QueryEdgeKeySpec::Auto,
            StepKey::SameProp {
                owner,
                sibling,
                property,
            } => QueryEdgeKeySpec::By {
                sibling: graph::format_var_capture(sibling),
                owner: graph::format_var_capture(owner),
                property,
            },
        };
        edge_stack.push(ContextEdge {
            axis,
            path,
            seal: meta.seal,
            key,
            target: shape,
        });
    }
}

/// Consume an already-validated and root-normalized `Selector` into a canonical `QueryClause`,
/// primary capture, emit target, and suppression policy without repeating root normalization.
pub(super) fn lower_normalized_selector_clause(
    selector: Selector,
    suppression: SuppressionPolicy,
    extra_captures: &[CaptureName],
) -> Result<LoweredSelectorClause, ArenaLowerError> {
    let emit_target = selector.emit_target.clone();
    let used_caps =
        clause_validate::collect_referenced_captures(&selector, &suppression, extra_captures);
    let captured_nodes = clause_validate::collect_captured_nodes(&selector.arena.nodes);
    let primary = resolve_primary_name(&selector, &used_caps);
    let node_count = Count(selector.arena.nodes.len());
    let adj = build_adjacency(node_count, selector.arena.edges);
    let LoweredShapeTree {
        root: root_shape,
        residual_conds: mut conditions,
    } = match selector.stage {
        Stage::Line(scope) => {
            let lowered = lower_line_tree(
                scope,
                selector.arena.nodes,
                adj,
                &used_caps,
                &captured_nodes,
            )?;
            LoweredShapeTree {
                root: Shape::Line(Box::new(lowered.root)),
                residual_conds: lowered.residual_conds,
            }
        }
        Stage::GlobOnly | Stage::Contents | Stage::Ast => lower_shape_tree(
            &selector.stage,
            selector.arena.nodes,
            adj,
            &used_caps,
            &captured_nodes,
        )?,
    };
    conditions.extend(selector.conditions.into_iter().map(|cond| FactCondition {
        lhs: FactExpr::Read(
            graph::format_var_capture(cond.lhs.var),
            cond.lhs.property.into_fact(),
        ),
        op: cond.comparison,
        rhs: FactExpr::Read(
            graph::format_var_capture(cond.rhs.var),
            cond.rhs.property.into_fact(),
        ),
    }));
    Ok(LoweredSelectorClause {
        clause: QueryClause {
            root: root_shape,
            files: selector.files,
            conditions,
            or_groups: selector.or_groups,
            language: selector.language,
        },
        primary,
        emit_target,
        suppression,
    })
}

/// Consume one `Selector` iteratively into a canonical single-file `QueryClause`, primary capture, emit target, and suppression.
pub(super) fn lower_selector_clause(
    selector: Selector,
    suppression: SuppressionPolicy,
    extra_captures: &[CaptureName],
) -> Result<LoweredSelectorClause, ArenaLowerError> {
    clause_validate::validate_selector_clause(&selector)?;
    let NormalizedRootSelector {
        selector,
        suppression,
    } = clause_validate::normalize_root_var_references(selector, suppression, extra_captures)?;
    lower_normalized_selector_clause(selector, suppression, extra_captures)
}

/// Resolve per-arm suppression policy with fallback to query-level suppression.
pub(super) fn resolve_suppression(
    arm_policy: SuppressionPolicy,
    fallback: &SuppressionPolicy,
) -> SuppressionPolicy {
    match arm_policy {
        SuppressionPolicy::None => fallback.clone(),
        explicit @ (SuppressionPolicy::Scoped { .. }
        | SuppressionPolicy::Comments { .. }
        | SuppressionPolicy::AuditComments { .. }) => explicit,
    }
}

/// Translate one `EmitTarget` into its canonical `EmitExtent`.
pub(super) fn emit_target_to_extent(emit_target: &EmitTarget) -> EmitExtent {
    match emit_target {
        EmitTarget::Root | EmitTarget::Var(_) => EmitExtent::Primary,
        EmitTarget::First | EmitTarget::FirstVar(_) => EmitExtent::First,
        EmitTarget::FullLine | EmitTarget::LineVar(_) => EmitExtent::Line,
        EmitTarget::Span(_, end) => EmitExtent::Span(graph::format_var_capture(*end)),
        EmitTarget::Bounds { start, end, .. } => EmitExtent::Bounds(start.clone(), end.clone()),
        EmitTarget::Keyed { key, .. } => EmitExtent::Keyed(graph::format_var_capture(*key)),
    }
}

/// Lower one emitting `Selector` into a canonical `RuleArm::Emit`, preferring per-arm suppression over `fallback`.
pub(super) fn lower_emit_arm(
    mut selector: Selector,
    fallback: &SuppressionPolicy,
) -> Result<RuleArm, ArenaLowerError> {
    let arm_policy = mem::replace(&mut selector.suppression, SuppressionPolicy::None);
    let suppression = resolve_suppression(arm_policy, fallback);
    let lowered = lower_selector_clause(selector, suppression, &[])?;
    let extent = emit_target_to_extent(&lowered.emit_target);
    Ok(RuleArm::Emit {
        clause: lowered.clause,
        primary: lowered.primary,
        extent,
        suppression: lowered.suppression,
    })
}

/// Lower one subtracting `Selector` into a canonical `RuleArm::Exclude*`.
pub(super) fn lower_exclude_arm(selector: Selector) -> Result<RuleArm, ArenaLowerError> {
    let lowered = lower_selector_clause(selector, SuppressionPolicy::None, &[])?;
    match lowered.emit_target {
        EmitTarget::Span(_, end) => Ok(RuleArm::ExcludeSpan {
            clause: lowered.clause,
            start: lowered.primary,
            end: graph::format_var_capture(end),
        }),
        EmitTarget::Bounds { start, end, .. } => Ok(RuleArm::ExcludeBounds {
            clause: lowered.clause,
            primary: lowered.primary,
            start,
            end,
        }),
        EmitTarget::FullLine | EmitTarget::LineVar(_) => Ok(RuleArm::ExcludeLine {
            clause: lowered.clause,
            target: lowered.primary,
        }),
        EmitTarget::Keyed { key, .. } => Ok(RuleArm::ExcludeKeyed {
            clause: lowered.clause,
            target: lowered.primary,
            key: graph::format_var_capture(key),
        }),
        EmitTarget::Root | EmitTarget::First | EmitTarget::FirstVar(_) | EmitTarget::Var(_) => {
            Ok(RuleArm::Exclude {
                clause: lowered.clause,
                target: lowered.primary,
            })
        }
    }
}
