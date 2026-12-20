//! Restore the actual Django parser inputs and time their production writer.
use crate::factory;
use crate::factory::{Event, Trace};
use divan::Bencher;
use instrumentation::Off;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_table::table::types::ByteSpan;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::{
    DiagnosticMetadata, DiagnosticPhase, EmbeddedMapping, EmbeddedText, Presence, SpanValidity,
    SyntaxAcceptance, TokenDemand, TokenProjection, TokenState, TokenText, TreeImpact,
};
use ryo_tree::tree_reports::interface::TreeReportsServicePort as _;
use ryo_tree::trees::interface::TreesServicePort;
use std::collections::BTreeMap;

/// Replay original parser calls against a fresh writer.
pub(crate) struct WalkReplay;
impl<F: TreesServicePort> ReplayCase<RecordingKit, F> for WalkReplay {
    const OPERATION: OperationId = OperationId::new("tree.tree_write.walk");
    type Prepared = (F::File, usize, Vec<Event>);
    type Expected = (usize, usize, usize, SyntaxAcceptance);
    type Output<'a> = &'a F::File;
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let trace = Trace::load(capture)?;
        if capture.operation_count(<Self as ReplayCase<RecordingKit, F>>::OPERATION)?
            != u64::try_from(trace.events.len())
                .map_err(|error| ReplayError::new(error.to_string()))?
        {
            return Err(ReplayError::new("wrong writer event count"));
        }
        let acceptance = factory::parse_acceptance(&trace.acceptance)?;
        Ok(Preparation {
            prepared: (kit.empty(), trace.vocabulary, trace.events),
            expected: (trace.elements.len(), trace.nodes, trace.errors, acceptance),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        factory::walk(&mut state.0, state.1, &state.2);
        &state.0
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        factory::check(
            checks,
            "element-count",
            usize::from(actual.element_count()) == expected.0,
        );
        factory::check(
            checks,
            "node-count",
            usize::from(actual.node_count()) == expected.1,
        );
        factory::check(
            checks,
            "syntax-errors",
            usize::from(actual.syntax_error_count()) == expected.2,
        );
        factory::check(checks, "acceptance", actual.acceptance_of() == expected.3);
    }
}

/// Initial worker storage for a root with one token per successive byte.
pub(crate) fn token_tree(size: u32) -> impl TreeReadServicePort {
    let mut tree = factory::trees(Off).empty();
    write_tokens(&mut tree, size);
    tree
}
/// Build a single-root file with one token per successive byte.
pub(crate) fn write_tokens(tree: &mut impl TreeReadServicePort, size: u32) {
    let tokens = 1..size;
    let length = tokens.len().into();
    let sink = tree.projected_writer(2.into(), TokenDemand::WithTokens, length);
    sink.defer_tokens();
    sink.enter_node(0.into(), 0.into(), 0.into());
    sink.leave_node((size - 1).into());
    let demand = sink.token_demand();
    let initial = sink.token_state();
    assert_eq!(
        demand,
        TokenDemand::WithTokens,
        "the benchmark requests tokens"
    );
    assert_eq!(initial, TokenState::Deferred, "tokens start deferred");
    let _mixed = sink.materialize_tokens(tokens.map(|ordinal| TokenProjection {
        parent: 0.into(),
        ordinal: (ordinal - 1).into(),
        kind: 1.into(),
        field: 0.into(),
        span: ByteSpan {
            start: (ordinal - 1).into(),
            end: ordinal.into(),
        },
        text: TokenText::AsWritten,
    }));
    let read = sink.finished();
    let state = read.token_state();
    assert_eq!(
        state,
        TokenState::Materialized,
        "the writer must materialize the requested tokens"
    );
    let text =
        SpanValidity::from((read.as_ref(), 1.into(), length, Presence::Present)).invalid_text;
    let places =
        SpanValidity::from((read.as_ref(), 1.into(), length, Presence::Absent)).invalid_places;
    assert_eq!(
        (text, places),
        (Presence::Absent, Presence::Absent),
        "token spans must be valid for both projections"
    );
}

/// Price enter node on a real file writer over the indicated number of calls.
pub(crate) fn enter_node(bench: Bencher<'_, '_>, size: u32) {
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let sink = tree.writer(2.into());
        for ordinal in 0..size {
            let offset = ordinal.into();
            sink.enter_node(1.into(), 0.into(), offset);
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price enter implied node on a real file writer over the indicated number of calls.
pub(crate) fn enter_implied_node(bench: Bencher<'_, '_>, size: u32) {
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let sink = tree.writer(2.into());
        for _ in 0..size {
            sink.enter_implied_node(1.into(), 0.into());
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price enter unlocated node on a real file writer over the indicated number of calls.
pub(crate) fn enter_unlocated_node(bench: Bencher<'_, '_>, size: u32) {
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let sink = tree.writer(2.into());
        for _ in 0..size {
            sink.enter_unlocated_node(1.into(), 0.into());
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price leave node on a real file writer over the indicated number of calls.
pub(crate) fn leave_node(bench: Bencher<'_, '_>, size: u32) {
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let sink = tree.writer(2.into());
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
pub(crate) fn token(bench: Bencher<'_, '_>, size: u32) {
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let sink = tree.writer(2.into());
        sink.enter_node(0.into(), 0.into(), 0.into());
        for ordinal in 0..size {
            let offset = ordinal.into();
            sink.token(1.into(), 0.into(), offset, offset);
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price decoded token on a real file writer over the indicated number of calls.
pub(crate) fn decoded_token(bench: Bencher<'_, '_>, size: u32) {
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let sink = tree.writer(2.into());
        sink.enter_node(0.into(), 0.into(), 0.into());
        for ordinal in 0..size {
            let offset = ordinal.into();
            sink.decoded_token(1.into(), 0.into(), offset, offset, "token".into());
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price node property on a real file writer over the indicated number of calls.
pub(crate) fn node_property(bench: Bencher<'_, '_>, size: u32) {
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let sink = tree.writer(2.into());
        sink.enter_node(0.into(), 0.into(), 0.into());
        for _ in 0..size {
            sink.node_property(8.into(), "disabled".into());
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price node property fmt on a real file writer over the indicated number of calls.
pub(crate) fn node_property_fmt(bench: Bencher<'_, '_>, size: u32) {
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let sink = tree.writer(2.into());
        sink.enter_node(0.into(), 0.into(), 0.into());
        for ordinal in 0..size {
            let result = sink.node_property_fmt(8.into(), format_args!("field {ordinal}"));
            assert_eq!(result, Ok(()), "writing to the tree text arena");
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price diagnose on a real file writer over the indicated number of calls.
pub(crate) fn diagnose(bench: Bencher<'_, '_>, size: u32) {
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let sink = tree.writer(2.into());
        sink.enter_node(0.into(), 0.into(), 0.into());
        for ordinal in 0..size {
            let offset = ordinal.into();
            sink.diagnose(offset, offset, "expected expression".into());
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price diagnose with metadata on a real file writer over the indicated number of calls.
pub(crate) fn diagnose_with_metadata(bench: Bencher<'_, '_>, size: u32) {
    let mut tree = token_tree(size);
    let metadata = DiagnosticMetadata {
        phase: DiagnosticPhase::Parse,
        impact: TreeImpact::Incomplete,
        code: "syntax".into(),
    };
    bench.bench_local(|| {
        let sink = tree.writer(2.into());
        sink.enter_node(0.into(), 0.into(), 0.into());
        for ordinal in 0..size {
            let offset = ordinal.into();
            sink.diagnose_with_metadata(offset, offset, "expected expression".into(), metadata);
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price set syntax acceptance on a real file writer over the indicated number of calls.
pub(crate) fn set_syntax_acceptance(bench: Bencher<'_, '_>, size: u32) {
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let sink = tree.writer(2.into());
        sink.enter_node(0.into(), 0.into(), 0.into());
        for _ in 0..size {
            sink.set_syntax_acceptance(std::hint::black_box(SyntaxAcceptance::Accepted));
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Price embed on a real file writer over the indicated number of calls.
pub(crate) fn embed(bench: Bencher<'_, '_>, size: u32) {
    let mut tree = token_tree(size);
    bench.bench_local(|| {
        let sink = tree.writer(2.into());
        sink.enter_node(0.into(), 0.into(), 0.into());
        sink.leave_node(1.into());
        for _ in 0..size {
            let _root = sink.embed(
                0.into(),
                EmbeddedText {
                    text: "x".into(),
                    mapping: EmbeddedMapping::WholeHost,
                },
            );
        }
        let _written = std::hint::black_box(&sink);
    });
}

/// Check the completed index against independently captured element kinds.
pub(crate) struct PresentReplay;
impl<F: TreesServicePort> ReplayCase<RecordingKit, F> for PresentReplay {
    const OPERATION: OperationId = OperationId::new("tree.write.present");
    type Prepared = (F::File, usize, Vec<Event>);
    type Expected = BTreeMap<u16, Vec<u32>>;
    type Output<'a> = &'a F::File;
    fn prepare(
        capture: &Capture,
        kit: F,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.operation_count(<Self as ReplayCase<RecordingKit, F>>::OPERATION)? != 1 {
            return Err(ReplayError::new("expected one publication"));
        }
        let trace = Trace::load(capture)?;
        let expected = super::numbering::kind_positions(&trace)?;
        Ok(Preparation {
            prepared: (kit.empty(), trace.vocabulary, trace.events),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        factory::walk(&mut state.0, state.1, &state.2);
        &state.0
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        super::numbering::verify_kind_index(expected, actual, checks);
    }
}
