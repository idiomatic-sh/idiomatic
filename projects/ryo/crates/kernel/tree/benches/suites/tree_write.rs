//! Restore the actual Django parser inputs and time their production writer.
use crate::builder::{Event, Trace, check, parse_acceptance, walk};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

use ryo_tree::{
    FileTree, FileTreeFactory, FileTrees as _, SyntaxAcceptance, TreeRead as _, TreeText as _,
};

/// Replay original parser calls against a fresh writer.
pub(crate) struct WalkReplay;
impl<I: Instruments> ReplayCase<I> for WalkReplay {
    const OPERATION: OperationId = OperationId::new("tree.tree_write.walk");
    type Prepared = (FileTree<I>, usize, Vec<Event>);
    type Expected = (usize, usize, usize, SyntaxAcceptance);
    type Output<'a> = &'a FileTree<I>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let trace = Trace::load(capture)?;
        if capture.operation_count(<Self as ReplayCase<I>>::OPERATION)?
            != u64::try_from(trace.events.len())
                .map_err(|error| ReplayError::new(error.to_string()))?
        {
            return Err(ReplayError::new("wrong writer event count"));
        }
        let acceptance = parse_acceptance(&trace.acceptance)?;
        Ok(Preparation {
            prepared: (
                FileTreeFactory::new(kit).empty(),
                trace.vocabulary,
                trace.events,
            ),
            expected: (trace.elements.len(), trace.nodes, trace.errors, acceptance),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        walk(&mut state.0, state.1, &state.2);
        &state.0
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        check(
            checks,
            "element-count",
            usize::from(actual.element_count()) == expected.0,
        );
        check(
            checks,
            "node-count",
            usize::from(actual.node_count()) == expected.1,
        );
        check(
            checks,
            "syntax-errors",
            usize::from(actual.syntax_error_count()) == expected.2,
        );
        check(checks, "acceptance", actual.acceptance_of() == expected.3);
    }
}

/// Initial worker storage for a root with one token per successive byte.
pub(crate) fn token_tree(size: u32) -> FileTree<instrumentation::Off> {
    let mut tree = FileTreeFactory::new(instrumentation::Off).empty();
    write_tokens(&mut tree, size);
    tree
}
/// Build a single-root file with one token per successive byte.
pub(crate) fn write_tokens(tree: &mut FileTree<instrumentation::Off>, size: u32) {
    use ryo_tree::{
        TreeWrite as _,
        tree_write::service::{finished, writer},
    };
    let mut sink = writer(tree, 2.into());
    sink.enter_node(0.into(), 0.into(), 0.into());
    for ordinal in 1..size {
        sink.token(1.into(), 0.into(), (ordinal - 1).into(), ordinal.into());
    }
    sink.leave_node((size - 1).into());
    let _tree = finished(&mut sink);
}

/// Price enter node on a real file writer over the indicated number of calls.
pub(crate) fn enter_node(bench: divan::Bencher<'_, '_>, size: u32) {
    use ryo_tree::{TreeWrite as _, tree_write::service::writer};
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let mut sink = writer(&mut tree, 2.into());
        for ordinal in 0..size {
            let offset = ordinal.into();
            sink.enter_node(1.into(), 0.into(), offset);
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price enter implied node on a real file writer over the indicated number of calls.
pub(crate) fn enter_implied_node(bench: divan::Bencher<'_, '_>, size: u32) {
    use ryo_tree::{TreeWrite as _, tree_write::service::writer};
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let mut sink = writer(&mut tree, 2.into());
        for _ in 0..size {
            sink.enter_implied_node(1.into(), 0.into());
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price enter unlocated node on a real file writer over the indicated number of calls.
pub(crate) fn enter_unlocated_node(bench: divan::Bencher<'_, '_>, size: u32) {
    use ryo_tree::{TreeWrite as _, tree_write::service::writer};
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let mut sink = writer(&mut tree, 2.into());
        for _ in 0..size {
            sink.enter_unlocated_node(1.into(), 0.into());
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price leave node on a real file writer over the indicated number of calls.
pub(crate) fn leave_node(bench: divan::Bencher<'_, '_>, size: u32) {
    use ryo_tree::{TreeWrite as _, tree_write::service::writer};
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let mut sink = writer(&mut tree, 2.into());
        for ordinal in 0..size {
            sink.enter_node(1.into(), 0.into(), ordinal.into());
        }
        for ordinal in 0..size {
            let offset = ordinal.into();
            sink.leave_node(offset);
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price token on a real file writer over the indicated number of calls.
pub(crate) fn token(bench: divan::Bencher<'_, '_>, size: u32) {
    use ryo_tree::{TreeWrite as _, tree_write::service::writer};
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let mut sink = writer(&mut tree, 2.into());
        sink.enter_node(0.into(), 0.into(), 0.into());
        for ordinal in 0..size {
            let offset = ordinal.into();
            sink.token(1.into(), 0.into(), offset, offset);
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price decoded token on a real file writer over the indicated number of calls.
pub(crate) fn decoded_token(bench: divan::Bencher<'_, '_>, size: u32) {
    use ryo_tree::{TreeWrite as _, tree_write::service::writer};
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let mut sink = writer(&mut tree, 2.into());
        sink.enter_node(0.into(), 0.into(), 0.into());
        for ordinal in 0..size {
            let offset = ordinal.into();
            sink.decoded_token(1.into(), 0.into(), offset, offset, "token".into());
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price node property on a real file writer over the indicated number of calls.
pub(crate) fn node_property(bench: divan::Bencher<'_, '_>, size: u32) {
    use ryo_tree::{TreeWrite as _, tree_write::service::writer};
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let mut sink = writer(&mut tree, 2.into());
        sink.enter_node(0.into(), 0.into(), 0.into());
        for _ in 0..size {
            sink.node_property(8.into(), "disabled".into());
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price node property fmt on a real file writer over the indicated number of calls.
pub(crate) fn node_property_fmt(bench: divan::Bencher<'_, '_>, size: u32) {
    use ryo_tree::{TreeWrite as _, tree_write::service::writer};
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let mut sink = writer(&mut tree, 2.into());
        sink.enter_node(0.into(), 0.into(), 0.into());
        for ordinal in 0..size {
            let result = sink.node_property_fmt(8.into(), format_args!("field {ordinal}"));
            assert_eq!(result, Ok(()), "writing to the tree text arena");
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price diagnose on a real file writer over the indicated number of calls.
pub(crate) fn diagnose(bench: divan::Bencher<'_, '_>, size: u32) {
    use ryo_tree::{TreeWrite as _, tree_write::service::writer};
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let mut sink = writer(&mut tree, 2.into());
        sink.enter_node(0.into(), 0.into(), 0.into());
        for ordinal in 0..size {
            let offset = ordinal.into();
            sink.diagnose(offset, offset, "expected expression".into());
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price diagnose with metadata on a real file writer over the indicated number of calls.
pub(crate) fn diagnose_with_metadata(bench: divan::Bencher<'_, '_>, size: u32) {
    use ryo_tree::{TreeWrite as _, tree_write::service::writer};
    let mut tree = token_tree(size);
    let metadata = ryo_tree::DiagnosticMetadata {
        phase: ryo_tree::DiagnosticPhase::Parse,
        impact: ryo_tree::TreeImpact::Incomplete,
        code: "syntax".into(),
    };
    bench.bench_local(|| {
        let mut sink = writer(&mut tree, 2.into());
        sink.enter_node(0.into(), 0.into(), 0.into());
        for ordinal in 0..size {
            let offset = ordinal.into();
            sink.diagnose_with_metadata(offset, offset, "expected expression".into(), metadata);
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price set syntax acceptance on a real file writer over the indicated number of calls.
pub(crate) fn set_syntax_acceptance(bench: divan::Bencher<'_, '_>, size: u32) {
    use ryo_tree::{TreeWrite as _, tree_write::service::writer};
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let mut sink = writer(&mut tree, 2.into());
        sink.enter_node(0.into(), 0.into(), 0.into());
        for _ in 0..size {
            sink.set_syntax_acceptance(std::hint::black_box(SyntaxAcceptance::Accepted));
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price embed on a real file writer over the indicated number of calls.
pub(crate) fn embed(bench: divan::Bencher<'_, '_>, size: u32) {
    use ryo_tree::{TreeWrite as _, tree_write::service::writer};
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let mut sink = writer(&mut tree, 2.into());
        sink.enter_node(0.into(), 0.into(), 0.into());
        sink.leave_node(1.into());
        for _ in 0..size {
            let _root = sink.embed(
                0.into(),
                ryo_tree::EmbeddedText {
                    text: "x".into(),
                    mapping: ryo_tree::EmbeddedMapping::WholeHost,
                },
            );
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Check the completed index against independently captured element kinds.
pub(crate) struct PresentReplay;
impl ReplayCase<ryo_replay::RecordingKit> for PresentReplay {
    const OPERATION: OperationId = OperationId::new("tree.write.present");
    type Prepared = (FileTree<ryo_replay::ComponentKit>, usize, Vec<Event>);
    type Expected = std::collections::BTreeMap<u16, Vec<u32>>;
    type Output<'a> = &'a FileTree<ryo_replay::ComponentKit>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.operation_count(Self::OPERATION)? != 1 {
            return Err(ReplayError::new("expected one publication"));
        }
        let trace = Trace::load(capture)?;
        let expected = super::numbering::kind_positions(&trace)?;
        Ok(Preparation {
            prepared: (
                FileTreeFactory::new(kit.at_point("tree.write.present")).empty(),
                trace.vocabulary,
                trace.events,
            ),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        walk(&mut state.0, state.1, &state.2);
        &state.0
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        super::numbering::verify_kind_index(expected, actual, checks);
    }
}
