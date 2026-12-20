//! The `file_view` service: implements `FileViewServicePort` over a walked file's `FileColumns`.
use super::interface::FileViewServicePort;
use super::interface::SyntaxErrorRowsServicePort;
use super::types::{OpenedTree, TypeScriptFile};
use crate::domain::syntax::constants::{
    DIAGNOSTIC_CODE_UNSPECIFIED, DIAGNOSTIC_IMPACT_INCOMPLETE, DIAGNOSTIC_PHASE_PARSE,
};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::types::TypescriptPoint;
use ryo_language::ByteSpan;
use ryo_language::CellsServicePort;
use ryo_language::ChildOrdinal;
use ryo_language::DiagnosticRows as FileDiagnostics;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::RowsServicePort;
use ryo_language::Symbol;
use ryo_language::SyntaxErrorRow;
use ryo_language::TableOrdinal;
use ryo_language::TextBytes;
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort as DiagnosticRows;
use ryo_language::author::concepts::symbol_table::types::SymbolText;

/// Reads file view with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct FileViewService<Owner, D = (), A = (), C = (), Output = ()> {
    /// Projects parser diagnostics for this worker.
    diagnostics: A,
    /// Encoder for nodes and diagnostic ordinals.
    cells: C,
    /// Resolve worker-local spellings.
    dictionaries: D,
    /// The worker owns its recorder. A projection borrows the entire worker.
    owner: Owner,
    /// A bound projection borrows one concrete destination for its entire lifetime.
    output: Output,
}

impl<
    C: CellsServicePort + Clone + Send + Sync + 'static,
    D: Dictionaries,
    A: DiagnosticRows + Clone + Send + Sync + 'static,
    I,
> FileViewService<I, D, A, C>
where
    I: Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(instruments: I, dictionaries: D, diagnostics: A, cells: C) -> Self {
        Self {
            diagnostics,
            cells,
            dictionaries,
            owner: instruments,
            output: (),
        }
    }
}

impl<
    C: CellsServicePort + Clone + Send + Sync + 'static,
    D: Dictionaries,
    A: DiagnosticRows + Clone + Send + Sync + 'static,
    I,
> FileViewServicePort for FileViewService<I, D, A, C>
where
    I: Instruments,
{
    type Instruments = I;
    fn of_kinds<'f>(
        &self,
        file: &'f TypeScriptFile<'_>,
        kinds: &'f [Kind],
    ) -> impl Iterator<Item = Position> + 'f {
        kinds
            .iter()
            .flat_map(move |kind| file.table[syntax_types::kind_bits(*kind)].iter().copied())
    }

    fn written<'f>(&self, file: &TypeScriptFile<'f>, at: Position) -> NameText<'f> {
        let span = Element::from((file.table, at)).span;
        NameText::from(SymbolText::from((file.source, span.start, span.end)))
    }

    fn node_cell(&self, file: &TypeScriptFile<'_>, at: Position) -> NodeId {
        self.cells.node_id(file.file, at)
    }

    fn span_at(&self, file: &TypeScriptFile<'_>, at: Position) -> ByteSpan {
        Element::from((file.table, at)).span
    }

    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol {
        let id = self
            .dictionaries
            .intern(words, TextBytes::from(<&str>::from(text).as_bytes()));
        Symbol::from(u32::from(id))
    }
    fn open<'f>(&self, table: &'f FileColumns) -> OpenedTree<'f> {
        let start = self.owner.enter(PointName::from(TypescriptPoint::Finished));
        let view = OpenedTree {
            table,
            elements: FileSummary::from(table).elements,
        };
        self.owner.leave(start, &[]);
        view
    }
    type SyntaxErrorRows<'a, Out: RowsServicePort<SyntaxErrorRow> + 'a>
        = FileViewService<&'a Self, (), (), (), &'a mut Out>
    where
        Self: 'a;
}

impl<
    C: CellsServicePort + Clone + Send + Sync + 'static,
    D: Dictionaries,
    A: DiagnosticRows + Clone + Send + Sync + 'static,
    I,
    Out: RowsServicePort<SyntaxErrorRow>,
> SyntaxErrorRowsServicePort for FileViewService<&FileViewService<I, D, A, C>, (), (), (), &mut Out>
where
    I: Instruments,
{
    fn syntax_error_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(DiagnosticWriter.syntax_error_rows)
        )));
        for row in reader.diagnostics.write_diagnostics(
            FileDiagnostics::from(file.table),
            file.file,
            words,
        ) {
            rows.write(row);
        }
        if let Some(semantics) = file.semantics {
            let base = usize::from(FileSummary::from(file.table).errors);
            for (offset, diag) in semantics.diagnostics.iter().enumerate() {
                let ordinal =
                    ChildOrdinal::from(TableOrdinal::from_index(base.saturating_add(offset)).0);
                let message = Symbol::from(u32::from(
                    reader
                        .dictionaries
                        .intern(words, TextBytes::from(diag.message.0.as_bytes())),
                ));
                let phase = Symbol::from(u32::from(
                    reader
                        .dictionaries
                        .intern(words, TextBytes::from(DIAGNOSTIC_PHASE_PARSE)),
                ));
                let impact = Symbol::from(u32::from(
                    reader
                        .dictionaries
                        .intern(words, TextBytes::from(DIAGNOSTIC_IMPACT_INCOMPLETE)),
                ));
                let code = Symbol::from(u32::from(
                    reader
                        .dictionaries
                        .intern(words, TextBytes::from(DIAGNOSTIC_CODE_UNSPECIFIED)),
                ));
                rows.write(SyntaxErrorRow {
                    id: reader.cells.diagnostic_id(file.file, ordinal),
                    message,
                    phase,
                    impact,
                    code,
                    file: file.file,
                    span: diag.span,
                });
            }
        }

        reader.owner.leave(start, &[]);
    }
}

impl<'a, Worker, Out> From<(&'a Worker, &'a mut Out)>
    for FileViewService<&'a Worker, (), (), (), &'a mut Out>
{
    fn from((owner, output): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            owner,
            output,
            diagnostics: (),
            cells: (),
            dictionaries: (),
        }
    }
}
