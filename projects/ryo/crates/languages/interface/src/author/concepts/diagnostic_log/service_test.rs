//! Diagnostic retention and completeness on reused files.
use super::interface::RetainedDiagnostics as _;
use super::types::Diagnostics;
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::{FileTreeFactory, FileTrees as _};
use ryo_relations::ReportText;
use ryo_table::{Count, Offset};
use ryo_tree::tree_write::service::{finished, writer};
use ryo_tree::{
    DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, FileTree, TreeImpact, TreeText,
    TreeWrite as _,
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
    found.record(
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
    let listing: Vec<_> = found.listed().collect();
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
    assert_eq!(found.count(), Count::from(2_usize), "count should match");
    found.clear();
    assert_eq!(
        found.count(),
        Count::from(0_usize),
        "clearing should reset count"
    );
    assert!(
        found.listed().next().is_none(),
        "clearing should leave no diagnostics"
    );
}

#[test]
fn completeness_follows_the_impact_of_the_reports() {
    let mut found = Diagnostics::default();
    assert_eq!(
        found.incomplete_syntax(),
        SyntaxCompleteness::Complete,
        "empty diagnostics leave syntax complete"
    );
    record_fixture(&mut found, TreeImpact::Preserved, "kept");
    assert_eq!(
        found.incomplete_syntax(),
        SyntaxCompleteness::Complete,
        "preserved impact leaves syntax complete"
    );
    assert_eq!(
        found.incomplete_lexical_stream(),
        SyntaxCompleteness::Complete,
        "preserved impact leaves lexical stream complete"
    );
    record_fixture(&mut found, TreeImpact::LexicallyComplete, "recovered");
    assert_eq!(
        found.incomplete_syntax(),
        SyntaxCompleteness::Incomplete,
        "lexically-complete impact makes syntax incomplete"
    );
    assert_eq!(
        found.incomplete_lexical_stream(),
        SyntaxCompleteness::Complete,
        "lexically-complete impact leaves lexical stream complete"
    );
    record_fixture(&mut found, TreeImpact::Incomplete, "lost");
    assert_eq!(
        found.incomplete_lexical_stream(),
        SyntaxCompleteness::Incomplete,
        "incomplete impact makes lexical stream incomplete"
    );

    let mut tree: FileTree<instrumentation::Off> =
        FileTreeFactory::new(instrumentation::Off).empty();
    let mut sink = writer(&mut tree, Count::from(4_usize));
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
    let built = finished(&mut sink);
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
fn diagnostic_reuse_resets_all_columns_after_a_large_file() {
    let mut found = Diagnostics::default();
    for _ in 0_usize..300_usize {
        record_fixture(
            &mut found,
            TreeImpact::Incomplete,
            "oversized fixture message",
        );
    }
    found.clear();
    let metadata = DiagnosticMetadata {
        phase: DiagnosticPhase::Parse,
        impact: TreeImpact::Preserved,
        code: DiagnosticCode::from("new.file"),
    };
    found.record(
        metadata,
        ReportText::from("échec"),
        Offset::from(7),
        Offset::from(12),
    );
    assert_eq!(found.count(), Count::from(1_usize));
    assert_eq!(found.incomplete_syntax(), SyntaxCompleteness::Complete);
    assert_eq!(
        found.incomplete_lexical_stream(),
        SyntaxCompleteness::Complete
    );
    let entry = found.listed().next().expect("one diagnostic after reuse");
    assert_eq!(entry.metadata, metadata);
    assert_eq!(entry.start, Offset::from(7));
    assert_eq!(entry.end, Offset::from(12));
    assert_eq!(<&str>::from(entry.message), "échec");
}
