//! Behavioral proof for `PredApplyView`, `PredBytesView`, and `PredPreflightView`.

use super::super::super::constants;
use super::super::super::types::DslByteBudget;
use super::super::args::types::ReservedKwargs;
use super::super::ir_call::types::{ArgIdx, ArgNode, CallInput, NamedArg, RyoData};
use super::super::ir_expr::types::{InlinePred, ModifierOp, ModifierPayload, PredKey, PredValue};
use super::super::ir_handle::types::{
    SelectorSeed, SelectorStep, StarSelector, StarStage, StepHandle,
};
use super::super::ir_ids::types::{StarAttr, StarInt, StarText, TickCount};
use super::super::materialize::view::MaterializeView;
use super::super::pred_args::view::{PredArgsView, PredPreflightView};
use super::view::{PredApplyView, PredBytesView};
use ryo::query::select::{Cond, Kinds, NodeVar, Selector};

#[test]
fn applies_inline_text_predicate_onto_ast_selector() {
    let root = NodeVar::root();
    let preds = PredApplyView(StarStage::Ast)
        .compile_inline_preds(
            root,
            vec![InlinePred {
                key: PredKey::Text,
                value: PredValue::Text(StarText(Box::from("eval"))),
            }],
        )
        .expect("compile text pred");
    let sel = StarSelector {
        step: StepHandle::from(SelectorStep::Seed(SelectorSeed::Ast {
            kinds: Kinds::one("ident"),
            var: root,
            preds,
        })),
        stage: StarStage::Ast,
        cursor_var: root,
        primary_var: root,
        node_count: TickCount(1_usize),
        cond_count: TickCount(0_usize),
        field_count: TickCount(0_usize),
        payload_bytes: TickCount(128_usize),
        step_bytes: TickCount(128_usize),
    };
    let applied = MaterializeView(&sel).materialize().expect("valid selector");
    assert_eq!(applied, Selector::ast("ident").bind(root).text("eval"));
}

#[test]
fn check_any_counts_every_branch_cond_and_preflight_upper_bounds_compiled_bytes() {
    let root = NodeVar::root();
    let budget = DslByteBudget(constants::MAX_DSL_NATIVE_BYTES);

    // 1) Disjunctive starts_with list: cond_count == items.len() and bytes >= next_pow2 * size_of::<Cond>().
    let disj_input = CallInput {
        nodes: vec![
            ArgNode::Text(StarAttr("alpha")),
            ArgNode::Text(StarAttr("beta")),
            ArgNode::Text(StarAttr("gamma")),
            ArgNode::List(vec![ArgIdx(0_usize), ArgIdx(1_usize), ArgIdx(2_usize)]),
        ],
        pos: Vec::new(),
        named: vec![NamedArg {
            name: StarAttr("starts_with"),
            value: ArgIdx(3_usize),
        }],
    };
    let disj_pre = PredPreflightView(&disj_input)
        .preflight_inline_preds(
            StarStage::Ast,
            ReservedKwargs::None,
            TickCount(0_usize),
            budget,
        )
        .expect("preflight disjunctive starts_with");
    let disj_parsed = PredArgsView(&disj_input)
        .parse_inline_preds(ReservedKwargs::None, budget)
        .expect("parse disjunctive starts_with");
    let disj_compiled = PredApplyView(StarStage::Ast)
        .compile_inline_preds(root, disj_parsed)
        .expect("compile disjunctive starts_with");
    assert_eq!(
        PredBytesView(&disj_compiled).cond_count(),
        TickCount(3_usize),
        "3-branch CheckAny must report cond_count == 3"
    );
    assert_eq!(disj_pre.conds, TickCount(3_usize));
    let disj_actual = PredBytesView(&disj_compiled).bytes();
    assert!(
        disj_actual.0 >= 4_usize.saturating_mul(size_of::<Cond>()),
        "3-branch CheckAny must price >= 4 Cond slots, got {}",
        disj_actual.0
    );
    assert!(
        disj_pre.bytes.0 >= disj_actual.0,
        "preflight ({}) must upper-bound compiled CheckAny bytes ({})",
        disj_pre.bytes.0,
        disj_actual.0
    );
}

#[test]
fn preflight_upper_bounds_not_affix_ordered_line_tag_and_file_preds() {
    let root = NodeVar::root();
    let budget = DslByteBudget(constants::MAX_DSL_NATIVE_BYTES);
    let not_list_mod = RyoData::Modifier(
        ModifierOp::Not,
        Box::new(ModifierPayload::TextList(vec![
            StarText(Box::from("foo")),
            StarText(Box::from("bar")),
        ])),
    );
    let gt_one_mod = RyoData::Modifier(
        ModifierOp::Gt,
        Box::new(ModifierPayload::Number(StarInt(1_i64))),
    );
    let cases = [
        (
            "not_starts_with_list",
            StarStage::Ast,
            CallInput {
                nodes: vec![ArgNode::Ryo(&not_list_mod)],
                pos: Vec::new(),
                named: vec![NamedArg {
                    name: StarAttr("starts_with"),
                    value: ArgIdx(0_usize),
                }],
            },
            2_usize,
        ),
        (
            "line_gt_1",
            StarStage::Ast,
            CallInput {
                nodes: vec![ArgNode::Ryo(&gt_one_mod)],
                pos: Vec::new(),
                named: vec![NamedArg {
                    name: StarAttr("line"),
                    value: ArgIdx(0_usize),
                }],
            },
            1_usize,
        ),
        (
            "tag_str",
            StarStage::Ast,
            CallInput {
                nodes: vec![ArgNode::Text(StarAttr("call"))],
                pos: Vec::new(),
                named: vec![NamedArg {
                    name: StarAttr("tag"),
                    value: ArgIdx(0_usize),
                }],
            },
            0_usize,
        ),
        (
            "file_str",
            StarStage::Ast,
            CallInput {
                nodes: vec![ArgNode::Text(StarAttr("src/lib.rs"))],
                pos: Vec::new(),
                named: vec![NamedArg {
                    name: StarAttr("file"),
                    value: ArgIdx(0_usize),
                }],
            },
            1_usize,
        ),
    ];
    for (label, stage, input, expected_conds) in cases {
        let pre = PredPreflightView(&input)
            .preflight_inline_preds(stage, ReservedKwargs::None, TickCount(0_usize), budget)
            .expect("preflight must succeed");
        let parsed = PredArgsView(&input)
            .parse_inline_preds(ReservedKwargs::None, budget)
            .expect("parse must succeed");
        let compiled = PredApplyView(stage)
            .compile_inline_preds(root, parsed)
            .expect("compile must succeed");
        let actual_conds = PredBytesView(&compiled).cond_count();
        let actual = PredBytesView(&compiled).bytes();
        assert_eq!(
            actual_conds,
            TickCount(expected_conds),
            "case `{label}` compiled cond_count mismatch"
        );
        assert_eq!(pre.conds, actual_conds);
        assert!(pre.bytes.0 >= actual.0);
    }
}

#[test]
fn preflight_matches_compiled_cond_count_across_ast_and_contents_stages() {
    let root = NodeVar::root();
    let budget = DslByteBudget(constants::MAX_DSL_NATIVE_BYTES);
    let not_zero_mod = RyoData::Modifier(
        ModifierOp::Not,
        Box::new(ModifierPayload::Number(StarInt(0_i64))),
    );
    let cases = [
        ("text_not_zero_ast", StarStage::Ast, "text", 1_usize),
        ("scope_id_not_zero_ast", StarStage::Ast, "scope_id", 0_usize),
        (
            "scope_id_not_zero_contents",
            StarStage::Contents,
            "scope_id",
            1_usize,
        ),
    ];
    for (label, stage, key, expected_conds) in cases {
        let input = CallInput {
            nodes: vec![ArgNode::Ryo(&not_zero_mod)],
            pos: Vec::new(),
            named: vec![NamedArg {
                name: StarAttr(key),
                value: ArgIdx(0_usize),
            }],
        };
        let pre = PredPreflightView(&input)
            .preflight_inline_preds(stage, ReservedKwargs::None, TickCount(0_usize), budget)
            .expect("preflight must succeed");
        let parsed = PredArgsView(&input)
            .parse_inline_preds(ReservedKwargs::None, budget)
            .expect("parse must succeed");
        let compiled = PredApplyView(stage)
            .compile_inline_preds(root, parsed)
            .expect("compile must succeed");
        let actual_conds = PredBytesView(&compiled).cond_count();
        assert_eq!(
            actual_conds,
            TickCount(expected_conds),
            "case `{label}` compiled cond_count mismatch"
        );
        assert_eq!(
            pre.conds, actual_conds,
            "case `{label}` preflight conds must exactly match compiled cond_count"
        );
        assert!(pre.bytes.0 >= PredBytesView(&compiled).bytes().0);
    }
}
