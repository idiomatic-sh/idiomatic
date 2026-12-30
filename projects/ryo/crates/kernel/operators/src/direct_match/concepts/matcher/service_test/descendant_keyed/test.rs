//! Unit proof for O(N) parent-linked `anc_pool` and O(D) `anc_counts` storage in `DescKeyIndex` (R2.05 / R3.06).

use super::super::super::interface::{MatcherServicePort as _, MatcherSessionServicePort as _};
use super::super::super::service::{MatcherService, MatcherSessionService};
use super::super::super::types::{NodeStep, RootTokenCache, VmMatchTarget};
use super::fixtures::{self, ChainNodeId};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::evaluator;
use crate::direct_match::concepts::flow_reachability;
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, SourceBytes};
use crate::direct_match::schema::FileContext;
use instrumentation::Off;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort as _;

#[test]
fn r2_05_depth_2000_chain_anc_pool_is_linear_with_exact_parent_semantics() {
    // Depth-2,000 chain of nested blocks (even depths = K_BLOCK, odd depths = K_DELETE),
    // each carrying a leaf K_NAME("x"), with `ancestor_count(n, K_BLOCK) >= 500`.
    // Verifies O(D) total storage across BOTH index anc_pool AND session/result anc_counts (R3.06).
    const K_MODULE: u16 = 1;
    const K_ALIAS: u16 = 2;
    const K_BLOCK: u16 = 3;
    const K_DELETE: u16 = 4;
    const K_NAME: u16 = 5;
    const DEPTH: usize = 2_000;

    let plan = fixtures::build_depth_chain_plan(K_MODULE, K_ALIAS, K_BLOCK, K_DELETE, K_NAME);
    let comp = compiler::factory::new(Off);
    let prog = comp
        .compile_with_capabilities(&[], fixtures::default_test_caps(), &[plan])
        .expect("compile depth-2000 keyed descendant plan");

    let tree =
        fixtures::build_depth_chain_tree(K_MODULE, K_ALIAS, K_BLOCK, K_DELETE, K_NAME, DEPTH);
    let matcher = MatcherService::new(Off);
    let mut scratch = matcher.new_scratch();
    let mut session = MatcherSessionService::from((&matcher, &mut scratch, &tree));
    let mut line_starts = Vec::new();
    let mut extra_ancestors = Vec::new();
    let mut hits = fixtures::empty_hits();
    let src = vec![b'x'; 4_000];
    let mut step = NodeStep {
        source: SourceBytes(&src),
        line_starts: &mut line_starts,
        base_ancestors: &[],
        base_anc_counts: &[],
        extra_ancestors: &mut extra_ancestors,
        line_tokens: &[],
    };
    session.begin_node(ChainNodeId(0), RootTokenCache::Direct);
    let mut target = VmMatchTarget {
        step: &mut step,
        hits: &mut hits,
    };
    session
        .match_root(
            &mut target,
            ClauseId(0),
            ChainNodeId(0),
            tree.node(ChainNodeId(0)),
            &prog.body.clauses[0],
        )
        .expect("match_root succeeds");

    let idx_pool_len = session.state_for_test().desc_index.slots[0].anc_pool.len();
    assert!(
        idx_pool_len <= 2_500,
        "R2.05: index anc_pool must be O(D) parent-linked (<= 2,500), got {idx_pool_len}"
    );
    let session_anc_peak = session.state_for_test().anc_pool_peak.0;
    assert!(
        session_anc_peak <= 2_500,
        "R3.06: session anc_pool peak must be O(D) (<= 2,500, NOT Theta(D^2)), got {session_anc_peak}"
    );
    assert_eq!(
        hits.headers.len(),
        DEPTH / 2,
        "exact parent guard must match only the 1,000 leaves under K_BLOCK, rejecting 1,000 under K_DELETE"
    );
    let retained_entries: usize = hits
        .headers
        .iter()
        .map(|hdr| usize::from(hdr.anc_len.0))
        .sum();
    assert_eq!(
        retained_entries,
        DEPTH / 2,
        "R3.06: retained hit ancestor entries must be O(D) (1,000, NOT Theta(D^2) ~500,000)"
    );

    let eval_svc = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let evaluated = fixtures::eval_hits(
        &eval_svc,
        &tree,
        &prog,
        FileContext::from("depth.txt"),
        SourceBytes(&src),
        &mut hits,
    )
    .expect("evaluate depth-2000 ancestor_count hits");
    // Even levels 0, 2, ..., 1998 have 1, 2, ..., 1000 K_BLOCK ancestors respectively;
    // those with >= 500 are levels 2*499 ..= 2*999 => 501 exact matches.
    assert_eq!(
        evaluated.len(),
        501,
        "R3.06: ancestor_count(n, K_BLOCK) >= 500 must select exact 501 deep leaves"
    );
}
