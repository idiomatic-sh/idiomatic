//! Public contract tests for `direct_walk` using independent literal traces and `PointLog` proofs.

use crate::direct_walk_fixture::{StaticProvider, TraceVisitor, VisitorRule};
use crate::direct_walk_swap::{
    CountingVisitor, RecoverableVisitor, RejectingProvider, SwapProvider,
};
use crate::recorder::PointLog;
use crate::subject::direct_walk;
use crate::subject::direct_walk::concepts::file_walker;
use crate::subject::direct_walk::interface::DirectWalkServicePort as _;
use crate::subject::direct_walk::schema::{FileSelection, WalkAction};
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::{SyntaxAcceptance, TokenDemand};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Instrumentation point name for `direct_walk::service`.
const DIRECT_WALK_POINT: &str = "ryo_engine::direct_walk::service";
/// Instrumentation point name for `file_walker::service`.
const FILE_WALKER_POINT: &str = "ryo_engine::direct_walk::concepts::file_walker::service";

#[test]
fn full_preorder_walk_emits_exact_ordered_trace_and_sibling_slices() {
    let provider = StaticProvider::tree(2_usize);
    let parses = Rc::clone(&provider.parse_calls);
    let children_calls = Rc::clone(&provider.children_calls);
    let log = PointLog::default();
    let (visitor, trace) = TraceVisitor::new(VisitorRule {
        file: FileSelection::Parse(
            TokenDemand::NodesOnly,
            ryo_language::walk::concepts::syntax_tree::schema::FlowDemand::Dormant,
        ),
        skip_kind: 0_u16,
        reject_kind: 0_u16,
    });
    let walker = file_walker::factory::new(visitor, log.clone());
    let mut service = direct_walk::factory::new(provider, walker, log.clone());

    assert_eq!(
        service.walk_file("src/a.ts".into(), b"0123456789".as_slice().into()),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(parses.get(), 1_usize);
    assert_eq!(children_calls.get(), 5_usize);
    assert_eq!(
        *trace.borrow(),
        vec![
            (1_u16, 0_u64, vec![], vec![1_u16], 0_usize),
            (2_u16, 1_u64, vec![1_u16], vec![2_u16, 3_u16], 0_usize),
            (
                4_u16,
                2_u64,
                vec![1_u16, 2_u16],
                vec![4_u16, 5_u16],
                0_usize
            ),
            (
                5_u16,
                3_u64,
                vec![1_u16, 2_u16],
                vec![4_u16, 5_u16],
                1_usize
            ),
            (3_u16, 4_u64, vec![1_u16], vec![2_u16, 3_u16], 1_usize),
        ]
    );
    log.assert_all_balanced();
    assert_eq!(log.pair(DIRECT_WALK_POINT), (1_usize, 1_usize));
    assert_eq!(log.pair(FILE_WALKER_POINT), (1_usize, 1_usize));
    assert_eq!(log.count_sum(FILE_WALKER_POINT, "nodes_visited"), 5_u64);
    assert_eq!(log.count_sum(FILE_WALKER_POINT, "subtrees_skipped"), 0_u64);
}

#[test]
fn skip_subtree_prunes_1024_children_without_querying_them() {
    let provider = StaticProvider::tree(1_024_usize);
    let children_calls = Rc::clone(&provider.children_calls);
    let log = PointLog::default();
    let (visitor, trace) = TraceVisitor::new(VisitorRule {
        file: FileSelection::Parse(
            TokenDemand::NodesOnly,
            ryo_language::walk::concepts::syntax_tree::schema::FlowDemand::Dormant,
        ),
        skip_kind: 2_u16,
        reject_kind: 0_u16,
    });
    let walker = file_walker::factory::new(visitor, log.clone());
    let mut service = direct_walk::factory::new(provider, walker, Off);

    assert_eq!(
        service.walk_file("src/wide.ts".into(), b"x".as_slice().into()),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        *trace.borrow(),
        vec![
            (1_u16, 0_u64, vec![], vec![1_u16], 0_usize),
            (2_u16, 1_u64, vec![1_u16], vec![2_u16, 3_u16], 0_usize),
            (3_u16, 2_u64, vec![1_u16], vec![2_u16, 3_u16], 1_usize),
        ]
    );
    assert_eq!(children_calls.get(), 2_usize);
    log.assert_all_balanced();
    assert_eq!(log.pair(FILE_WALKER_POINT), (1_usize, 1_usize));
    assert_eq!(log.count_sum(FILE_WALKER_POINT, "nodes_visited"), 3_u64);
    assert_eq!(log.count_sum(FILE_WALKER_POINT, "subtrees_skipped"), 1_u64);
}

#[test]
fn pre_parse_skip_and_parser_rejection_emit_counts_once() {
    let skip_log = PointLog::default();
    let skip_provider = StaticProvider::tree(2_usize);
    let skip_parses = Rc::clone(&skip_provider.parse_calls);
    let (skip_visitor, skip_trace) = TraceVisitor::new(VisitorRule {
        file: FileSelection::Skip,
        skip_kind: 0_u16,
        reject_kind: 0_u16,
    });
    let mut skip_service = direct_walk::factory::new(
        skip_provider,
        file_walker::factory::new(skip_visitor, skip_log.clone()),
        skip_log.clone(),
    );
    assert_eq!(
        skip_service.enter_directory("tests/unit".into()),
        Ok(WalkAction::SkipSubtree)
    );
    assert_eq!(
        skip_service.enter_directory("src".into()),
        Ok(WalkAction::Descend)
    );
    assert_eq!(skip_log.pair(DIRECT_WALK_POINT), (2_usize, 2_usize));
    assert_eq!(
        skip_service.walk_file("types.d.ts".into(), b"export {}".as_slice().into()),
        Ok(SyntaxAcceptance::Undetermined)
    );
    assert_eq!(skip_parses.get(), 0_usize);
    assert!(skip_trace.borrow().is_empty());
    skip_log.assert_all_balanced();
    assert_eq!(skip_log.pair(DIRECT_WALK_POINT), (3_usize, 3_usize));
    assert_eq!(skip_log.pair(FILE_WALKER_POINT), (1_usize, 1_usize));
    assert_eq!(
        skip_log.count_sum(FILE_WALKER_POINT, "nodes_visited"),
        0_u64
    );
    assert_eq!(
        skip_log.count_sum(FILE_WALKER_POINT, "subtrees_skipped"),
        1_u64
    );

    let parse_reject_log = PointLog::default();
    let (parse_reject_visitor, _) = TraceVisitor::new(VisitorRule {
        file: FileSelection::Parse(
            TokenDemand::NodesOnly,
            ryo_language::walk::concepts::syntax_tree::schema::FlowDemand::Dormant,
        ),
        skip_kind: 0_u16,
        reject_kind: 0_u16,
    });
    let mut parse_reject_service = direct_walk::factory::new(
        RejectingProvider,
        file_walker::factory::new(parse_reject_visitor, parse_reject_log.clone()),
        parse_reject_log.clone(),
    );
    assert_eq!(
        parse_reject_service.walk_file("broken.ts".into(), b"???".as_slice().into()),
        Err(WalkError::Rejected)
    );
    parse_reject_log.assert_all_balanced();
    assert_eq!(parse_reject_log.pair(DIRECT_WALK_POINT), (1_usize, 1_usize));
    assert_eq!(parse_reject_log.pair(FILE_WALKER_POINT), (1_usize, 1_usize));
    assert_eq!(
        parse_reject_log.count_sum(FILE_WALKER_POINT, "nodes_visited"),
        0_u64
    );
    assert_eq!(
        parse_reject_log.count_sum(FILE_WALKER_POINT, "subtrees_skipped"),
        0_u64
    );
}

#[test]
fn selection_and_visitor_rejections_emit_counts_once_and_recover() {
    let recovery_log = PointLog::default();
    let visited = Rc::new(RefCell::new(Vec::new()));
    let rejections_left = Rc::new(Cell::new(1_usize));
    let mut recovery_service = direct_walk::factory::new(
        StaticProvider::tree(2_usize),
        file_walker::factory::new(
            RecoverableVisitor {
                fail_file: "bad_select.ts",
                reject_kind: 2_u16,
                rejections_left: Rc::clone(&rejections_left),
                visited: Rc::clone(&visited),
            },
            recovery_log.clone(),
        ),
        recovery_log.clone(),
    );
    assert_eq!(
        recovery_service.walk_file("bad_select.ts".into(), b"a".as_slice().into()),
        Err(WalkError::Rejected)
    );
    assert_eq!(recovery_log.pair(FILE_WALKER_POINT), (1_usize, 1_usize));
    assert_eq!(
        recovery_log.count_sum(FILE_WALKER_POINT, "nodes_visited"),
        0_u64
    );

    assert_eq!(
        recovery_service.walk_file("mid_fail.ts".into(), b"b".as_slice().into()),
        Err(WalkError::Rejected)
    );
    assert_eq!(*visited.borrow(), vec![(1_u16, 0_u64), (2_u16, 1_u64)]);
    assert_eq!(recovery_log.pair(FILE_WALKER_POINT), (2_usize, 2_usize));
    assert_eq!(
        recovery_log.count_sum(FILE_WALKER_POINT, "nodes_visited"),
        2_u64
    );

    assert_eq!(
        recovery_service.walk_file("healthy.ts".into(), b"c".as_slice().into()),
        Ok(SyntaxAcceptance::Accepted)
    );
    assert_eq!(
        *visited.borrow(),
        vec![
            (1_u16, 0_u64),
            (2_u16, 1_u64),
            (4_u16, 2_u64),
            (5_u16, 3_u64),
            (3_u16, 4_u64),
        ]
    );
    recovery_log.assert_all_balanced();
    assert_eq!(recovery_log.pair(DIRECT_WALK_POINT), (3_usize, 3_usize));
    assert_eq!(recovery_log.pair(FILE_WALKER_POINT), (3_usize, 3_usize));
    assert_eq!(
        recovery_log.count_sum(FILE_WALKER_POINT, "nodes_visited"),
        7_u64
    );
    assert_eq!(
        recovery_log.count_sum(FILE_WALKER_POINT, "subtrees_skipped"),
        0_u64
    );
}

#[test]
fn public_dependency_injection_swaps_provider_and_visitor_with_equivalent_telemetry() {
    let expected_trace = vec![
        (1_u16, 0_u64, vec![], vec![1_u16], 0_usize),
        (2_u16, 1_u64, vec![1_u16], vec![2_u16, 3_u16], 0_usize),
        (3_u16, 2_u64, vec![1_u16], vec![2_u16, 3_u16], 1_usize),
    ];

    let baseline_log = PointLog::default();
    let (baseline_visitor, baseline_trace) = TraceVisitor::new(VisitorRule {
        file: FileSelection::Parse(
            TokenDemand::NodesOnly,
            ryo_language::walk::concepts::syntax_tree::schema::FlowDemand::Dormant,
        ),
        skip_kind: 0_u16,
        reject_kind: 0_u16,
    });
    let mut baseline = direct_walk::factory::new(
        StaticProvider::tree(0_usize),
        file_walker::factory::new(baseline_visitor, baseline_log.clone()),
        baseline_log.clone(),
    );
    assert_eq!(
        baseline.walk_file("same.ts".into(), b"z".as_slice().into()),
        Ok(SyntaxAcceptance::Accepted)
    );

    let swapped_log = PointLog::default();
    let swapped_trace = Rc::new(RefCell::new(Vec::new()));
    let mut swapped = direct_walk::factory::new(
        SwapProvider,
        file_walker::factory::new(
            CountingVisitor(Rc::clone(&swapped_trace)),
            swapped_log.clone(),
        ),
        swapped_log.clone(),
    );
    assert_eq!(
        swapped.walk_file("same.ts".into(), b"z".as_slice().into()),
        Ok(SyntaxAcceptance::Accepted)
    );

    assert_eq!(*baseline_trace.borrow(), expected_trace);
    assert_eq!(*swapped_trace.borrow(), expected_trace);
    baseline_log.assert_all_balanced();
    swapped_log.assert_all_balanced();
    assert_eq!(baseline_log.pair(DIRECT_WALK_POINT), (1_usize, 1_usize));
    assert_eq!(baseline_log.pair(FILE_WALKER_POINT), (1_usize, 1_usize));
    assert_eq!(
        baseline_log.count_sum(FILE_WALKER_POINT, "nodes_visited"),
        3_u64
    );
    assert_eq!(
        baseline_log.count_sum(FILE_WALKER_POINT, "subtrees_skipped"),
        0_u64
    );
    assert_eq!(swapped_log.pair(DIRECT_WALK_POINT), (1_usize, 1_usize));
    assert_eq!(swapped_log.pair(FILE_WALKER_POINT), (1_usize, 1_usize));
    assert_eq!(
        swapped_log.count_sum(FILE_WALKER_POINT, "nodes_visited"),
        3_u64
    );
    assert_eq!(
        swapped_log.count_sum(FILE_WALKER_POINT, "subtrees_skipped"),
        0_u64
    );
}
