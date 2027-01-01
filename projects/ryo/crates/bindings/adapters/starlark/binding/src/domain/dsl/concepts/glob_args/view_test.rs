//! Behavioral proof for `GlobOptionView` streaming and power-of-two `Vec` capacity preflight.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::super::types::DslByteBudget;
use super::super::ir_call::types::{ArgIdx, ArgNode, CallInput, NamedArg, RyoData};
use super::super::ir_expr::types::{ModifierOp, ModifierPayload};
use super::super::ir_handle::types::DirFilterCompat;
use super::super::ir_ids::types::{StarAttr, StarText, TickCount};
use super::super::value_text::constants as val_const;
use super::types::{GlobBuildState, GlobVecLen};
use super::view::GlobOptionView;
use ryo::query::select::{Query, Selector};

#[test]
fn streams_mixed_path_matches_and_rejects_power_of_two_vec_doubling_before_push() {
    let modifier = RyoData::Modifier(
        ModifierOp::Not,
        Box::new(ModifierPayload::TextList(vec![
            StarText(Box::from("^foo/")),
            StarText(Box::from("^bar/")),
        ])),
    );
    let input = CallInput {
        nodes: vec![
            ArgNode::Ryo(&modifier),
            ArgNode::Text(StarAttr("^src/")),
            ArgNode::List(vec![ArgIdx(0_usize), ArgIdx(1_usize)]),
        ],
        pos: Vec::new(),
        named: Vec::new(),
    };
    let init = GlobBuildState {
        scope: Selector::glob("*.rs"),
        used_bytes: TickCount(128_usize),
        dir_compat: DirFilterCompat::Allowed,
        exclude_count: GlobVecLen(0_usize),
        module_count: GlobVecLen(0_usize),
        path_match_count: GlobVecLen(0_usize),
        path_exclude_count: GlobVecLen(0_usize),
        path_prefix_count: GlobVecLen(0_usize),
        path_suffix_count: GlobVecLen(0_usize),
    };
    let built = GlobOptionView(&input)
        .apply_option(
            init,
            val_const::KW_PATH_MATCHES,
            ArgIdx(2_usize),
            DslByteBudget(constants::MAX_DSL_NATIVE_BYTES),
        )
        .expect("mixed path_matches must stream cleanly");
    assert_eq!(built.path_match_count, GlobVecLen(1_usize));
    assert_eq!(built.path_exclude_count, GlobVecLen(2_usize));
    assert_eq!(
        Query::from(built.scope.into_selector()),
        Query::from(
            Selector::glob("*.rs")
                .path_excludes("^foo/")
                .path_excludes("^bar/")
                .path_matches("^src/")
                .into_selector()
        )
    );

    let big_mod = RyoData::Modifier(
        ModifierOp::Not,
        Box::new(ModifierPayload::TextList(vec![
            StarText(Box::from(
                "xxxxxxx"
            ));
            1_024_usize
        ])),
    );
    let big_input = CallInput {
        nodes: vec![
            ArgNode::Ryo(&big_mod),
            ArgNode::List(vec![ArgIdx(0_usize); 1_025_usize]),
        ],
        pos: Vec::new(),
        named: Vec::new(),
    };
    let big_init = GlobBuildState {
        scope: Selector::glob("*.rs"),
        used_bytes: TickCount(128_usize),
        dir_compat: DirFilterCompat::Allowed,
        exclude_count: GlobVecLen(0_usize),
        module_count: GlobVecLen(0_usize),
        path_match_count: GlobVecLen(0_usize),
        path_exclude_count: GlobVecLen(0_usize),
        path_prefix_count: GlobVecLen(0_usize),
        path_suffix_count: GlobVecLen(0_usize),
    };
    let rejected = GlobOptionView(&big_input).apply_option(
        big_init,
        val_const::KW_PATH_MATCHES,
        ArgIdx(1_usize),
        DslByteBudget(constants::MAX_DSL_NATIVE_BYTES),
    );
    assert!(
        matches!(&rejected, Err(DslError::Fault(msg)) if msg.0.as_ref() == constants::ERR_NATIVE_BUDGET),
        "crossing 2^20 Vec<RegexPattern> doubling boundary must reject in preflight, got {rejected:?}"
    );
}

fn empty_glob_state() -> GlobBuildState {
    GlobBuildState {
        scope: Selector::glob("*.rs"),
        used_bytes: TickCount(128_usize),
        dir_compat: DirFilterCompat::Allowed,
        exclude_count: GlobVecLen(0_usize),
        module_count: GlobVecLen(0_usize),
        path_match_count: GlobVecLen(0_usize),
        path_exclude_count: GlobVecLen(0_usize),
        path_prefix_count: GlobVecLen(0_usize),
        path_suffix_count: GlobVecLen(0_usize),
    }
}

#[test]
fn geometric_vec_doubling_accepts_512_and_rejects_513_and_preflights_all_five_str_options() {
    let mod16 = RyoData::Modifier(
        ModifierOp::Not,
        Box::new(ModifierPayload::TextList(vec![
            StarText(Box::from(
                "xxxxxxxxxxxxxxxx"
            ));
            1_024_usize
        ])),
    );
    let input_512 = CallInput {
        nodes: vec![
            ArgNode::Ryo(&mod16),
            ArgNode::List(vec![ArgIdx(0_usize); 512_usize]),
        ],
        pos: Vec::new(),
        named: Vec::new(),
    };
    let built_512 = GlobOptionView(&input_512)
        .apply_option(
            empty_glob_state(),
            val_const::KW_PATH_MATCHES,
            ArgIdx(1_usize),
            DslByteBudget(constants::MAX_DSL_NATIVE_BYTES),
        )
        .expect("N=512 (2^19 entries, 24 MiB total) must succeed under 32 MiB");
    assert_eq!(built_512.path_exclude_count, GlobVecLen(524_288_usize));

    let input_513 = CallInput {
        nodes: vec![
            ArgNode::Ryo(&mod16),
            ArgNode::List(vec![ArgIdx(0_usize); 513_usize]),
        ],
        pos: Vec::new(),
        named: Vec::new(),
    };
    let rej_513 = GlobOptionView(&input_513).apply_option(
        empty_glob_state(),
        val_const::KW_PATH_MATCHES,
        ArgIdx(1_usize),
        DslByteBudget(constants::MAX_DSL_NATIVE_BYTES),
    );
    assert!(
        matches!(&rej_513, Err(DslError::Fault(msg)) if msg.0.as_ref() == constants::ERR_NATIVE_BUDGET),
        "N=513 (2^19+1024 -> 2^20 doubling = 32.03 MiB) must reject pre-push, got {rej_513:?}"
    );

    let long_pat = "x".repeat(11_140_usize);
    let str_input = CallInput {
        nodes: vec![
            ArgNode::Text(StarAttr(long_pat.as_str())),
            ArgNode::List(vec![ArgIdx(0_usize); 1_500_usize]),
        ],
        pos: Vec::new(),
        named: Vec::new(),
    };
    let keys = [
        val_const::KW_EXCLUDE,
        val_const::KW_MODULE,
        val_const::KW_PATH_EXCLUDES,
        val_const::KW_PATH_PREFIXES,
        val_const::KW_PATH_SUFFIXES,
    ];
    for key in keys {
        let rej = GlobOptionView(&str_input).apply_option(
            empty_glob_state(),
            key,
            ArgIdx(1_usize),
            DslByteBudget(16_760_000_usize),
        );
        assert!(
            matches!(&rej, Err(DslError::Fault(msg)) if msg.0.as_ref() == constants::ERR_NATIVE_BUDGET),
            "glob str option `{}` with 1500 x 11140B must reject in preflight before pushing, got {rej:?}",
            key.0
        );
    }
}

#[test]
fn preflight_all_rejects_mixed_glob_options_in_both_argument_orders_before_mutation() {
    let long_pat = "x".repeat(11_140_usize);
    let nodes = vec![
        ArgNode::Text(StarAttr(long_pat.as_str())),
        ArgNode::List(vec![ArgIdx(0_usize); 1_499_usize]),
    ];
    let exclude_first = CallInput {
        nodes: nodes.clone(),
        pos: Vec::new(),
        named: vec![
            NamedArg {
                name: val_const::KW_EXCLUDE,
                value: ArgIdx(1_usize),
            },
            NamedArg {
                name: val_const::KW_MODULE,
                value: ArgIdx(0_usize),
            },
        ],
    };
    let module_first = CallInput {
        nodes,
        pos: Vec::new(),
        named: vec![
            NamedArg {
                name: val_const::KW_MODULE,
                value: ArgIdx(0_usize),
            },
            NamedArg {
                name: val_const::KW_EXCLUDE,
                value: ArgIdx(1_usize),
            },
        ],
    };
    for (label, input) in [
        ("exclude_then_module", &exclude_first),
        ("module_then_exclude", &module_first),
    ] {
        let rej = GlobOptionView(input)
            .preflight_all(TickCount(132_usize), DslByteBudget(16_760_000_usize));
        assert!(
            matches!(&rej, Err(DslError::Fault(msg)) if msg.0.as_ref() == constants::ERR_NATIVE_BUDGET),
            "{label} must reject in whole-call Phase-1 preflight, got {rej:?}"
        );
    }

    let mod16 = RyoData::Modifier(
        ModifierOp::Not,
        Box::new(ModifierPayload::TextList(vec![
            StarText(Box::from(
                "xxxxxxxxxxxxxxxx"
            ));
            1_024_usize
        ])),
    );
    let regex_nodes = vec![
        ArgNode::Ryo(&mod16),
        ArgNode::List(vec![ArgIdx(0_usize); 512_usize]),
        ArgNode::Text(StarAttr("x")),
    ];
    let matches_first = CallInput {
        nodes: regex_nodes.clone(),
        pos: Vec::new(),
        named: vec![
            NamedArg {
                name: val_const::KW_PATH_MATCHES,
                value: ArgIdx(1_usize),
            },
            NamedArg {
                name: val_const::KW_PATH_EXCLUDES,
                value: ArgIdx(2_usize),
            },
        ],
    };
    let path_excludes_first = CallInput {
        nodes: regex_nodes,
        pos: Vec::new(),
        named: vec![
            NamedArg {
                name: val_const::KW_PATH_EXCLUDES,
                value: ArgIdx(2_usize),
            },
            NamedArg {
                name: val_const::KW_PATH_MATCHES,
                value: ArgIdx(1_usize),
            },
        ],
    };
    for (label, input) in [
        ("matches_then_excludes", &matches_first),
        ("excludes_then_matches", &path_excludes_first),
    ] {
        let rej = GlobOptionView(input).preflight_all(
            TickCount(132_usize),
            DslByteBudget(constants::MAX_DSL_NATIVE_BYTES),
        );
        assert!(
            matches!(&rej, Err(DslError::Fault(msg)) if msg.0.as_ref() == constants::ERR_NATIVE_BUDGET),
            "{label} sharing path_exclude_count across 2^19+1 must reject in whole-call Phase-1 preflight, got {rej:?}"
        );
    }
}
