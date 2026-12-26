//! Single-clause lowering, predicate pushdown, and root metadata derivation.

use super::super::types::{CompilerStr, DraftClause, OrGroupSplit, PackState, ShapeCtx};
use super::{
    conditions, edge_order, gates, classify, join_pushdown, pushdown, pushdown_facts, screening,
    screening_policy, shape, shape_validate, regex_opt,
};
use crate::direct_match::concepts::vm_ir::schema::{CapturePattern, KeyOrderGuard, VmProgram};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{
    CompiledClause, CompiledCondition, CompiledShape, DescendBits, RuleOrdinal, TokenRootMeta,
    TokenRootPattern, TokenRootPresence,
};
use ryo_language::Flag;
use ryo_plan::pattern_plan::types::{
    Comparison, EdgeKey, MatchClause, MatchElement, MatchProperty, MatchValue, Navigation,
    StructuralTest,
};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

fn mark_keyed_order_guards(shape: &mut CompiledShape, conds: &[CompiledCondition]) {
    for e in &mut shape.edges {
        if matches!(e.navigation, Navigation::Field(_) | Navigation::Child)
            && let EdgeKey::Equal { sibling, owner, .. } = e.key
        {
            let after_owner = conds.iter().any(|cc| {
                matches!(
                    (
                        &cc.condition.left,
                        cc.condition.comparison,
                        &cc.condition.right
                    ),
                    (
                        MatchValue::Read(l, MatchProperty::Start),
                        Comparison::Less,
                        MatchValue::Read(r, MatchProperty::Start),
                    ) if *l == owner && *r == sibling
                ) || matches!(
                    (
                        &cc.condition.left,
                        cc.condition.comparison,
                        &cc.condition.right
                    ),
                    (
                        MatchValue::Read(l, MatchProperty::Start),
                        Comparison::Greater,
                        MatchValue::Read(r, MatchProperty::Start),
                    ) if *l == sibling && *r == owner
                ) || matches!(
                    (
                        &cc.condition.left,
                        cc.condition.comparison,
                        &cc.condition.right
                    ),
                    (
                        MatchValue::Read(l, MatchProperty::End),
                        Comparison::AtMost | Comparison::Less,
                        MatchValue::Read(r, MatchProperty::Start),
                    ) if *l == owner && *r == sibling
                ) || matches!(
                    (
                        &cc.condition.left,
                        cc.condition.comparison,
                        &cc.condition.right
                    ),
                    (
                        MatchValue::Read(l, MatchProperty::Start),
                        Comparison::AtLeast | Comparison::Greater,
                        MatchValue::Read(r, MatchProperty::End),
                    ) if *l == sibling && *r == owner
                )
            });
            if after_owner {
                e.order_guard = KeyOrderGuard::AfterOwnerStart;
            }
        }
        mark_keyed_order_guards(&mut e.target, conds);
    }
}

pub(super) fn compile_clause(
    rule: RuleOrdinal,
    clause_in_rule: Count,
    clause: &MatchClause,
    st: &mut PackState,
    max_kind: &mut Count,
) -> Result<DraftClause, DirectCompileError> {
    let mut has_w = Flag::Lowered;
    let mut uses_idx = Flag::Lowered;
    let mut anc_count_slots = Vec::new();
    for cond in clause.conditions.iter().chain(
        clause
            .or_groups
            .iter()
            .flat_map(|g| g.0.iter().flat_map(|b| b.iter())),
    ) {
        if classify::has_win(&cond.left) == Flag::Raised
            || classify::has_win(&cond.right) == Flag::Raised
        {
            has_w = Flag::Raised;
        }
        if classify::val_uses_field_index(&cond.left) == Flag::Raised
            || classify::val_uses_field_index(&cond.right) == Flag::Raised
        {
            uses_idx = Flag::Raised;
        }
        classify::collect_anc_count_slots(&cond.left, &mut anc_count_slots);
        classify::collect_anc_count_slots(&cond.right, &mut anc_count_slots);
    }
    let needs_anc_capture = if anc_count_slots.is_empty() {
        Flag::Lowered
    } else {
        Flag::Raised
    };
    let mut ctx = ShapeCtx {
        pack: st,
        max_kind: *max_kind,
        needs_tokens: Flag::Lowered,
        needs_cfg: Flag::Lowered,
        literal_groups: Vec::new(),
        regex_ids: Vec::new(),
        uses_index: uses_idx,
        has_window: has_w,
        needs_anc_capture,
    };
    let mut root = shape::compile_shape(&clause.root, &mut ctx, Flag::Raised, Flag::Raised)?;
    *max_kind = ctx.max_kind;
    let ShapeCtx {
        needs_tokens,
        mut needs_cfg,
        mut literal_groups,
        mut regex_ids,
        ..
    } = ctx;
    let mut seen = BTreeSet::new();
    let outer = BTreeSet::new();
    shape_validate::validate_shape(&root, &mut seen, &outer)?;
    let (mut file_guards, mut raw_conditions, mut col_slots) =
        (Vec::new(), Vec::new(), BTreeSet::new());
    for cond in &clause.conditions {
        conditions::validate_cond_regex(&clause.root, cond)?;
        let c = conditions::compile_cond(cond)?;
        for r in &c.reads {
            if classify::is_flow(r.property) == Flag::Raised {
                needs_cfg = Flag::Raised;
            }
            if classify::is_col(r.property) == Flag::Raised {
                col_slots.extend([r.slot]);
            }
        }
        if classify::is_file_only(cond) == Flag::Raised {
            file_guards.push(c);
        } else {
            if cond.comparison == Comparison::Matches
                && matches!(
                    cond.left,
                    MatchValue::Read(_, MatchProperty::Text | MatchProperty::Op)
                )
                && let MatchValue::Bytes(pat) = &cond.right
            {
                screening_policy::screen_pos_regex(
                    CompilerStr(pat.as_ref()),
                    &mut st.needles,
                    &mut literal_groups,
                );
            }
            raw_conditions.push(c);
        }
    }
    let OrGroupSplit {
        file_or_groups,
        mut or_groups,
    } = conditions::compile_or_groups(&clause.root, &clause.or_groups, &mut needs_cfg)?;
    for og in &or_groups {
        for br in &og.0 {
            for c in br {
                for r in &c.reads {
                    if classify::is_col(r.property) == Flag::Raised {
                        col_slots.extend([r.slot]);
                    }
                }
            }
        }
    }
    let mut conditions = Vec::with_capacity(raw_conditions.len());
    for c in raw_conditions {
        let expands_slot = c.reads.iter().any(|r| col_slots.contains(&r.slot));
        if pushdown_facts::try_push_fact_test(&mut root, &c) == Flag::Raised && !expands_slot {
            continue;
        }
        conditions.push(c);
    }
    pushdown::push_text_op_tests(&mut root, &mut conditions, &col_slots);
    screening::screen_pushed_shape(
        &root,
        &mut st.needles,
        &mut literal_groups,
        &mut st.regexes,
        &mut regex_ids,
    );
    pushdown_facts::push_single_slot_or_groups(&mut root, &mut or_groups, &col_slots);
    edge_order::hoist_cheap_structural_guards(&mut root, has_w);
    join_pushdown::push_join_tests(&mut root, &mut conditions, &col_slots);
    mark_keyed_order_guards(&mut root, &conditions);
    edge_order::hoist_cheap_structural_guards(&mut root, has_w);
    edge_order::mark_row_independent_edges(&mut root);
    conditions.sort_by_key(|c| conditions::cond_stage(c, &col_slots));
    let policy = screening_policy::compile_policy(&clause.suppression, st)?;
    let max_root_end = gates::extract_max_end(&root, &conditions);
    let root_capture_unanchored = clause
        .root
        .tests
        .iter()
        .find_map(|t| match t {
            StructuralTest::Capture(p) => {
                Some(regex_opt::is_unanchored_regex(CompilerStr(p.as_ref())))
            }
            _ => None,
        })
        .unwrap_or(Flag::Lowered);
    let derived = gates::derive_needles_and_flags(&mut root);
    let reuses_root_tokens = if root.edges.iter().any(|e| {
        e.target.element != MatchElement::Node
            && e.target.edges.iter().any(|se| {
                matches!(
                    se.navigation,
                    Navigation::After
                        | Navigation::Before
                        | Navigation::Prev
                        | Navigation::Prior
                        | Navigation::Next
                        | Navigation::Leading
                )
            })
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let token_root = if matches!(root.element, MatchElement::Token | MatchElement::Element) {
        let sib = root.edges.iter().any(|e| {
            matches!(
                e.navigation,
                Navigation::After
                    | Navigation::Before
                    | Navigation::Prev
                    | Navigation::Prior
                    | Navigation::Next
                    | Navigation::Leading
            )
        });
        let unanchored_regex = match (root_capture_unanchored, &root.capture_pattern) {
            (Flag::Raised, CapturePattern::Group(re)) => TokenRootPattern::Unanchored(re.clone()),
            _ => TokenRootPattern::Any,
        };
        let whole_tokens = if root.uses_index == Flag::Raised || sib {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        TokenRootPresence::Token(TokenRootMeta {
            kinds: root.kinds.clone(),
            whole_tokens,
            unanchored_regex,
        })
    } else {
        TokenRootPresence::NodeOnly
    };
    let needs_ancestors = if uses_idx == Flag::Raised
        || needs_anc_capture == Flag::Raised
        || classify::shape_needs_ancestors(&root) == Flag::Raised
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    Ok(DraftClause {
        clause: CompiledClause {
            rule,
            clause_in_rule,
            vm: VmProgram::default(),
            root_needles: Box::new([]),
            token_root,
            line_spatial: clause.root.line_spatial.clone(),
            anc_count_slots: anc_count_slots.into_boxed_slice(),
            extent: clause.extent,
            file_guards: file_guards.into_boxed_slice(),
            file_or_groups: file_or_groups.into_boxed_slice(),
            conditions: conditions.into_boxed_slice(),
            or_groups: or_groups.into_boxed_slice(),
            policy,
            literal_groups: literal_groups.into_boxed_slice(),
            regex_ids: regex_ids.into_boxed_slice(),
            needs_tokens,
            needs_cfg,
            has_window: has_w,
            uses_index: uses_idx,
            first_byte: derived.first_byte.0,
            root_needs_tokens: derived.root_needs_tokens,
            reuses_root_tokens,
            needs_ancestors,
            direct_emit: Flag::Lowered,
            descend_bits: DescendBits::default(),
            descend_unknown: Flag::Lowered,
        },
        root,
        max_end: max_root_end,
    })
}
