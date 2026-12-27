//! Diagnostic batch, shape, and capture fixture helpers for connection replays.

use crate::language_capture::{self, FixtureEvent};
use ryo_relations::catalog::schema::SyntaxErrorRow;
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::Symbol;
use ryo_replay::{Capture, ReplayError};
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, Count, NameText, Offset, ShapeColumn};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::{
    DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, FieldCode, KindBits, TreeImpact,
};
use ryo_tree::trees::interface::TreesServicePort as FileTrees;

/// Sink counting `SyntaxErrorRow` emissions from `ConnectionService::syntax_error_rows`.
#[derive(Default)]
pub(crate) struct SyntaxErrorCounter {
    /// Total diagnostic rows written.
    pub(crate) count: u64,
}

impl Rows<SyntaxErrorRow> for SyntaxErrorCounter {
    fn write(&mut self, _row: SyntaxErrorRow) {
        self.count = self.count.saturating_add(1_u64);
    }

    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {}

    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {}
}

/// Build the owned shape once from the ordered field declarations.
fn columns(fields: &[(&str, CellKind)]) -> Shape {
    Shape::from(
        fields
            .iter()
            .map(|&(name, kind)| ShapeColumn {
                name: name.to_owned().into(),
                kind,
            })
            .collect::<Vec<_>>(),
    )
}

/// Builds the 5-column shape matching `TokenLinkRow`.
pub(crate) fn token_link_shape() -> Shape {
    columns(&[
        ("source", CellKind::Node),
        ("target", CellKind::Node),
        ("link_kind", CellKind::Symbol),
        ("file", CellKind::File),
        ("span", CellKind::Span),
    ])
}

/// Builds the 3-column shape matching `NAMED_SCHEMA`.
pub(crate) fn named_shape() -> Shape {
    columns(&[
        ("label", CellKind::Symbol),
        ("file", CellKind::File),
        ("rank", CellKind::Number),
    ])
}

/// Builds a `FileTree` holding all diagnostics recorded in `events`.
pub(crate) fn build_diagnostic_tree<T>(
    trees: &T,
    events: &[FixtureEvent],
    vocab_kinds: u16,
) -> T::File
where
    T: FileTrees,
{
    let mut tree = trees.empty();
    let kind_count = usize::from(vocab_kinds).max(2_usize);
    let writer = tree.writer(Count::from(kind_count));
    writer.enter_node(
        KindBits::from(0_u16),
        FieldCode::NO_FIELD,
        Offset::from(0_u32),
    );
    for event in events {
        if let FixtureEvent::Diagnose {
            start,
            end,
            message,
        } = event
        {
            writer.diagnose_with_metadata(
                Offset::from(*start),
                Offset::from(*end),
                NameText::from(message.as_str()),
                DiagnosticMetadata {
                    phase: DiagnosticPhase::Parse,
                    impact: TreeImpact::Incomplete,
                    code: DiagnosticCode::from("P001"),
                },
            );
        }
    }
    writer.leave_node(Offset::from(1_u32));
    let _finished = writer.finished().as_ref();
    tree
}

/// Retain exact diagnostic rows and detect unexpected partial reports.
#[derive(Default)]
pub(crate) struct DiagnosticBatch {
    /// Ordered parser rows.
    pub(crate) rows: Vec<SyntaxErrorRow>,
    /// A partial report was emitted.
    pub(crate) incomplete: bool,
}

impl Rows<SyntaxErrorRow> for DiagnosticBatch {
    fn write(&mut self, row: SyntaxErrorRow) {
        self.rows.push(row);
    }
    fn partial(&mut self, _report: ReportText<'_>, _missing: Missing) {
        self.incomplete = true;
    }
    fn partial_at(&mut self, _file: FileId, _report: ReportText<'_>, _missing: Missing) {
        self.incomplete = true;
    }
}

impl DiagnosticBatch {
    /// Decode all referenced symbol IDs before comparing the complete ordered row sequence.
    pub(crate) fn decoded(&self, words: &Dictionary) -> Result<Vec<String>, ReplayError> {
        let text = |id: Symbol| {
            let bytes = &words[TextId::from(u32::from(id))];
            str::from_utf8(bytes).map_err(|error| ReplayError::new(error.to_string()))
        };
        self.rows
            .iter()
            .map(|row| {
                Ok(format!(
                    "{} {} {} {} {:?} {:?} {:?} {:?}",
                    u64::from(row.id),
                    u32::from(row.file),
                    u32::from(row.span.start),
                    u32::from(row.span.end),
                    text(row.message)?,
                    text(row.phase)?,
                    text(row.impact)?,
                    text(row.code)?
                ))
            })
            .collect()
    }
}

/// Decode the captured diagnostic input and the separately pinned decoded rows.
pub(crate) fn diagnostic_input<T>(
    trees: &T,
    capture: &Capture,
) -> Result<(T::File, FileId, Vec<String>), ReplayError>
where
    T: FileTrees,
{
    let fixture = language_capture::decode_capture(capture)?;
    let (index, file) = fixture
        .files
        .iter()
        .enumerate()
        .next_back()
        .ok_or_else(|| ReplayError::new("missing diagnostic file"))?;
    let tree = build_diagnostic_tree(trees, &file.events, fixture.vocab_kinds);
    let id =
        FileId::from(u32::try_from(index).map_err(|error| ReplayError::new(error.to_string()))?);
    let expected = str::from_utf8(capture.file("diagnostics.capture")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .lines()
        .map(str::to_owned)
        .collect();
    Ok((tree, id, expected))
}
