//! Diagnostic row projection and stable vocabulary names.

use super::constants::UNSPECIFIED_CODE;
use super::types::DiagnosticLabel;
use crate::{Dictionaries as _, DictionaryFactory};
use crate::{FileTreeFactory, FileTrees as _};
use ryo_relations::ReportText;
use ryo_table::{Count, Offset};
use ryo_tree::tree_write::service::{finished, writer};
use ryo_tree::{DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, TreeImpact, TreeWrite as _};

#[test]
fn phases_and_impacts_have_their_query_names() {
    assert_eq!(
        <&str>::from(DiagnosticLabel::from(DiagnosticPhase::Parse).0),
        "parse",
        "parse phase query name"
    );
    assert_eq!(
        <&str>::from(DiagnosticLabel::from(DiagnosticPhase::Validation).0),
        "validation",
        "validation phase query name"
    );
    assert_eq!(
        <&str>::from(DiagnosticLabel::from(TreeImpact::Preserved).0),
        "preserved",
        "preserved impact query name"
    );
    assert_eq!(
        <&str>::from(DiagnosticLabel::from(TreeImpact::LexicallyComplete).0),
        "lexically-complete",
        "lexically-complete impact query name"
    );
    assert_eq!(
        <&str>::from(DiagnosticLabel::from(TreeImpact::Incomplete).0),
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
struct Kept(Vec<ryo_relations::syntax_error::SyntaxErrorRow>);
impl ryo_relations::Rows<ryo_relations::syntax_error::SyntaxErrorRow> for Kept {
    fn write(&mut self, row: ryo_relations::syntax_error::SyntaxErrorRow) {
        self.0.push(row);
    }
    fn partial(&mut self, _report: ReportText<'_>, _missing: ryo_relations::Missing) {
        panic!("unexpected partial");
    }
    fn partial_at(
        &mut self,
        _file: ryo_relations::FileId,
        _report: ReportText<'_>,
        _missing: ryo_relations::Missing,
    ) {
        panic!("unexpected file partial");
    }
}

#[test]
fn diagnostic_batch_preserves_order_and_metadata_and_skips_empty_files() {
    use super::interface::DiagnosticRows as _;
    use ryo_symbols::Lookup as _;
    let probe = BatchProbe::default();
    let service =
        super::service::DiagnosticRowsService::new(ryo_relations::CellsService, probe.clone());
    for _ in 0_u32..2 {
        let before = probe.0.load(std::sync::atomic::Ordering::SeqCst);
        let file = ryo_relations::FileId::from(7);
        let mut words = DictionaryFactory::new(instrumentation::Off)
            .layer(&ryo_symbols::FrozenDictionary::default());
        let mut rows = Kept::default();
        let mut tree = FileTreeFactory::new(instrumentation::Off).empty();
        service.write_diagnostics(&tree, file, &mut words, &mut rows);
        let mut sink = writer(&mut tree, Count::from(1));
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
        service.write_diagnostics(finished(&mut sink), file, &mut words, &mut rows);
        assert_eq!(
            probe.0.load(std::sync::atomic::Ordering::SeqCst),
            before + 1
        );
        let [first, second] = rows.0.as_slice() else {
            panic!("two diagnostics")
        };
        let text = |id: ryo_relations::Symbol| {
            <&[u8]>::from(words.text(ryo_symbols::TextId::from(u32::from(id))))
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
}

/// Uses the file number and ordinal directly to distinguish this codec from the native layout.
struct SelectedCells;

impl ryo_relations::Cells for SelectedCells {
    fn to_bits(&self, value: ryo_relations::Value) -> ryo_table::CellWord {
        ryo_relations::CellsService.to_bits(value)
    }
    fn decode(&self, kind: ryo_table::CellKind, word: ryo_table::CellWord) -> ryo_relations::Value {
        ryo_relations::CellsService.decode(kind, word)
    }
    fn node_id(
        &self,
        file: ryo_relations::FileId,
        position: ryo_table::Position,
    ) -> ryo_relations::NodeId {
        ryo_relations::CellsService.node_id(file, position)
    }
    fn node_file(&self, node: ryo_relations::NodeId) -> ryo_relations::FileId {
        ryo_relations::CellsService.node_file(node)
    }
    fn node_position(&self, node: ryo_relations::NodeId) -> ryo_table::Position {
        ryo_relations::CellsService.node_position(node)
    }
    fn diagnostic_id(
        &self,
        file: ryo_relations::FileId,
        ordinal: ryo_tree::ChildOrdinal,
    ) -> ryo_relations::NodeId {
        ryo_relations::NodeId::from(
            100 * u64::from(u32::from(file)) + u64::from(u32::from(ordinal)),
        )
    }
    fn location(&self, span: ryo_table::ByteSpan) -> ryo_relations::Locatedness {
        ryo_relations::CellsService.location(span)
    }
}

#[test]
fn diagnostic_ids_follow_the_selected_cell_encoding() {
    use super::interface::DiagnosticRows as _;
    let service = super::service::DiagnosticRowsService::new(SelectedCells, instrumentation::Off);
    let mut words = DictionaryFactory::new(instrumentation::Off)
        .layer(&ryo_symbols::FrozenDictionary::default());
    let mut tree = FileTreeFactory::new(instrumentation::Off).empty();
    let mut sink = writer(&mut tree, Count::from(1));
    sink.enter_node(0_u16.into(), 0_u16.into(), Offset::from(0));
    for text in ["first", "second"] {
        sink.diagnose(
            Offset::from(0),
            Offset::from(1),
            ryo_table::NameText::from(text),
        );
    }
    sink.leave_node(Offset::from(1));
    let mut rows = Kept::default();
    service.write_diagnostics(
        finished(&mut sink),
        ryo_relations::FileId::from(7),
        &mut words,
        &mut rows,
    );
    assert_eq!(
        rows.0
            .iter()
            .map(|row| u64::from(row.id))
            .collect::<Vec<_>>(),
        [700, 701]
    );
}
