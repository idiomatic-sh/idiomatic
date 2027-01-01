//! Internal arena seeding, stepping, affix, binding, and branch-grafting helpers for `Selector`.

use super::super::types::{BoundLowerArena, SelectAffixSide};
use crate::query_builder::types::{
    BranchCount, ContextAxis, ContextPath, FactProperty, FileFilter, FileTest, KindSelection,
    LexicalTest, LineScope, LiteralText, NodeTest, OrderComparison, RegexPattern, RegexPolarity,
    SelectorLanguage, SetMembership, SuppressionPolicy,
};
use crate::select::types::{
    Arena, ArenaEdge, BoundSelector, Branch, BranchRootKey, BuilderFault, EmitTarget, InlineJoin,
    NodeVar, Selector, Stage, StepKey, StepNode, TextInput, ValueMod, VarBinding,
};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_relations::table::types::Count;

/// Allocate a fresh 128-bit random auto-bound `NodeVar` without touching `local_vars` (canonicalized deterministically during lowering).
pub(super) fn fresh_arena_var(arena: Arena) -> BoundLowerArena {
    let var = NodeVar::fresh_auto();
    BoundLowerArena { arena, var }
}

/// Check whether `value` carries an ordered comparison modifier (`Gt`, `Ge`, `Lt`, or `Le`).
pub(super) const fn modifier_fault_for_equality<T>(value: &ValueMod<T>) -> BuilderFault {
    match value {
        ValueMod::Gt(_) | ValueMod::Ge(_) | ValueMod::Lt(_) | ValueMod::Le(_) => {
            BuilderFault::OrderedTextModifier
        }
        ValueMod::Exact(_) | ValueMod::Not(_) => BuilderFault::Clear,
    }
}

/// Record `next` onto `selector.fault` when no earlier fault has been recorded.
pub(super) const fn record_fault(current: BuilderFault, next: BuilderFault) -> BuilderFault {
    match current {
        BuilderFault::Clear => next,
        existing @ (BuilderFault::OrderedTextModifier
        | BuilderFault::NestedBranchLanguage
        | BuilderFault::NestedBranchFileFilter
        | BuilderFault::NestedBranchLineScope
        | BuilderFault::VarOverflow) => existing,
    }
}

/// Extract the `OrderComparison` operator from a `ValueMod<T>`.
pub(super) const fn mod_order<T>(value: &ValueMod<T>) -> OrderComparison {
    match value {
        ValueMod::Exact(_) => OrderComparison::Equal,
        ValueMod::Not(_) => OrderComparison::Unequal,
        ValueMod::Gt(_) => OrderComparison::Greater,
        ValueMod::Ge(_) => OrderComparison::AtLeast,
        ValueMod::Lt(_) => OrderComparison::Less,
        ValueMod::Le(_) => OrderComparison::AtMost,
    }
}

/// Extract inclusion/exclusion polarity from a `ValueMod<T>`.
pub(super) const fn mod_polarity<T>(value: &ValueMod<T>) -> SetMembership {
    match value {
        ValueMod::Not(_) => SetMembership::NotIn,
        ValueMod::Exact(_)
        | ValueMod::Gt(_)
        | ValueMod::Ge(_)
        | ValueMod::Lt(_)
        | ValueMod::Le(_) => SetMembership::In,
    }
}

/// Unwrap the inner value carried by a `ValueMod<T>`.
pub(super) fn mod_value<T>(value: ValueMod<T>) -> T {
    match value {
        ValueMod::Exact(v)
        | ValueMod::Not(v)
        | ValueMod::Gt(v)
        | ValueMod::Ge(v)
        | ValueMod::Lt(v)
        | ValueMod::Le(v) => v,
    }
}

/// Promote a branch-local `NodeVar` inside `arena` to a fresh auto-bound handle so it survives grafting.
fn promote_local_var(mut arena: Arena, old: NodeVar, fresh: NodeVar) -> Arena {
    arena.local_vars.retain(|&v| v != old);
    let mut remap = FxHashMap::with_capacity_and_hasher(1_usize, FxBuildHasher);
    remap.extend([(old, fresh)]);
    for edge in &mut arena.edges {
        if let StepKey::SameProp {
            owner,
            sibling,
            property,
        } = edge.key
        {
            edge.key = StepKey::SameProp {
                owner: map_var(&remap, owner),
                sibling: map_var(&remap, sibling),
                property,
            };
        }
    }
    arena.nodes = arena
        .nodes
        .into_iter()
        .map(|node| remap_branch_node(node, &remap))
        .collect();
    arena
}

/// Bind node `idx` inside `arena` with a 128-bit random auto-bound handle that survives grafting (canonicalized deterministically during lowering).
pub(super) fn bind_arena_node(mut arena: Arena, idx: Count) -> BoundLowerArena {
    let existing = match arena.nodes.get(idx.0) {
        Some(node) => node.binding,
        None => VarBinding::Unbound,
    };
    let var = match existing {
        VarBinding::Bound(var) => {
            if arena.local_vars.contains(&var) {
                let promoted = NodeVar::fresh_auto();
                arena = promote_local_var(arena, var, promoted);
                promoted
            } else {
                var
            }
        }
        VarBinding::Unbound => {
            let allocated = NodeVar::fresh_auto();
            if let Some(node) = arena.nodes.get_mut(idx.0) {
                node.binding = VarBinding::Bound(allocated);
            }
            allocated
        }
    };
    BoundLowerArena { arena, var }
}

/// Seed a fresh [`Selector`] for `(stage, files, kinds)`.
pub(super) fn seed_selector(stage: Stage, files: FileFilter, kinds: KindSelection) -> Selector {
    Selector {
        stage,
        files,
        arena: Arena {
            nodes: vec![StepNode {
                kinds,
                auto_tests: Vec::new(),
                file_tests: Vec::new(),
                line_tests: Vec::new(),
                joins: Vec::new(),
                conds: Vec::new(),
                binding: VarBinding::Unbound,
            }],
            edges: Vec::new(),
            cursor: Count::ZERO,
            next_var: Count(1_usize),
            local_vars: Vec::new(),
        },
        emit_target: EmitTarget::Root,
        conditions: Vec::new(),
        or_groups: Vec::new(),
        dir_has_files: Vec::new(),
        dir_no_files: Vec::new(),
        payload_fields: Vec::new(),
        suppression: SuppressionPolicy::None,
        language: SelectorLanguage::Default,
        fault: BuilderFault::Clear,
    }
}

/// Append a hash-keyed sibling step along `axis` sharing `property` and advance cursor.
pub(super) fn step_same(
    selector: Selector,
    axis: ContextAxis,
    property: FactProperty,
    kinds: KindSelection,
) -> Selector {
    let BoundSelector {
        mut selector,
        var: owner_var,
    } = BoundSelector::bind_cursor(selector);
    let owner = selector.arena.cursor;
    let sibling_var = NodeVar::of(selector.arena.next_var.0);
    match selector.arena.next_var.0.checked_add(1_usize) {
        Some(next) => selector.arena.next_var = Count(next),
        None => {
            selector.fault = record_fault(selector.fault, BuilderFault::VarOverflow);
            return selector;
        }
    }
    selector.arena.local_vars.push(sibling_var);
    let target = Count(selector.arena.nodes.len());
    selector.arena.nodes.push(StepNode {
        kinds,
        auto_tests: Vec::new(),
        file_tests: Vec::new(),
        line_tests: Vec::new(),
        joins: vec![InlineJoin {
            other: owner_var,
            other_prop: property,
            self_prop: property,
            comparison: OrderComparison::Equal,
        }],
        conds: Vec::new(),
        binding: VarBinding::Bound(sibling_var),
    });
    selector.arena.edges.push(ArenaEdge {
        owner,
        target,
        axis,
        path: ContextPath::Direct,
        seal: BranchCount::Exists,
        key: StepKey::SameProp {
            owner: owner_var,
            sibling: sibling_var,
            property,
        },
    });
    selector.arena.cursor = target;
    selector
}

/// Attach an exact or negated source-text test to the cursor node of `selector`.
pub(super) fn attach_text(mut selector: Selector, value: ValueMod<TextInput>) -> Selector {
    if modifier_fault_for_equality(&value) == BuilderFault::OrderedTextModifier {
        selector.fault = record_fault(selector.fault, BuilderFault::OrderedTextModifier);
        return selector;
    }
    let polarity = mod_polarity(&value);
    let lit = LiteralText::from(mod_value(value).0);
    if let Some(node) = selector.arena.nodes.get_mut(selector.arena.cursor.0) {
        match (&selector.stage, polarity) {
            (Stage::Contents, SetMembership::NotIn) => {
                node.file_tests.push(FileTest::TextNotIn(vec![lit]));
            }
            (Stage::Contents, SetMembership::In) => {
                node.file_tests.push(FileTest::Text(lit));
            }
            (Stage::Line(_), SetMembership::NotIn) => {
                node.line_tests.push(LexicalTest::TextNotIn(vec![lit]));
            }
            (Stage::Line(_), SetMembership::In) => {
                node.line_tests.push(LexicalTest::Text(lit));
            }
            (Stage::Ast | Stage::GlobOnly, SetMembership::NotIn) => {
                node.auto_tests.push(NodeTest::TextNotIn(vec![lit]));
            }
            (Stage::Ast | Stage::GlobOnly, SetMembership::In) => {
                node.auto_tests.push(NodeTest::Text(lit));
            }
        }
    }
    selector
}

/// Attach a regex match or exclusion test to the cursor node of `selector`.
pub(super) fn attach_matches(mut selector: Selector, pat: ValueMod<TextInput>) -> Selector {
    if modifier_fault_for_equality(&pat) == BuilderFault::OrderedTextModifier {
        selector.fault = record_fault(selector.fault, BuilderFault::OrderedTextModifier);
        return selector;
    }
    let regex_pol = match mod_polarity(&pat) {
        SetMembership::In => RegexPolarity::Matches,
        SetMembership::NotIn => RegexPolarity::Excludes,
    };
    let pat = RegexPattern::from(mod_value(pat).0);
    if let Some(node) = selector.arena.nodes.get_mut(selector.arena.cursor.0) {
        match (&selector.stage, regex_pol) {
            (Stage::Contents, RegexPolarity::Matches) => {
                node.file_tests.push(FileTest::Matches(pat));
            }
            (Stage::Contents, RegexPolarity::Excludes) => {
                node.file_tests.push(FileTest::Excludes(pat));
            }
            (Stage::Line(_), RegexPolarity::Matches) => {
                node.line_tests.push(LexicalTest::Matches(pat));
            }
            (Stage::Line(_), RegexPolarity::Excludes) => {
                node.line_tests.push(LexicalTest::Excludes(pat));
            }
            (Stage::Ast | Stage::GlobOnly, RegexPolarity::Matches) => {
                node.auto_tests.push(NodeTest::Matches(pat));
            }
            (Stage::Ast | Stage::GlobOnly, RegexPolarity::Excludes) => {
                node.auto_tests.push(NodeTest::Excludes(pat));
            }
        }
    }
    selector
}

/// Attach a prefix or suffix literal test to the cursor node of `selector`.
pub(super) fn attach_affix(
    mut selector: Selector,
    side: SelectAffixSide,
    value: ValueMod<TextInput>,
) -> Selector {
    if modifier_fault_for_equality(&value) == BuilderFault::OrderedTextModifier {
        selector.fault = record_fault(selector.fault, BuilderFault::OrderedTextModifier);
        return selector;
    }
    let polarity = mod_polarity(&value);
    let lit = LiteralText::from(mod_value(value).0);
    if let Some(node) = selector.arena.nodes.get_mut(selector.arena.cursor.0) {
        match selector.stage {
            Stage::Contents => node.file_tests.push(match (side, polarity) {
                (SelectAffixSide::Prefix, SetMembership::In) => FileTest::StartsWith(lit),
                (SelectAffixSide::Prefix, SetMembership::NotIn) => FileTest::NotStartsWith(lit),
                (SelectAffixSide::Suffix, SetMembership::In) => FileTest::EndsWith(lit),
                (SelectAffixSide::Suffix, SetMembership::NotIn) => FileTest::NotEndsWith(lit),
            }),
            Stage::Line(_) => node.line_tests.push(match (side, polarity) {
                (SelectAffixSide::Prefix, SetMembership::In) => LexicalTest::StartsWith(lit),
                (SelectAffixSide::Prefix, SetMembership::NotIn) => LexicalTest::NotStartsWith(lit),
                (SelectAffixSide::Suffix, SetMembership::In) => LexicalTest::EndsWith(lit),
                (SelectAffixSide::Suffix, SetMembership::NotIn) => LexicalTest::NotEndsWith(lit),
            }),
            Stage::Ast | Stage::GlobOnly => {
                node.auto_tests.push(match (side, polarity) {
                    (SelectAffixSide::Prefix, SetMembership::In) => NodeTest::StartsWith(lit),
                    (SelectAffixSide::Prefix, SetMembership::NotIn) => NodeTest::NotStartsWith(lit),
                    (SelectAffixSide::Suffix, SetMembership::In) => NodeTest::EndsWith(lit),
                    (SelectAffixSide::Suffix, SetMembership::NotIn) => NodeTest::NotEndsWith(lit),
                });
            }
        }
    }
    selector
}

/// Remap binding and inline join handles on one grafted `StepNode` without nested loops.
fn remap_branch_node(mut node: StepNode, remap: &FxHashMap<NodeVar, NodeVar>) -> StepNode {
    if let VarBinding::Bound(var) = node.binding {
        let mapped = match remap.get(&var) {
            Some(&next) => next,
            None => var,
        };
        node.binding = VarBinding::Bound(mapped);
    }
    for join in &mut node.joins {
        join.other = match remap.get(&join.other) {
            Some(&next) => next,
            None => join.other,
        };
    }
    node
}

/// Remap one `NodeVar` through `remap` when it was internally allocated inside a grafted `Branch`.
fn map_var(remap: &FxHashMap<NodeVar, NodeVar>, var: NodeVar) -> NodeVar {
    match remap.get(&var) {
        Some(&mapped) => mapped,
        None => var,
    }
}

/// Graft `branch` onto `selector`'s active cursor node using quantifier `seal`, remapping branch-local variables.
pub(super) fn graft_branch(mut selector: Selector, branch: Branch, seal: BranchCount) -> Selector {
    let mut target = branch.target;
    selector.fault = record_fault(selector.fault, target.fault);
    if target.language != SelectorLanguage::Default {
        selector.fault = record_fault(selector.fault, BuilderFault::NestedBranchLanguage);
    }
    if target.files != FileFilter::any()
        || !target.dir_has_files.is_empty()
        || !target.dir_no_files.is_empty()
    {
        selector.fault = record_fault(selector.fault, BuilderFault::NestedBranchFileFilter);
    }
    if matches!(&target.stage, Stage::Line(scope) if *scope != LineScope::Any) {
        selector.fault = record_fault(selector.fault, BuilderFault::NestedBranchLineScope);
    }
    let base = selector.arena.nodes.len();
    let owner = selector.arena.cursor;
    if target.arena.next_var.0 > selector.arena.next_var.0 {
        selector.arena.next_var = target.arena.next_var;
    }
    let mut remap: FxHashMap<NodeVar, NodeVar> =
        FxHashMap::with_capacity_and_hasher(target.arena.local_vars.len(), FxBuildHasher);
    for local in &target.arena.local_vars {
        let fresh = NodeVar::of(selector.arena.next_var.0);
        match selector.arena.next_var.0.checked_add(1_usize) {
            Some(next) => selector.arena.next_var = Count(next),
            None => {
                selector.fault = record_fault(selector.fault, BuilderFault::VarOverflow);
                return selector;
            }
        }
        selector.arena.local_vars.push(fresh);
        remap.extend([(*local, fresh)]);
    }
    let mut grafted: Vec<StepNode> = if remap.is_empty() {
        target.arena.nodes
    } else {
        for edge in &mut target.arena.edges {
            if let StepKey::SameProp {
                owner: edge_owner,
                sibling,
                property,
            } = edge.key
            {
                edge.key = StepKey::SameProp {
                    owner: map_var(&remap, edge_owner),
                    sibling: map_var(&remap, sibling),
                    property,
                };
            }
        }
        for cond in &mut target.conditions {
            cond.lhs.var = map_var(&remap, cond.lhs.var);
            cond.rhs.var = map_var(&remap, cond.rhs.var);
        }
        target
            .arena
            .nodes
            .into_iter()
            .map(|node| remap_branch_node(node, &remap))
            .collect()
    };
    let root_key = match branch.root_key {
        BranchRootKey::Auto => StepKey::Auto,
        BranchRootKey::SameProp(property) => {
            let BoundSelector {
                selector: updated,
                var: owner_var,
            } = BoundSelector::bind_cursor(selector);
            selector = updated;
            let existing = match grafted.first() {
                Some(first) => first.binding,
                None => VarBinding::Unbound,
            };
            let sibling_var = match existing {
                VarBinding::Bound(var) => var,
                VarBinding::Unbound => {
                    let allocated = NodeVar::of(selector.arena.next_var.0);
                    match selector.arena.next_var.0.checked_add(1_usize) {
                        Some(next) => selector.arena.next_var = Count(next),
                        None => {
                            selector.fault =
                                record_fault(selector.fault, BuilderFault::VarOverflow);
                            return selector;
                        }
                    }
                    selector.arena.local_vars.push(allocated);
                    allocated
                }
            };
            if let Some(first) = grafted.first_mut() {
                first.binding = VarBinding::Bound(sibling_var);
                first.joins.push(InlineJoin {
                    other: owner_var,
                    other_prop: property,
                    self_prop: property,
                    comparison: OrderComparison::Equal,
                });
            }
            StepKey::SameProp {
                owner: owner_var,
                sibling: sibling_var,
                property,
            }
        }
        BranchRootKey::Explicit {
            owner: edge_owner,
            sibling,
            property,
        } => StepKey::SameProp {
            owner: map_var(&remap, edge_owner),
            sibling: map_var(&remap, sibling),
            property,
        },
    };
    selector.arena.nodes.extend(grafted);
    selector.arena.edges.push(ArenaEdge {
        owner,
        target: Count(base),
        axis: branch.root_axis,
        path: branch.root_path,
        seal,
        key: root_key,
    });
    selector
        .arena
        .edges
        .extend(target.arena.edges.into_iter().map(|edge| ArenaEdge {
            owner: Count(base + edge.owner.0),
            target: Count(base + edge.target.0),
            axis: edge.axis,
            path: edge.path,
            seal: edge.seal,
            key: edge.key,
        }));
    selector.conditions.extend(target.conditions);
    selector.or_groups.extend(target.or_groups);
    selector
}
