//! Stage-aware predicate, file-filter, suppression, emit-bound, and keyed-step helpers for `Selector`.

use super::arena;
use super::graph;
use crate::query_builder::types::{
    AstFieldName, BranchCount, ContextAxis, ContextPath, DirectiveArg, EmitBound, FactComparison,
    FactCondition, FactExpr, FactInlineTest, FactProperty, FileFilter, FileTest, GlobPattern,
    IntLiteral, KindName, KindSelection, LexicalTest, LineNumber, LineScope, LiteralText, NodeTest,
    OperatorName, OrderComparison, PathQuery, RegexPattern, RegexPolarity, RepeatCount,
    SetMembership, SuppressionPolicy, SuppressionScope,
};
use crate::select::types::{
    ArenaEdge, Branch, BuilderFault, CountBound, CountInput, EmitTarget, GlobScope, InlineJoin,
    IntInput, Kinds, NodeVar, NodeVarKind, PropRef, Selector, SpanPoint, Stage, StepKey, StepNode,
    TextInput, ValueMod, VarBinding, WrapperStep,
};
use ryo_relations::description::types::SyntaxProperty;
use ryo_relations::table::types::Count;

/// Attach a `TextIn` or `TextNotIn` predicate across `Contents`, `Line`, and `Ast` stages.
pub(super) fn attach_text_set(
    mut selector: Selector,
    membership: SetMembership,
    values: Vec<LiteralText>,
) -> Selector {
    if let Some(node) = selector.arena.nodes.get_mut(selector.arena.cursor.0) {
        match (&selector.stage, membership) {
            (Stage::Contents, SetMembership::In) => node.file_tests.push(FileTest::TextIn(values)),
            (Stage::Contents, SetMembership::NotIn) => {
                node.file_tests.push(FileTest::TextNotIn(values));
            }
            (Stage::Line(_), SetMembership::In) => {
                node.line_tests.push(LexicalTest::TextIn(values));
            }
            (Stage::Line(_), SetMembership::NotIn) => {
                node.line_tests.push(LexicalTest::TextNotIn(values));
            }
            (Stage::Ast | Stage::GlobOnly, SetMembership::In) => {
                node.auto_tests.push(NodeTest::TextIn(values));
            }
            (Stage::Ast | Stage::GlobOnly, SetMembership::NotIn) => {
                node.auto_tests.push(NodeTest::TextNotIn(values));
            }
        }
    }
    selector
}

/// Attach a regex capture predicate across `Contents`, `Line`, and `Ast` stages.
pub(super) fn attach_capture(mut selector: Selector, pat: RegexPattern) -> Selector {
    if let Some(node) = selector.arena.nodes.get_mut(selector.arena.cursor.0) {
        match selector.stage {
            Stage::Contents => node.file_tests.push(FileTest::Capture(pat)),
            Stage::Line(_) => node.line_tests.push(LexicalTest::Capture(pat)),
            Stage::Ast | Stage::GlobOnly => node.auto_tests.push(NodeTest::Capture(pat)),
        }
    }
    selector
}

/// Attach a 1-based line-number predicate across `Line` and `Ast` stages.
pub(super) fn attach_line_num(mut selector: Selector, line: LineNumber) -> Selector {
    if let Some(node) = selector.arena.nodes.get_mut(selector.arena.cursor.0) {
        match selector.stage {
            Stage::Line(_) => node.line_tests.push(LexicalTest::Line(line)),
            Stage::Ast | Stage::GlobOnly | Stage::Contents => {
                node.auto_tests.push(NodeTest::Line(line));
            }
        }
    }
    selector
}

/// Attach a line-head predicate across `Line` and `Ast` stages.
pub(super) fn attach_line_head(mut selector: Selector) -> Selector {
    if let Some(node) = selector.arena.nodes.get_mut(selector.arena.cursor.0) {
        match selector.stage {
            Stage::Line(_) => node.line_tests.push(LexicalTest::LineHead),
            Stage::Ast | Stage::GlobOnly | Stage::Contents => {
                node.auto_tests.push(NodeTest::LineHead);
            }
        }
    }
    selector
}

/// Attach a `Tag` predicate onto the cursor node.
pub(super) fn attach_tag(mut selector: Selector, tags: Vec<KindName>) -> Selector {
    if let Some(node) = selector.arena.nodes.get_mut(selector.arena.cursor.0) {
        node.auto_tests.push(NodeTest::Tag(tags));
    }
    selector
}

/// Attach a single exact or negated operator predicate onto the cursor node.
pub(super) fn attach_op(mut selector: Selector, value: ValueMod<TextInput>) -> Selector {
    if arena::modifier_fault_for_equality(&value) == BuilderFault::OrderedTextModifier {
        selector.fault = arena::record_fault(selector.fault, BuilderFault::OrderedTextModifier);
        return selector;
    }
    let polarity = arena::mod_polarity(&value);
    let op = OperatorName::from(arena::mod_value(value).0);
    if let Some(node) = selector.arena.nodes.get_mut(selector.arena.cursor.0) {
        node.auto_tests.push(match polarity {
            SetMembership::NotIn => NodeTest::ExcludeOp(vec![op]),
            SetMembership::In => NodeTest::Op(vec![op]),
        });
    }
    selector
}

/// Attach an `Op` or `ExcludeOp` operator-set predicate onto the cursor node.
pub(super) fn attach_op_set(
    mut selector: Selector,
    membership: SetMembership,
    ops: Vec<OperatorName>,
) -> Selector {
    if let Some(node) = selector.arena.nodes.get_mut(selector.arena.cursor.0) {
        node.auto_tests.push(match membership {
            SetMembership::In => NodeTest::Op(ops),
            SetMembership::NotIn => NodeTest::ExcludeOp(ops),
        });
    }
    selector
}

/// Attach an inline `FactInlineTest` across `Line` and `Ast` stages.
fn push_fact_inline(mut selector: Selector, test: FactInlineTest) -> Selector {
    if let Some(node) = selector.arena.nodes.get_mut(selector.arena.cursor.0) {
        match selector.stage {
            Stage::Line(_) => node.line_tests.push(LexicalTest::Fact(test)),
            Stage::Ast | Stage::GlobOnly | Stage::Contents => {
                node.auto_tests.push(NodeTest::Fact(test));
            }
        }
    }
    selector
}

/// Attach a text syntax-property comparison (`Exact`/`Not`/`Gt`/`Ge`/`Lt`/`Le`) across `Line` and `Ast`.
pub(super) fn attach_fact_text(
    selector: Selector,
    property: SyntaxProperty,
    value: ValueMod<TextInput>,
) -> Selector {
    let comparison = arena::mod_order(&value);
    let value = LiteralText::from(arena::mod_value(value).0);
    push_fact_inline(
        selector,
        FactInlineTest::Text {
            property,
            comparison,
            value,
        },
    )
}

/// Attach a text-set syntax-property predicate (`In`/`NotIn`) across `Line` and `Ast`.
pub(super) fn attach_fact_set(
    selector: Selector,
    property: SyntaxProperty,
    membership: SetMembership,
    values: Vec<LiteralText>,
) -> Selector {
    push_fact_inline(
        selector,
        FactInlineTest::TextSet {
            property,
            membership,
            values,
        },
    )
}

/// Attach a numeric syntax-property comparison across `Line` and `Ast`.
pub(super) fn attach_fact_num(
    selector: Selector,
    property: SyntaxProperty,
    value: ValueMod<IntInput>,
) -> Selector {
    let comparison = arena::mod_order(&value);
    let value = IntLiteral::from(arena::mod_value(value).0);
    push_fact_inline(
        selector,
        FactInlineTest::Number {
            property,
            comparison,
            value,
        },
    )
}

/// Attach a regex syntax-property predicate (`Exact` -> `Matches`, `Not` -> `Excludes`) across `Line` and `Ast`.
pub(super) fn attach_fact_matches(
    mut selector: Selector,
    property: SyntaxProperty,
    pat: ValueMod<TextInput>,
) -> Selector {
    if arena::modifier_fault_for_equality(&pat) == BuilderFault::OrderedTextModifier {
        selector.fault = arena::record_fault(selector.fault, BuilderFault::OrderedTextModifier);
        return selector;
    }
    let polarity = match arena::mod_polarity(&pat) {
        SetMembership::In => RegexPolarity::Matches,
        SetMembership::NotIn => RegexPolarity::Excludes,
    };
    let pattern = RegexPattern::from(arena::mod_value(pat).0);
    push_fact_inline(
        selector,
        FactInlineTest::Pattern {
            property,
            polarity,
            pattern,
        },
    )
}

/// Step cursor along `(axis, path, kinds)` with an explicit `StepKey`.
pub(super) fn step_keyed(
    mut selector: Selector,
    axis: ContextAxis,
    path: ContextPath,
    kinds: Kinds,
    key: StepKey,
) -> Selector {
    let target = Count(selector.arena.nodes.len());
    selector.arena.nodes.push(StepNode {
        kinds: kinds.selection,
        auto_tests: Vec::new(),
        file_tests: Vec::new(),
        line_tests: Vec::new(),
        joins: Vec::new(),
        conds: Vec::new(),
        binding: VarBinding::Unbound,
    });
    selector.arena.edges.push(ArenaEdge {
        owner: selector.arena.cursor,
        target,
        axis,
        path,
        seal: BranchCount::Exists,
        key,
    });
    selector.arena.cursor = target;
    selector
}

/// Step cursor along a keyed sibling edge (`After` or `Before`) with explicit `(owner, sibling, property)`,
/// binding `sibling` and attaching the corresponding inline equality join.
pub(super) fn step_matching(
    selector: Selector,
    axis: ContextAxis,
    path: ContextPath,
    owner: NodeVar,
    sibling: NodeVar,
    property: FactProperty,
    kinds: Kinds,
) -> Selector {
    let key = StepKey::SameProp {
        owner,
        sibling,
        property,
    };
    let mut next = step_keyed(selector, axis, path, kinds, key).bind(sibling);
    if let Some(node) = next.arena.nodes.get_mut(next.arena.cursor.0) {
        node.joins.push(InlineJoin {
            other: owner,
            other_prop: property,
            self_prop: property,
            comparison: OrderComparison::Equal,
        });
    }
    next
}

/// Convert an iterator of `WrapperStep` into `ContextPath::ThroughAny`.
pub(super) fn wrappers_path<I>(wrappers: I) -> ContextPath
where
    I: IntoIterator<Item = WrapperStep>,
{
    ContextPath::ThroughAny(wrappers.into_iter().map(|step| step.branch).collect())
}

/// Set `path` on the most recently stepped arena edge of `selector`.
pub(super) fn set_last_edge_path(mut selector: Selector, path: ContextPath) -> Selector {
    if let Some(edge) = selector.arena.edges.last_mut() {
        edge.path = path;
    }
    selector
}

/// Build a `SuppressionPolicy::Scoped` over finding or explicit binding.
pub(super) fn scoped_suppression(argument: DirectiveArg, binding: VarBinding) -> SuppressionPolicy {
    let scope = match binding {
        VarBinding::Unbound => SuppressionScope::Finding,
        VarBinding::Bound(var) => SuppressionScope::Binding(graph::format_var_capture(var)),
    };
    SuppressionPolicy::Scoped { argument, scope }
}

/// Attach a `FlowPath == query` condition anchored on `var`.
pub(super) fn attach_flow_path(selector: Selector, var: NodeVar, query: PathQuery) -> Selector {
    selector.cond(FactCondition {
        lhs: FactExpr::Read(
            graph::format_var_capture(var),
            FactProperty::Fact(SyntaxProperty::FlowPath),
        ),
        op: FactComparison::Equal,
        rhs: FactExpr::Path(query),
    })
}

/// Attach a `prop_is` inline join on the cursor node.
pub(super) fn attach_prop_is(
    mut selector: Selector,
    self_prop: FactProperty,
    other: ValueMod<PropRef>,
) -> Selector {
    let comparison = arena::mod_order(&other);
    let pref = arena::mod_value(other);
    if let Some(node) = selector.arena.nodes.get_mut(selector.arena.cursor.0) {
        node.joins.push(InlineJoin {
            other: pref.var,
            other_prop: pref.property.into_fact(),
            self_prop,
            comparison,
        });
    }
    selector
}

/// Bind `var` onto the active cursor node of `selector` without marking it branch-local.
pub(super) fn bind_cursor_var(mut selector: Selector, var: NodeVar) -> Selector {
    if let Some(node) = selector.arena.nodes.get_mut(selector.arena.cursor.0) {
        node.binding = VarBinding::Bound(var);
    }
    if let NodeVarKind::Scoped { scope, ordinal } = var.kind
        && scope == Count::ZERO
        && ordinal.0 >= selector.arena.next_var.0
    {
        match ordinal.0.checked_add(1_usize) {
            Some(next) => selector.arena.next_var = Count(next),
            None => {
                selector.fault = arena::record_fault(selector.fault, BuilderFault::VarOverflow);
            }
        }
    }
    selector
}

/// Convert `CountBound` into `BranchCount` and graft `branch` onto `selector`.
pub(super) fn graft_counted(selector: Selector, branch: Branch, bound: CountBound) -> Selector {
    let seal = match bound {
        CountBound::Zero | CountBound::Exact(CountInput(0_usize)) => BranchCount::Absent,
        CountBound::AtLeastOne => BranchCount::Exists,
        CountBound::Exact(n) => BranchCount::Count(RepeatCount::from(n.0)),
        CountBound::MoreThan(n) => BranchCount::MoreThan(RepeatCount::from(n.0)),
    };
    arena::graft_branch(selector, branch, seal)
}

/// Build a `SuppressionPolicy::Comments` from an iterator of rule ids and regexes.
pub(super) fn comments_suppression(
    rules: impl IntoIterator<Item = impl Into<LiteralText>>,
    directive: RegexPattern,
    entry: RegexPattern,
) -> SuppressionPolicy {
    SuppressionPolicy::Comments {
        rules: rules.into_iter().map(Into::into).collect(),
        directive,
        entry,
    }
}

/// Build a `SuppressionPolicy::AuditComments` from an iterator of rule ids and regexes.
pub(super) fn audit_comments_suppression(
    rules: impl IntoIterator<Item = impl Into<LiteralText>>,
    directive: RegexPattern,
    entry: RegexPattern,
) -> SuppressionPolicy {
    SuppressionPolicy::AuditComments {
        rules: rules.into_iter().map(Into::into).collect(),
        directive,
        entry,
    }
}

/// Convert `SpanPoint` into internal `EmitBound`.
fn span_point_to_bound(point: SpanPoint) -> EmitBound {
    match point {
        SpanPoint::Start(var) => EmitBound::Start(graph::format_var_capture(var)),
        SpanPoint::End(var) => EmitBound::End(graph::format_var_capture(var)),
        SpanPoint::LineStart(var) => EmitBound::LineStart(graph::format_var_capture(var)),
        SpanPoint::NextLine(var) => EmitBound::NextLine(graph::format_var_capture(var)),
    }
}

/// Set emitted span bounds from `(primary, start, end)` `SpanPoint`s.
pub(super) fn set_emit_range(
    mut selector: Selector,
    primary: NodeVar,
    start: SpanPoint,
    end: SpanPoint,
) -> Selector {
    selector.emit_target = EmitTarget::Bounds {
        primary,
        start: span_point_to_bound(start),
        end: span_point_to_bound(end),
    };
    selector
}

/// Attach `TextIn`/`TextNotIn` collecting an iterator of string-like items.
pub(super) fn attach_text_iter(
    selector: Selector,
    membership: SetMembership,
    values: impl IntoIterator<Item = impl Into<LiteralText>>,
) -> Selector {
    attach_text_set(
        selector,
        membership,
        values.into_iter().map(Into::into).collect(),
    )
}

/// Attach `Tag` collecting an iterator of kind names.
pub(super) fn attach_tag_iter(
    selector: Selector,
    tags: impl IntoIterator<Item = impl Into<KindName>>,
) -> Selector {
    attach_tag(selector, tags.into_iter().map(Into::into).collect())
}

/// Attach `Op`/`ExcludeOp` collecting an iterator of operator names.
pub(super) fn attach_op_iter(
    selector: Selector,
    membership: SetMembership,
    ops: impl IntoIterator<Item = impl Into<OperatorName>>,
) -> Selector {
    attach_op_set(
        selector,
        membership,
        ops.into_iter().map(Into::into).collect(),
    )
}

/// Attach `FactInlineTest::TextSet` collecting an iterator of text values.
pub(super) fn attach_fact_iter(
    selector: Selector,
    property: SyntaxProperty,
    membership: SetMembership,
    values: impl IntoIterator<Item = impl Into<LiteralText>>,
) -> Selector {
    attach_fact_set(
        selector,
        property,
        membership,
        values.into_iter().map(Into::into).collect(),
    )
}

/// Constrain the most recently stepped edge to stop at `barriers`.
pub(super) fn set_last_outside(
    selector: Selector,
    barriers: impl IntoIterator<Item = impl Into<KindName>>,
) -> Selector {
    set_last_edge_path(
        selector,
        ContextPath::Outside(barriers.into_iter().map(Into::into).collect()),
    )
}

/// Constrain the most recently stepped edge to unwrap `(wrapper_kind, field)`.
pub(super) fn set_last_through(
    selector: Selector,
    wrapper_kind: KindName,
    field: AstFieldName,
) -> Selector {
    set_last_edge_path(
        selector,
        ContextPath::Through {
            wrapper_kind,
            field,
        },
    )
}

/// Seed a `GlobScope` with one initial path glob.
pub(super) fn seed_glob(pattern: GlobPattern) -> GlobScope {
    let mut files = FileFilter::any();
    files.path_globs.push(pattern);
    GlobScope {
        selector: arena::seed_selector(Stage::GlobOnly, files, KindSelection::Any),
    }
}

/// Seed a `Line` selector outside `kinds`.
pub(super) fn seed_line_outside(kinds: impl IntoIterator<Item = impl Into<KindName>>) -> Selector {
    arena::seed_selector(
        Stage::Line(LineScope::Outside(
            kinds.into_iter().map(Into::into).collect(),
        )),
        FileFilter::any(),
        KindSelection::Any,
    )
}

/// Seed a `Line` selector inside `kinds`.
pub(super) fn seed_line_inside(kinds: impl IntoIterator<Item = impl Into<KindName>>) -> Selector {
    arena::seed_selector(
        Stage::Line(LineScope::Inside(
            kinds.into_iter().map(Into::into).collect(),
        )),
        FileFilter::any(),
        KindSelection::Any,
    )
}

/// Step cursor along a keyed sibling edge (`After` or `Before`) with explicit `(owner, sibling, prop)`.
pub(super) fn step_matching_direct(
    selector: Selector,
    axis: ContextAxis,
    owner: NodeVar,
    sibling: NodeVar,
    property: FactProperty,
    kinds: Kinds,
) -> Selector {
    step_matching(
        selector,
        axis,
        ContextPath::Direct,
        owner,
        sibling,
        property,
        kinds,
    )
}
