//! Unit tests for diagnostic recording, tree-text completeness, and vocabulary names.
use super::constants::UNSPECIFIED_CODE;
use super::interface::DiagnosticsServicePort;
use super::service;
use super::types::Diagnostics;
use crate::author::concepts::builders::service_test as builders;
use crate::author::concepts::element_reads::service_test as reads;
use crate::author::types::SyntaxCompleteness;
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_relations::catalog::schema::SyntaxErrorRow;
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::types::{Count, Offset};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::DiagnosticRows as FileDiagnostics;
use ryo_tree::tree_read::types::{
    Diagnostic, DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, TreeImpact,
};
use ryo_tree::tree_reports::interface::TreeReportsServicePort as TreeText;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Whether any diagnostic on a finished `TreeText` compromises syntax completeness.
fn incomplete_syntax_of_tree(tree: &impl TreeText) -> SyntaxCompleteness {
    if tree
        .diagnostics()
        .any(|diagnostic| diagnostic.metadata.impact != TreeImpact::Preserved)
    {
        SyntaxCompleteness::Incomplete
    } else {
        SyntaxCompleteness::Complete
    }
}

/// Whether any diagnostic on a finished `TreeText` compromises lexical completeness.
fn incomplete_lexical_stream_of_tree(tree: &impl TreeText) -> SyntaxCompleteness {
    if tree
        .diagnostics()
        .any(|diagnostic| diagnostic.metadata.impact == TreeImpact::Incomplete)
    {
        SyntaxCompleteness::Incomplete
    } else {
        SyntaxCompleteness::Complete
    }
}

/// Records one validation diagnostic with a fixture code and the chosen impact.
fn record_fixture(found: &mut Diagnostics, impact: TreeImpact, message: &str) {
    builders::record_report(
        found,
        DiagnosticMetadata {
            phase: DiagnosticPhase::Validation,
            impact,
            code: DiagnosticCode::from("fixture.code"),
        },
        ReportText::from(message),
        Offset::from(0_u32),
        Offset::from(1_u32),
    );
}

#[test]
fn reports_are_listed_in_order_and_cleared() {
    let mut found = Diagnostics::default();
    record_fixture(&mut found, TreeImpact::Preserved, "first");
    record_fixture(&mut found, TreeImpact::Incomplete, "second");
    let listing: Vec<_> = reads::listed_reports(&found).collect();
    assert_eq!(listing.len(), 2_usize, "two diagnostics should be recorded");
    assert_eq!(
        listing.first().map(|entry| <&str>::from(entry.message)),
        Some("first"),
        "first message should preserve order"
    );
    assert_eq!(
        listing.get(1).map(|entry| <&str>::from(entry.message)),
        Some("second"),
        "second message should preserve order"
    );
    assert_eq!(
        listing.get(1).map(|entry| entry.metadata.code),
        Some(DiagnosticCode::from("fixture.code")),
        "diagnostic code should be retained"
    );
    assert_eq!(count(&found), Count::from(2_usize), "count should match");
    builders::clear_reports(&mut found);
    assert_eq!(
        count(&found),
        Count::from(0_usize),
        "clearing should reset count"
    );
    assert!(
        reads::listed_reports(&found).next().is_none(),
        "clearing should leave no diagnostics"
    );
}

#[test]
fn completeness_follows_the_impact_of_the_reports() {
    let mut found = Diagnostics::default();
    assert_eq!(
        incomplete_syntax(&found),
        SyntaxCompleteness::Complete,
        "empty diagnostics leave syntax complete"
    );
    record_fixture(&mut found, TreeImpact::Preserved, "kept");
    assert_eq!(
        incomplete_syntax(&found),
        SyntaxCompleteness::Complete,
        "preserved impact leaves syntax complete"
    );
    assert_eq!(
        incomplete_lexical_stream(&found),
        SyntaxCompleteness::Complete,
        "preserved impact leaves lexical stream complete"
    );
    record_fixture(&mut found, TreeImpact::LexicallyComplete, "recovered");
    assert_eq!(
        incomplete_syntax(&found),
        SyntaxCompleteness::Incomplete,
        "lexically-complete impact makes syntax incomplete"
    );
    assert_eq!(
        incomplete_lexical_stream(&found),
        SyntaxCompleteness::Complete,
        "lexically-complete impact leaves lexical stream complete"
    );
    record_fixture(&mut found, TreeImpact::Incomplete, "lost");
    assert_eq!(
        incomplete_lexical_stream(&found),
        SyntaxCompleteness::Incomplete,
        "incomplete impact makes lexical stream incomplete"
    );

    let mut tree = crate::author::types_test::fixture_trees::new(Off).empty();
    let sink = tree.writer(Count::from(4_usize));
    sink.enter_node(0_u16.into(), 0_u16.into(), Offset::from(0_u32));
    sink.diagnose_with_metadata(
        Offset::from(0_u32),
        Offset::from(1_u32),
        "recovered".into(),
        DiagnosticMetadata {
            phase: DiagnosticPhase::Validation,
            impact: TreeImpact::LexicallyComplete,
            code: DiagnosticCode::from("fixture.tree"),
        },
    );
    sink.leave_node(Offset::from(1_u32));
    let built = sink.finished();
    assert_eq!(
        incomplete_syntax_of_tree(built),
        SyntaxCompleteness::Incomplete,
        "tree diagnostic with lexically-complete impact marks syntax incomplete"
    );
    assert_eq!(
        incomplete_lexical_stream_of_tree(built),
        SyntaxCompleteness::Complete,
        "tree diagnostic with lexically-complete impact keeps lexical stream complete"
    );
}

#[test]
fn phases_and_impacts_have_their_query_names() {
    assert_eq!(
        <&str>::from(service::phase_spelling(DiagnosticPhase::Parse)),
        "parse",
        "parse phase query name"
    );
    assert_eq!(
        <&str>::from(service::phase_spelling(DiagnosticPhase::Validation)),
        "validation",
        "validation phase query name"
    );
    assert_eq!(
        <&str>::from(service::impact_spelling(TreeImpact::Preserved)),
        "preserved",
        "preserved impact query name"
    );
    assert_eq!(
        <&str>::from(service::impact_spelling(TreeImpact::LexicallyComplete)),
        "lexically-complete",
        "lexically-complete impact query name"
    );
    assert_eq!(
        <&str>::from(service::impact_spelling(TreeImpact::Incomplete)),
        "incomplete",
        "incomplete impact query name"
    );
    assert_eq!(
        <&str>::from(UNSPECIFIED_CODE),
        "unspecified",
        "unspecified diagnostic code text"
    );
}

#[derive(Default, Clone)]
struct BatchProbe(Arc<AtomicUsize>);
impl Instruments for BatchProbe {
    type Start = PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        assert_eq!(
            point,
            instrumentation::point_literal(b"language.diagnostics.rows")
        );
        point
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        assert_eq!(
            start,
            instrumentation::point_literal(b"language.diagnostics.rows")
        );
        let [count] = counts else {
            panic!("expected one batch count")
        };
        assert_eq!(count.name, instrumentation::count_literal(b"rows"));
        assert_eq!(u64::from(count.value), 2);
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
    }
    fn outcome(&self, _point: Self::Start, _outcome: OutcomeName) {}
}

#[derive(Default)]
struct Kept(Vec<SyntaxErrorRow>);
impl Rows<SyntaxErrorRow> for Kept {
    fn write(&mut self, row: SyntaxErrorRow) {
        self.0.push(row);
    }
    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {
        panic!("unexpected partial");
    }
    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {
        panic!("unexpected file partial");
    }
}

#[test]
fn diagnostic_batch_preserves_order_and_metadata_and_skips_empty_files() {
    let probe = BatchProbe::default();
    let dictionaries = crate::author::types_test::fixture_symbols::new(Off);
    let service = super::factory::new(
        probe.clone(),
        dictionaries.clone(),
        ryo_relations::cells::factory::new(Off),
    );
    check(&service, &probe);
}
fn check(service: &impl DiagnosticsServicePort, probe: &BatchProbe) {
    let dictionaries = crate::author::types_test::fixture_symbols::new(Off);
    let file = FileId::from(7);
    let mut words = dictionaries.layer(&FrozenDictionary::default());
    let mut rows = Kept::default();
    let mut tree = crate::author::types_test::fixture_trees::new(Off).empty();
    rows.0.extend(service.write_diagnostics(
        FileDiagnostics::from(tree.as_ref()),
        file,
        &mut words,
    ));
    let sink = tree.writer(Count::from(1));
    sink.enter_node(0_u16.into(), 0_u16.into(), Offset::from(0));
    for (ordinal, phase, impact, text) in [
        (
            0,
            DiagnosticPhase::Validation,
            TreeImpact::LexicallyComplete,
            "first",
        ),
        (1, DiagnosticPhase::Parse, TreeImpact::Incomplete, "second"),
    ] {
        sink.diagnose_with_metadata(
            Offset::from(ordinal),
            Offset::from(ordinal + 1),
            text.into(),
            DiagnosticMetadata {
                phase,
                impact,
                code: DiagnosticCode::from("bad.input"),
            },
        );
    }
    sink.leave_node(Offset::from(2));
    rows.0.extend(service.write_diagnostics(
        FileDiagnostics::from(sink.finished().as_ref()),
        file,
        &mut words,
    ));
    assert_eq!(probe.0.load(Ordering::SeqCst), 1);
    let [first, second] = rows.0.as_slice() else {
        panic!("two diagnostics")
    };
    let text = |id: Symbol| <&[u8]>::from(dictionaries.text(&words, TextId::from(u32::from(id))));
    assert_eq!(u64::from(first.id), 0x0000_0007_8000_0000);
    assert_eq!(u64::from(second.id), 0x0000_0007_8000_0001);
    assert_eq!(first.file, file);
    assert_eq!(second.file, file);
    assert_eq!(first.span.start, Offset::from(0));
    assert_eq!(second.span.end, Offset::from(2));
    assert_eq!(text(first.message), b"first");
    assert_eq!(text(second.message), b"second");
    assert_eq!(text(first.phase), b"validation");
    assert_eq!(text(second.phase), b"parse");
    assert_eq!(text(first.impact), b"lexically-complete");
    assert_eq!(text(second.impact), b"incomplete");
    assert_eq!(text(first.code), b"bad.input");
    assert_eq!(first.code, second.code);
}

/// Whether any recorded diagnostic indicates missing or recovered syntax.
#[must_use = "discarding syntax completeness drops the diagnostic verdict"]
fn incomplete_syntax(found: &Diagnostics) -> SyntaxCompleteness {
    if found.from.iter().enumerate().any(|(index, _)| {
        found
            .impact
            .get(index)
            .is_none_or(|impact| *impact != TreeImpact::Preserved)
    }) {
        SyntaxCompleteness::Incomplete
    } else {
        SyntaxCompleteness::Complete
    }
}

/// Whether lexical facts may be incomplete because tokenization stopped early.
#[cfg(test)]
#[must_use = "discarding lexical completeness drops the tokenization verdict"]
fn incomplete_lexical_stream(found: &Diagnostics) -> SyntaxCompleteness {
    if found.from.iter().enumerate().any(|(index, _)| {
        found
            .impact
            .get(index)
            .is_none_or(|impact| *impact == TreeImpact::Incomplete)
    }) {
        SyntaxCompleteness::Incomplete
    } else {
        SyntaxCompleteness::Complete
    }
}

/// Number of diagnostics recorded for the current file.
#[must_use = "discarding the diagnostic count drops the recorded total"]
fn count(found: &Diagnostics) -> Count {
    Count::from(found.from.len())
}

#[test]
fn diagnostic_batch_counts_only_rows_consumed_before_drop() {
    let kit = Recorder::default();
    let dictionaries = crate::author::types_test::fixture_symbols::new(Off);
    let mut words = dictionaries.layer(&FrozenDictionary::default());
    let service = super::factory::new(
        kit.clone(),
        dictionaries,
        ryo_relations::cells::factory::new(Off),
    );
    let file = FileId::from(7);
    drop(service.write_diagnostics(diagnostic_input(), file, &mut words));
    {
        let mut rows = service.write_diagnostics(diagnostic_input(), file, &mut words);
        assert!(rows.next().is_some());
    }
    let snapshot = kit.snapshot().expect("early drop closes the batch");
    let point = &snapshot.threads[&std::thread::current().id()].points["language.diagnostics.rows"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.counts["rows"], 1);
}

fn diagnostic_input<'a>() -> impl ExactSizeIterator<Item = Diagnostic<'a>> {
    std::iter::repeat_n(
        Diagnostic {
            start: Offset::from(0),
            end: Offset::from(1),
            message: "diagnostic".into(),
            metadata: DiagnosticMetadata {
                phase: DiagnosticPhase::Parse,
                impact: TreeImpact::Incomplete,
                code: DiagnosticCode::from("bad.input"),
            },
        },
        2,
    )
}
