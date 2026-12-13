//! Project tree diagnostic streams into syntax-error rows.

use super::constants::{
    INCOMPLETE_IMPACT, LEXICALLY_COMPLETE_IMPACT, PARSE_PHASE, PRESERVED_IMPACT, VALIDATION_PHASE,
};
use super::interface::DiagnosticRows;
use super::types::DiagnosticLabel;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::{Cells, FileId, Rows, Symbol, syntax_error::SyntaxErrorRow};
use ryo_symbols::{Dictionary, Intern as _, TextBytes};
use ryo_table::ByteSpan;
use ryo_table::NameText;
use ryo_tree::{ChildOrdinal, FileTree, TreeText as _};
use ryo_tree::{DiagnosticPhase, TreeImpact};

impl From<DiagnosticPhase> for DiagnosticLabel {
    fn from(value: DiagnosticPhase) -> Self {
        Self(NameText::from(match value {
            DiagnosticPhase::Parse => PARSE_PHASE,
            DiagnosticPhase::Validation => VALIDATION_PHASE,
        }))
    }
}

impl From<TreeImpact> for DiagnosticLabel {
    fn from(value: TreeImpact) -> Self {
        Self(NameText::from(match value {
            TreeImpact::Preserved => PRESERVED_IMPACT,
            TreeImpact::LexicallyComplete => LEXICALLY_COMPLETE_IMPACT,
            TreeImpact::Incomplete => INCOMPLETE_IMPACT,
        }))
    }
}

/// Writes diagnostic batches with the observing kit selected by the worker's root.
#[derive(Clone, Debug)]
pub struct DiagnosticRowsService<C, I> {
    /// Encodes diagnostic identities with the provider’s selected cell policy.
    cells: C,
    /// Observes this worker's nonempty batches.
    instruments: I,
}

impl<C: Cells, I: Instruments> DiagnosticRowsService<C, I> {
    /// Retain the worker recorder across file visits.
    #[must_use = "use the bound service to write diagnostic rows"]
    pub const fn new(cells: C, instruments: I) -> Self {
        Self { cells, instruments }
    }
}

impl<C: Cells, I: Instruments> DiagnosticRows for DiagnosticRowsService<C, I> {
    fn write_diagnostics(
        &self,
        tree: &FileTree<impl Instruments>,
        file: FileId,
        words: &mut Dictionary<impl Instruments>,
        rows: &mut impl Rows<SyntaxErrorRow>,
    ) {
        let count = usize::from(tree.syntax_error_count());
        if count == 0 {
            return;
        }
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::DiagnosticRows));
        for (number, diagnostic) in tree.diagnostics().enumerate() {
            let ordinal = ChildOrdinal::from(u32::try_from(number).unwrap_or(u32::MAX));
            rows.write(SyntaxErrorRow {
                id: self.cells.diagnostic_id(file, ordinal),
                message: intern_symbol(
                    words,
                    TextBytes::from(<&str>::from(diagnostic.message).as_bytes()),
                ),
                phase: intern_symbol(
                    words,
                    TextBytes::from(
                        <&str>::from(DiagnosticLabel::from(diagnostic.metadata.phase).0).as_bytes(),
                    ),
                ),
                impact: intern_symbol(
                    words,
                    TextBytes::from(
                        <&str>::from(DiagnosticLabel::from(diagnostic.metadata.impact).0)
                            .as_bytes(),
                    ),
                ),
                code: intern_symbol(
                    words,
                    TextBytes::from(<&str>::from(diagnostic.metadata.code).as_bytes()),
                ),
                file,
                span: ByteSpan {
                    start: diagnostic.start,
                    end: diagnostic.end,
                },
            });
        }

        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Rows),
                value: CountAmount::from(u64::try_from(count).unwrap_or(u64::MAX)),
            }],
        );
    }
}

/// Intern one diagnostic spelling in the caller's file dictionary.
fn intern_symbol(words: &mut Dictionary<impl Instruments>, text: TextBytes<'_>) -> Symbol {
    Symbol::from(u32::from(words.intern(text)))
}
