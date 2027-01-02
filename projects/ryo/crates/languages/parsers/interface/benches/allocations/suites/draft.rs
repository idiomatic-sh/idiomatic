//! Allocation benchmark proving `DraftService::flatten_arena` reuses pre-warmed buffers with zero allocations.

use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_parser::draft::interface::DraftServicePort as _;
use ryo_parser::draft::types::{FlattenTarget, TreeArena};
use ryo_parser::tree::interface::TreeServicePort as _;
use ryo_parser::tree::schema::SourceOffset;
use ryo_parser::tree::types::{BufferCapacity, BuilderCapacity, SourceSpan};
use std::error::Error;
use std::hint;

/// Synthetic AST kind used in draft allocation checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Kind {
    /// Root production.
    Root,
    /// Leaf production.
    Leaf,
}

/// Synthetic AST field used in draft allocation checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Field {
    /// No parent field role.
    None,
}

/// Verify flattening a pre-warmed draft arena into a pre-reserved builder allocates zero heap blocks.
fn measure_warm_draft_flatten() -> Result<(), Box<dyn Error>> {
    let tree_svc = ryo_parser::tree::factory::new(Off);
    let service = ryo_parser::draft::factory::new(Off, tree_svc.clone());
    let mut arena: TreeArena<Kind, Field> = service.empty_arena();
    let root = service.alloc(
        &mut arena,
        Kind::Root,
        Field::None,
        SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(2_u32)),
        (),
    )?;
    let leaf = service.alloc(
        &mut arena,
        Kind::Leaf,
        Field::None,
        SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(2_u32)),
        (),
    )?;
    service.append_child(&mut arena, root, leaf)?;
    let cap = BuilderCapacity {
        nodes: BufferCapacity::from(16_usize),
        frames: BufferCapacity::from(8_usize),
    };
    let mut builder = tree_svc.builder_with_capacity(cap);
    {
        let mut target = FlattenTarget {
            arena: &mut arena,
            builder: &mut builder,
        };
        service.flatten_arena(root, &mut target)?;
    }
    tree_svc.reset_builder(&mut builder, cap);

    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let outcome = {
        let mut target = FlattenTarget {
            arena: &mut arena,
            builder: &mut builder,
        };
        hint::black_box(service.flatten_arena(root, &mut target))
    };
    let live = HeapStats::get();
    assert_eq!(outcome, Ok(()), "warm flatten must succeed");
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(
        live.total_blocks.saturating_sub(before.total_blocks),
        0_u64,
        "warm draft arena flatten must allocate zero heap blocks"
    );
    assert_eq!(
        after.curr_bytes, before.curr_bytes,
        "warm draft arena flatten must retain zero live heap bytes"
    );
    ryo_replay::emit_allocation_sample(
        "draft/warm_flatten",
        after.max_bytes.saturating_sub(before.curr_bytes),
        live.total_blocks.saturating_sub(before.total_blocks),
        live.total_bytes.saturating_sub(before.total_bytes),
    );
    Ok(())
}

ryo_replay::allocation_cases! {
    fn warm_draft_flatten_allocates_zero_blocks() {
        measure_warm_draft_flatten();
    }
}
