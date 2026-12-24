//! Allocation contract for `direct_walk` across deep multi-file unpruned walks and wide pruned walks.

use crate::direct_walk_deep::{CountOnlyVisitor, DeepChainProvider};
use crate::direct_walk_fixture::{StaticProvider, TraceVisitor, VisitorRule};
use crate::subject::direct_walk;
use crate::subject::direct_walk::concepts::file_walker;
use crate::subject::direct_walk::interface::DirectWalkServicePort as _;
use crate::subject::direct_walk::schema::FileSelection;
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_language::{SyntaxAcceptance, TokenDemand};
use std::cell::Cell;
use std::rc::Rc;

#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let wide_provider = StaticProvider::tree(1_024_usize);
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let (visitor, trace) = TraceVisitor::new(VisitorRule {
            file: FileSelection::Parse(
                TokenDemand::NodesOnly,
                ryo_language::walk::concepts::syntax_tree::schema::FlowDemand::Dormant,
            ),
            skip_kind: 2_u16,
            reject_kind: 0_u16,
        });
        let walker = file_walker::factory::new(visitor, Off);
        let mut service = direct_walk::factory::new(wide_provider, walker, Off);
        assert_eq!(
            service.walk_file("src/wide.ts".into(), b"x".as_slice().into()),
            Ok(SyntaxAcceptance::Accepted)
        );
        assert_eq!(trace.borrow().len(), 3_usize);

        let visited = Rc::new(Cell::new(0_usize));
        let mut deep_service = direct_walk::factory::new(
            DeepChainProvider(512_usize),
            file_walker::factory::new(CountOnlyVisitor(Rc::clone(&visited)), Off),
            Off,
        );
        for _ in 0_usize..3_usize {
            assert_eq!(
                deep_service.walk_file("src/deep.ts".into(), b"x".as_slice().into()),
                Ok(SyntaxAcceptance::Accepted)
            );
        }
        assert_eq!(visited.get(), 1_536_usize);
        let retained_live = HeapStats::get().curr_bytes;
        assert!(
            retained_live <= before.curr_bytes + 4_096_usize,
            "worker retained too many live bytes after 512-deep walk (levels retention cap broken): {}",
            retained_live.saturating_sub(before.curr_bytes)
        );
    }
    let after = HeapStats::get();
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        after.total_blocks - before.total_blocks <= 64_u64,
        "direct_walk multi-file deep + wide allocation budget exceeded: {}",
        after.total_blocks - before.total_blocks
    );
}
