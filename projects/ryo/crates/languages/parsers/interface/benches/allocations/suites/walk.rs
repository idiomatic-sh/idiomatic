//! Heap allocation benchmark for `WalkService::walk_validated`.

use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_parser::tree::interface::TreeServicePort as _;
use ryo_parser::tree::schema::{NodeIndex, SourceOffset};
use ryo_parser::tree::types::{FlatNode, ParserSource, SourceSpan};
use ryo_parser::walk::concepts::visitor::interface::VisitorServicePort;
use ryo_parser::walk::interface::WalkServicePort as _;
use ryo_parser::walk::types::{Control, Interest};
use std::error::Error;
use std::hint;

/// Synthetic AST kind used in walk allocation checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Kind {
    /// Root production.
    Root,
    /// Leaf production.
    Leaf,
}

/// Synthetic AST field used in walk allocation checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Field {
    /// No parent field role.
    None,
}

/// Event-counting visitor for walk allocation checks.
struct Counter(usize);

impl VisitorServicePort<Kind, Field> for Counter {
    type Error = ();

    fn interest(&self, _kind: Kind) -> Interest {
        Interest::Visit
    }

    fn enter(&mut self, _index: NodeIndex, _node: FlatNode<Kind, Field>) -> Result<Control, ()> {
        self.0 += 1_usize;
        Ok(Control::Descend)
    }

    fn enter_ancestor(&mut self, _index: NodeIndex, _kind: Kind) -> Result<Control, ()> {
        self.0 += 1_usize;
        Ok(Control::Descend)
    }

    fn visit_leaf(&mut self, _index: NodeIndex, _node: FlatNode<Kind, Field>) -> Result<(), ()> {
        self.0 += 1_usize;
        Ok(())
    }

    fn leave(&mut self, _index: NodeIndex) {
        self.0 += 1_usize;
    }
}

/// Measure validated walk allocations and verify zero retained live bytes.
fn measure_validated_walk_allocations() -> Result<(), Box<dyn Error>> {
    let tree_svc = ryo_parser::tree::factory::new(Off);
    let source = ParserSource::from("ab");
    let mut builder = tree_svc.empty_builder();
    let root = tree_svc.open_node(&mut builder, Kind::Root, Field::None, SourceOffset::ZERO)?;
    let _leaf = tree_svc.push_leaf(
        &mut builder,
        Kind::Leaf,
        Field::None,
        SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(2_u32)),
    )?;
    let _closed = tree_svc.close_node(&mut builder, root, SourceOffset::from(2_u32))?;
    let validated = tree_svc.finish_builder(&mut builder, source)?;
    let mut visitor = Counter(0_usize);
    let mut service = ryo_parser::walk::factory::new(Off, &mut visitor);

    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let outcome = hint::black_box(service.walk_validated(validated));
    let live = HeapStats::get();
    assert_eq!(outcome, Ok(()), "validated walk must succeed");
    drop(service);
    assert_eq!(visitor.0, 3_usize, "expected 3 visitor events");
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(
        after.curr_bytes, before.curr_bytes,
        "iterative walk must retain zero live heap bytes"
    );
    ryo_replay::emit_allocation_sample(
        "walk/validated",
        after.max_bytes.saturating_sub(before.curr_bytes),
        live.total_blocks.saturating_sub(before.total_blocks),
        live.total_bytes.saturating_sub(before.total_bytes),
    );
    Ok(())
}

ryo_replay::allocation_cases! {
    fn validated_walk_retains_zero_bytes() {
        measure_validated_walk_allocations();
    }
}
