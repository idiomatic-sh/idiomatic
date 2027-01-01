//! Replay case measuring `DraftService` and exercising every `DraftServicePort` method.

use instrumentation::Off;
use ryo_parser::draft::interface::DraftServicePort as _;
use ryo_parser::draft::types::{FlattenStep, FlattenTarget, TreeArena};
use ryo_parser::tree::interface::TreeServicePort as _;
use ryo_parser::tree::schema::SourceOffset;
use ryo_parser::tree::types::{BufferCapacity, SourceSpan};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError, Suite,
};
use std::path::Path;
use std::str;

/// Synthetic AST kind used by the draft replay case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum ReplayKind {
    /// Root production.
    Root,
    /// Interior branch production.
    Branch,
    /// Leaf production.
    Leaf,
}

/// Synthetic AST field used by the draft replay case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum ReplayField {
    /// No parent field role.
    None,
    /// Child item field role.
    Item,
}

/// Replay case executing `DraftService` span propagation and preorder flattening.
pub(crate) struct DraftReplay;

/// Prepared state for [`DraftReplay`].
pub(crate) struct PreparedDraft {
    /// Measurement kit bound to the service.
    kit: RecordingKit,
    /// Byte length of input sample.
    byte_len: u32,
}

impl ReplayCase<RecordingKit> for DraftReplay {
    const OPERATION: OperationId = OperationId::new("parser.draft");
    type Prepared = PreparedDraft;
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let input = str::from_utf8(capture.file("input.txt")?)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 input: {err}")))?
            .trim();
        let expected: usize = str::from_utf8(capture.file("answer.txt")?)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 answer: {err}")))?
            .trim()
            .parse()
            .map_err(|err| ReplayError::new(format!("invalid expected count: {err}")))?;
        let byte_len = u32::try_from(input.len())
            .map_err(|err| ReplayError::new(format!("input len overflow: {err}")))?;
        Ok(Preparation {
            prepared: PreparedDraft { kit, byte_len },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let tree_svc = ryo_parser::tree::factory::new(Off);
        let service = ryo_parser::draft::factory::new(state.kit.clone(), tree_svc.clone());
        let mut arena: TreeArena<ReplayKind, ReplayField, u8> = service.empty_arena();
        service.reserve(&mut arena, BufferCapacity::from(8_usize));
        let Ok(root) = service.alloc(
            &mut arena,
            ReplayKind::Root,
            ReplayField::None,
            SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(state.byte_len)),
            0_u8,
        ) else {
            return 0_usize;
        };
        let Ok(branch) = service.alloc(
            &mut arena,
            ReplayKind::Leaf,
            ReplayField::None,
            SourceSpan::empty_at(SourceOffset::ZERO),
            0_u8,
        ) else {
            return 0_usize;
        };
        let Ok(leaf) = service.alloc(
            &mut arena,
            ReplayKind::Leaf,
            ReplayField::Item,
            SourceSpan::range(SourceOffset::ZERO, SourceOffset::from(state.byte_len)),
            1_u8,
        ) else {
            return 0_usize;
        };
        let Ok(branch_mut) = service.get_mut(&mut arena, branch) else {
            return 0_usize;
        };
        service.set_node_kind(branch_mut, ReplayKind::Branch);
        service.set_node_field(branch_mut, ReplayField::Item);
        service.set_node_meta(branch_mut, 2_u8);
        *service.meta_mut(branch_mut) = 3_u8;
        service.set_node_start(branch_mut, SourceOffset::ZERO);
        service.set_node_end(branch_mut, SourceOffset::from(state.byte_len));
        service.set_node_span(branch_mut, SourceSpan::empty_at(SourceOffset::ZERO));
        service.update_draft_node(
            branch_mut,
            ReplayKind::Branch,
            ReplayField::Item,
            SourceSpan::empty_at(SourceOffset::ZERO),
        );
        if service
            .expand_span(&mut arena, branch, SourceSpan::empty_at(SourceOffset::ZERO))
            .is_err()
            || service
                .expand_end(&mut arena, branch, SourceOffset::ZERO)
                .is_err()
            || service.append_child(&mut arena, root, branch).is_err()
            || service
                .append_child_with_field(&mut arena, branch, leaf, ReplayField::Item)
                .is_err()
            || service.detach_last_child(&mut arena, branch).is_err()
            || service.append_child(&mut arena, branch, leaf).is_err()
            || service.detach_first_child(&mut arena, branch).is_err()
            || service.append_child(&mut arena, branch, leaf).is_err()
            || service.propagate_arena_spans(&mut arena, root).is_err()
        {
            return 0_usize;
        }
        let mut step_builder = tree_svc.empty_builder();
        if service.begin_flatten(&mut arena, root).is_ok() {
            let mut step_target = FlattenTarget {
                arena: &mut arena,
                builder: &mut step_builder,
            };
            while let Ok(FlattenStep::Emitted(_)) = service.step_flatten(&mut step_target) {}
        }
        let mut builder = tree_svc.empty_builder();
        let count = {
            let mut target = FlattenTarget {
                arena: &mut arena,
                builder: &mut builder,
            };
            match service.flatten_arena(root, &mut target) {
                Ok(()) => usize::from(target.builder.node_count()),
                Err(_) => 0_usize,
            }
        };
        if usize::from(arena.node_count()) == 0_usize
            || usize::from(arena.retained_capacity()) == 0_usize
            || usize::from(arena.retained_node_capacity()) == 0_usize
            || usize::from(arena.retained_flatten_stack_capacity()) == 0_usize
            || usize::from(arena.retained_span_stack_capacity()) == 0_usize
            || arena.get(root).is_err()
            || arena.span(root).is_err()
        {
            return 0_usize;
        }
        service.release_scratch(
            &mut arena,
            BufferCapacity::from(8_usize),
            BufferCapacity::from(8_usize),
        );
        count
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "flattened-nodes",
            if actual == *expected {
                Ok(())
            } else {
                Err(ReplayError::new(format!(
                    "expected {expected}, got {actual}"
                )))
            },
        );
    }
}

/// Run the draft replay suite against `manifest`.
///
/// # Errors
/// Returns [`ReplayError`] when fixture loading or replay verification fails.
pub(crate) fn run(suite: &mut Suite, manifest: &Path) -> Result<(), ReplayError> {
    suite.run::<DraftReplay>(manifest)
}
