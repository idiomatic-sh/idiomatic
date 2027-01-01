//! Replay case measuring `WalkService::walk` and `WalkService::walk_validated`.

use instrumentation::Off;
use ryo_parser::tree::interface::TreeServicePort as _;
use ryo_parser::tree::schema::{NodeIndex, SourceOffset};
use ryo_parser::tree::types::{FlatNode, ParserSource, SourceSpan};
use ryo_parser::walk::concepts::visitor::interface::VisitorServicePort;
use ryo_parser::walk::interface::WalkServicePort as _;
use ryo_parser::walk::types::{Control, Interest};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError, Suite,
};
use std::path::Path;
use std::str;

/// Synthetic AST kind used by the walk replay case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum ReplayKind {
    /// Root production.
    Root,
    /// Leaf production.
    Leaf,
}

/// Synthetic AST field used by the walk replay case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum ReplayField {
    /// No parent field role.
    None,
}

/// Event-counting visitor used by [`WalkReplay`].
struct ReplayVisitor {
    /// Number of visitor callbacks observed.
    events: usize,
}

impl VisitorServicePort<ReplayKind, ReplayField> for ReplayVisitor {
    type Error = ();

    fn interest(&self, _kind: ReplayKind) -> Interest {
        Interest::Visit
    }

    fn enter(
        &mut self,
        _index: NodeIndex,
        _node: FlatNode<ReplayKind, ReplayField>,
    ) -> Result<Control, ()> {
        self.events += 1_usize;
        Ok(Control::Descend)
    }

    fn enter_ancestor(&mut self, _index: NodeIndex, _kind: ReplayKind) -> Result<Control, ()> {
        self.events += 1_usize;
        Ok(Control::Descend)
    }

    fn visit_leaf(
        &mut self,
        _index: NodeIndex,
        _node: FlatNode<ReplayKind, ReplayField>,
    ) -> Result<(), ()> {
        self.events += 1_usize;
        Ok(())
    }

    fn leave(&mut self, _index: NodeIndex) {
        self.events += 1_usize;
    }
}

/// Replay case executing `WalkService::walk` and `WalkService::walk_validated`.
pub(crate) struct WalkReplay;

/// Prepared state for [`WalkReplay`].
pub(crate) struct PreparedWalk {
    /// Measurement kit bound to the service.
    kit: RecordingKit,
    /// Sample source text loaded from capture.
    source: Box<str>,
}

impl ReplayCase<RecordingKit> for WalkReplay {
    const OPERATION: OperationId = OperationId::new("parser.walk");
    type Prepared = PreparedWalk;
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
            prepared: PreparedWalk {
                kit,
                source: Box::from(source),
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let tree_svc = ryo_parser::tree::factory::new(Off);
        let src = ParserSource::from(state.source.as_ref());
        let Ok(end) = SourceOffset::try_from(state.source.len()) else {
            return 0_usize;
        };
        let mut builder = tree_svc.empty_builder();
        let Ok(root) = tree_svc.open_node(
            &mut builder,
            ReplayKind::Root,
            ReplayField::None,
            SourceOffset::ZERO,
        ) else {
            return 0_usize;
        };
        if tree_svc
            .push_leaf(
                &mut builder,
                ReplayKind::Leaf,
                ReplayField::None,
                SourceSpan::range(SourceOffset::from(1_u32), SourceOffset::from(2_u32)),
            )
            .is_err()
            || tree_svc
                .push_leaf(
                    &mut builder,
                    ReplayKind::Leaf,
                    ReplayField::None,
                    SourceSpan::range(SourceOffset::from(3_u32), SourceOffset::from(4_u32)),
                )
                .is_err()
            || tree_svc.close_node(&mut builder, root, end).is_err()
        {
            return 0_usize;
        }
        let Ok(validated) = tree_svc.finish_builder(&mut builder, src) else {
            return 0_usize;
        };
        let mut raw_visitor = ReplayVisitor { events: 0_usize };
        if ryo_parser::walk::factory::new(state.kit.clone(), &mut raw_visitor)
            .walk(validated.as_flat_tree())
            .is_err()
        {
            return 0_usize;
        }
        let mut val_visitor = ReplayVisitor { events: 0_usize };
        let val_outcome = ryo_parser::walk::factory::new(state.kit.clone(), &mut val_visitor)
            .walk_validated(validated);
        match val_outcome {
            Ok(()) if val_visitor.events == raw_visitor.events => val_visitor.events,
            Ok(()) | Err(_) => 0_usize,
        }
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "visited-events",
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

/// Run the walk replay suite against `manifest`.
///
/// # Errors
/// Returns [`ReplayError`] when fixture loading or replay verification fails.
pub(crate) fn run(suite: &mut Suite, manifest: &Path) -> Result<(), ReplayError> {
    suite.run::<WalkReplay>(manifest)
}
