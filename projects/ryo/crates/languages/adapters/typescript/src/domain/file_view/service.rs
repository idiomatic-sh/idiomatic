//! The `file_view` service: implements `FileView` over a walked file's `FileTree`.

use super::interface::{FileView, OpenFile};
use super::types::{DiagnosticWriter, OpenedTree, TypeScriptFile};
use crate::domain::syntax::constants::{
    DIAGNOSTIC_CODE_UNSPECIFIED, DIAGNOSTIC_IMPACT_INCOMPLETE, DIAGNOSTIC_PHASE_PARSE,
};
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Cells, Dictionary, Intern as _, NameText, NodeId, Position, Symbol, TextBytes,
    TreeRead as _,
};
use ryo_language::{ChildOrdinal, DiagnosticRows, TreeText as _};

/// Worker-bound file views and file opening.
#[derive(Clone, Debug)]
pub(crate) struct FileViewService<I, C> {
    /// Kit used to record completion of the file tree.
    instruments: I,
    /// Node identity encoding.
    cells: C,
}

impl<I: ryo_language::Instruments, C: Cells> FileViewService<I, C> {
    /// Use the selected cell encoding for each file in the walk.
    pub(crate) const fn new(instruments: I, cells: C) -> Self {
        Self { instruments, cells }
    }
}

impl<I: ryo_language::Instruments, C: Cells> FileView for FileViewService<I, C> {
    type Kit = I;
    type Encoding = C;
    type Diagnostics<D: DiagnosticRows> = DiagnosticWriter<I, C, D>;

    fn encoding(&self) -> &Self::Encoding {
        &self.cells
    }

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
        self.cells.node_id(file.file, at)
    }

    fn span_at(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ByteSpan {
        file.table.span_of(at)
    }

    fn word(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        text: NameText<'_>,
    ) -> Symbol {
        let id = words.intern(TextBytes::from(<&str>::from(text).as_bytes()));
        Symbol::from(u32::from(id))
    }
}

impl<I: ryo_language::Instruments, C: Cells> OpenFile<I> for FileViewService<I, C> {
    fn open<'f>(&self, writer: &'f mut ryo_language::FileTreeWriter<'_, I>) -> OpenedTree<'f, I> {
        let start = self.instruments.enter(ryo_language::PointName::from(
            crate::types::TypescriptPoint::WalkFinished,
        ));
        let table = ryo_language::finished(writer);
        let view = OpenedTree {
            table,
            elements: table.element_count(),
        };
        self.instruments.leave(start, &[]);
        view
    }
}

impl<I: ryo_language::Instruments, C: Cells, D: DiagnosticRows> super::interface::WriteDiagnostics
    for DiagnosticWriter<I, C, D>
{
    type Kit = I;
    type Encoding = C;
    type Parser = D;

    fn new(instruments: Self::Kit, cells: Self::Encoding, diagnostics: Self::Parser) -> Self {
        Self {
            instruments,
            cells,
            diagnostics,
        }
    }

    fn syntax_error_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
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
                    words.intern(TextBytes::from(diag.message.0.as_bytes())),
                ));
                let phase = Symbol::from(u32::from(
                    words.intern(TextBytes::from(DIAGNOSTIC_PHASE_PARSE)),
                ));
                let impact = Symbol::from(u32::from(
                    words.intern(TextBytes::from(DIAGNOSTIC_IMPACT_INCOMPLETE)),
                ));
                let code = Symbol::from(u32::from(
                    words.intern(TextBytes::from(DIAGNOSTIC_CODE_UNSPECIFIED)),
                ));
                rows.write(ryo_language::SyntaxErrorRow {
                    id: self.cells.diagnostic_id(file.file, ordinal),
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
