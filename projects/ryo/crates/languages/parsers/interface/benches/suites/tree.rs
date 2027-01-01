//! Replay case measuring `TreeService` and exercising every `TreeServicePort` method.

use ryo_parser::tree::interface::TreeServicePort as _;
use ryo_parser::tree::schema::{NodeIndex, SourceOffset};
use ryo_parser::tree::types::{
    BufferCapacity, BuilderCapacity, FlatTreeBuilder, ParserSource, SourceSpan,
};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError, Suite,
};
use std::path::Path;
use std::str;

/// Synthetic AST kind used by the tree replay case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum ReplayKind {
    /// Root production.
    Root,
    /// Branch production.
    Branch,
    /// Leaf production.
    Leaf,
}

/// Synthetic AST field used by the tree replay case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum ReplayField {
    /// No parent field role.
    None,
    /// Child item field role.
    Item,
}

/// Replay case executing `TreeService` build and validation operations.
pub(crate) struct TreeReplay;

/// Prepared state for [`TreeReplay`].
pub(crate) struct PreparedTree {
    /// Measurement kit bound to the service.
    kit: RecordingKit,
    /// Sample source text loaded from capture.
    source: Box<str>,
}

impl ReplayCase<RecordingKit> for TreeReplay {
    const OPERATION: OperationId = OperationId::new("parser.tree");
    type Prepared = PreparedTree;
    type Expected = usize;
    type Output<'a> = usize;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = str::from_utf8(capture.file("input.txt")?)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 input: {err}")))?
            .trim();
        let expected: usize = str::from_utf8(capture.file("answer.txt")?)
            .map_err(|err| ReplayError::new(format!("non-UTF-8 answer: {err}")))?
            .trim()
            .parse()
            .map_err(|err| ReplayError::new(format!("invalid expected count: {err}")))?;
        Ok(Preparation {
            prepared: PreparedTree {
                kit,
                source: Box::from(source),
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let service = ryo_parser::tree::factory::new(state.kit.clone());
        let src = ParserSource::from(state.source.as_ref());
        let Ok(end) = SourceOffset::try_from(state.source.len()) else {
            return 0_usize;
        };
        let _reserved: FlatTreeBuilder<ReplayKind, ReplayField> =
            service.builder_with_capacity(BuilderCapacity {
                nodes: BufferCapacity::from(4_usize),
                frames: BufferCapacity::from(2_usize),
            });
        let mut builder: FlatTreeBuilder<ReplayKind, ReplayField> = service.empty_builder();
        service.reserve_nodes(&mut builder, BufferCapacity::from(4_usize));
        service.reserve_nodes_exact(&mut builder, BufferCapacity::from(8_usize));
        let Ok(root) = service.open_node(
            &mut builder,
            ReplayKind::Branch,
            ReplayField::None,
            SourceOffset::ZERO,
        ) else {
            return 0_usize;
        };
        if service
            .set_open_kind(&mut builder, root, ReplayKind::Root)
            .is_err()
            || service
                .update_open_span(
                    &mut builder,
                    root,
                    SourceSpan::range(SourceOffset::ZERO, end),
                )
                .is_err()
            || service
                .push_leaf(
                    &mut builder,
                    ReplayKind::Leaf,
                    ReplayField::Item,
                    SourceSpan::range(SourceOffset::from(1_u32), SourceOffset::from(2_u32)),
                )
                .is_err()
            || service
                .push_leaf(
                    &mut builder,
                    ReplayKind::Leaf,
                    ReplayField::Item,
                    SourceSpan::range(SourceOffset::from(3_u32), SourceOffset::from(4_u32)),
                )
                .is_err()
            || service
                .close_node_with_span(
                    &mut builder,
                    root,
                    SourceSpan::range(SourceOffset::ZERO, end),
                )
                .is_err()
            || service
                .extend_node_end(&mut builder, NodeIndex::ROOT, end)
                .is_err()
        {
            return 0_usize;
        }
        let Ok(tree) = builder.finish() else {
            return 0_usize;
        };
        if usize::from(builder.retained_capacity()) == 0_usize
            || usize::from(builder.retained_node_capacity()) == 0_usize
            || usize::from(builder.retained_frame_capacity()) > 64_usize
            || usize::from(builder.node_count()) != builder.nodes().len()
            || builder.next_index().is_err()
            || builder.as_tree().node_count() != builder.node_count()
            || builder.get_node(NodeIndex::ROOT).is_err()
            || builder.node_span(NodeIndex::ROOT).is_err()
        {
            return 0_usize;
        }
        if service.validate_flat_tree(tree, src).is_err()
            || service.validate_tree(tree, src).is_err()
            || service
                .validate_monotonic_spans([SourceSpan::range(SourceOffset::ZERO, end)], src)
                .is_err()
        {
            return 0_usize;
        }
        let count = match service.finish_builder(&mut builder, src) {
            Ok(validated) => usize::from(validated.node_count()),
            Err(_) => 0_usize,
        };
        service.reset_builder(
            &mut builder,
            BuilderCapacity {
                nodes: BufferCapacity::from(8_usize),
                frames: BufferCapacity::from(4_usize),
            },
        );
        if let Ok(handle) = service.open_node(
            &mut builder,
            ReplayKind::Root,
            ReplayField::None,
            SourceOffset::ZERO,
        ) {
            let _closed = service.close_node(&mut builder, handle, end);
        }
        count
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "validated-nodes",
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

/// Run the tree replay suite against `manifest`.
///
/// # Errors
/// Returns [`ReplayError`] when fixture loading or replay verification fails.
pub(crate) fn run(suite: &mut Suite, manifest: &Path) -> Result<(), ReplayError> {
    suite.run::<TreeReplay>(manifest)
}
