//! Unit tests for diagnostic recording, tree-text completeness, and vocabulary names.

use super::constants::UNSPECIFIED_CODE;
use super::service::{
    clear, count, impact_name, incomplete_lexical_stream, incomplete_syntax, listed, phase_name,
    record,
};
use super::types::{Diagnostics, SyntaxCompleteness};
use crate::Dictionaries as _;
use crate::FileTrees as _;
use ryo_relations::row_writer::types::ReportText;
use ryo_table::table::types::{Count, Offset};

use ryo_tree::{
    tree_events::interface::TreeEventsServicePort as _,
    tree_read::types::{DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, TreeImpact},
    tree_reports::interface::TreeReportsServicePort as TreeText,
};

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
    record(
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
    let listing: Vec<_> = listed(&found).collect();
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
    clear(&mut found);
    assert_eq!(
        count(&found),
        Count::from(0_usize),
        "clearing should reset count"
    );
    assert!(
        listed(&found).next().is_none(),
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

    let mut tree = crate::testing::trees::factory::new(instrumentation::Off).empty();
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
        <&str>::from(phase_name(DiagnosticPhase::Parse)),
        "parse",
        "parse phase query name"
    );
    assert_eq!(
        <&str>::from(phase_name(DiagnosticPhase::Validation)),
        "validation",
        "validation phase query name"
    );
    assert_eq!(
        <&str>::from(impact_name(TreeImpact::Preserved)),
        "preserved",
        "preserved impact query name"
    );
    assert_eq!(
        <&str>::from(impact_name(TreeImpact::LexicallyComplete)),
        "lexically-complete",
        "lexically-complete impact query name"
    );
    assert_eq!(
        <&str>::from(impact_name(TreeImpact::Incomplete)),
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
struct BatchProbe(std::sync::Arc<std::sync::atomic::AtomicUsize>);
impl instrumentation::Instruments for BatchProbe {
    type Start = instrumentation::PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        assert_eq!(
            point,
            instrumentation::point_literal(b"language.diagnostics.rows")
        );
        point
    }
    fn leave(&self, start: Self::Start, counts: &[instrumentation::MeasurementCount]) {
        assert_eq!(
            start,
            instrumentation::point_literal(b"language.diagnostics.rows")
        );
        let [count] = counts else {
            panic!("expected one batch count")
        };
        assert_eq!(count.name, instrumentation::count_literal(b"rows"));
        assert_eq!(u64::from(count.value), 2);
        let _previous = self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
    fn outcome(&self, _point: Self::Start, _outcome: instrumentation::OutcomeName) {}
}

#[derive(Default)]
struct Kept(Vec<ryo_relations::catalog::types::SyntaxErrorRow>);
impl ryo_relations::row_writer::interface::Rows<ryo_relations::catalog::types::SyntaxErrorRow>
    for Kept
{
    fn write(&mut self, row: ryo_relations::catalog::types::SyntaxErrorRow) {
        self.0.push(row);
    }
    fn partial(
        &mut self,
        _report: ReportText<'_>,
        _missing: ryo_relations::row_writer::types::Missing,
    ) {
        panic!("unexpected partial");
    }
    fn partial_at(
        &mut self,
        _file: ryo_relations::cells::types::FileId,
        _report: ReportText<'_>,
        _missing: ryo_relations::row_writer::types::Missing,
    ) {
        panic!("unexpected file partial");
    }
}

#[test]
fn diagnostic_batch_preserves_order_and_metadata_and_skips_empty_files() {
    use super::interface::DiagnosticRows as _;
    use ryo_symbols::lookup::interface::LookupServicePort as _;
    let probe = BatchProbe::default();
    let dictionaries = ryo_symbols::factory::new(instrumentation::Off);
    let service = super::service::DiagnosticRowsService::new(probe.clone(), dictionaries.clone());
    let file = ryo_relations::cells::types::FileId::from(7);
    let mut words = dictionaries.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let mut rows = Kept::default();
    let mut tree = crate::testing::trees::factory::new(instrumentation::Off).empty();
    service.write_diagnostics(
        crate::FileDiagnostics::from(tree.as_ref()),
        file,
        &mut words,
        &mut rows,
    );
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
    service.write_diagnostics(
        crate::FileDiagnostics::from(sink.finished().as_ref()),
        file,
        &mut words,
        &mut rows,
    );
    assert_eq!(probe.0.load(std::sync::atomic::Ordering::SeqCst), 1);
    let [first, second] = rows.0.as_slice() else {
        panic!("two diagnostics")
    };
    let text = |id: ryo_relations::terms::types::Symbol| {
        <&[u8]>::from(dictionaries.text(
            &words,
            ryo_symbols::lookup::types::TextId::from(u32::from(id)),
        ))
    };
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

use crate::TreeRead as _;
