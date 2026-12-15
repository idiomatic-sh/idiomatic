//! The `file_view` service: implements `FileViewServicePort` over a walked file's `FileTree`.

use super::interface::FileViewServicePort;
use super::types::{OpenedTree, TypeScriptFile};
use crate::domain::syntax::constants::{
    DIAGNOSTIC_CODE_UNSPECIFIED, DIAGNOSTIC_IMPACT_INCOMPLETE, DIAGNOSTIC_PHASE_PARSE,
};
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Dictionary, NameText, NodeId, Position, Symbol, TextBytes,
    TreeRead as _,
};
use ryo_language::{ChildOrdinal, TreeText as _};

/// Reads file view with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct FileViewService<I, D, A> {
    /// Projects parser diagnostics for this worker.
    diagnostics: A,
    /// Resolve worker-local spellings.
    dictionaries: D,
    /// Recorder selected when constructing the worker.
    instruments: I,
}

impl<
    D: ryo_language::Dictionaries,
    A: ryo_language::DiagnosticRows + Clone + Send + Sync + 'static,
    I,
> FileViewService<I, D, A>
where
    I: ryo_language::Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(instruments: I, dictionaries: D, diagnostics: A) -> Self {
        Self {
            diagnostics,
            dictionaries,
            instruments,
        }
    }
}

impl<
    D: ryo_language::Dictionaries,
    A: ryo_language::DiagnosticRows + Clone + Send + Sync + 'static,
    I,
> FileViewServicePort for FileViewService<I, D, A>
where
    I: ryo_language::Instruments,
{
    type Instruments = I;
    fn of_kinds<'f>(
        &self,
        file: &'f TypeScriptFile<'_, impl ryo_language::Instruments>,
        kinds: &'f [Kind],
    ) -> impl Iterator<Item = Position> + 'f {
        kinds
            .iter()
            .flat_map(move |kind| file.table.ids_of_kind(kind_bits(*kind)).iter().copied())
    }

    fn written<'f>(
        &self,
        file: &TypeScriptFile<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> NameText<'f> {
        let span = file.table.span_of(at);
        file.source.row_text(span.start, span.end)
    }

    fn node_cell(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId {
        CellsService.node_id(file.file, at)
    }

    fn span_at(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ByteSpan {
        file.table.span_of(at)
    }

    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol {
        let id = self
            .dictionaries
            .intern(words, TextBytes::from(<&str>::from(text).as_bytes()));
        Symbol::from(u32::from(id))
    }
    fn open<'f>(&self, writer: &'f mut ryo_language::FileTreeWriter<'_, I>) -> OpenedTree<'f, I> {
        let start = self.instruments.enter(ryo_language::PointName::from(
            crate::types::TypescriptPoint::Finished,
        ));
        let table = ryo_language::finished(writer);
        let view = OpenedTree {
            table,
            elements: table.element_count(),
        };
        self.instruments.leave(start, &[]);
        view
    }
    fn syntax_error_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::SyntaxErrorRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DiagnosticWriter.syntax_error_rows)
            )));
        self.diagnostics
            .write_diagnostics(file.table, file.file, words, rows);
        if let Some(semantics) = file.semantics {
            let base = usize::from(file.table.syntax_error_count());
            for (offset, diag) in semantics.diagnostics.iter().enumerate() {
                let ordinal = ChildOrdinal::from(
                    u32::try_from(base.saturating_add(offset)).unwrap_or(u32::MAX),
                );
                let message = Symbol::from(u32::from(
                    self.dictionaries
                        .intern(words, TextBytes::from(diag.message.0.as_bytes())),
                ));
                let phase = Symbol::from(u32::from(
                    self.dictionaries
                        .intern(words, TextBytes::from(DIAGNOSTIC_PHASE_PARSE)),
                ));
                let impact = Symbol::from(u32::from(
                    self.dictionaries
                        .intern(words, TextBytes::from(DIAGNOSTIC_IMPACT_INCOMPLETE)),
                ));
                let code = Symbol::from(u32::from(
                    self.dictionaries
                        .intern(words, TextBytes::from(DIAGNOSTIC_CODE_UNSPECIFIED)),
                ));
                rows.write(ryo_language::SyntaxErrorRow {
                    id: CellsService.diagnostic_id(file.file, ordinal),
                    message,
                    phase,
                    impact,
                    code,
                    file: file.file,
                    span: diag.span,
                });
            }
        }

        self.instruments.leave(start, &[]);
    }
}
