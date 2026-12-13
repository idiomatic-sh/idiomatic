//! Operations over retained parser diagnostics and tree diagnostic streams.

use super::constants::UNSPECIFIED_CODE;
use super::constants::{
    INCOMPLETE_IMPACT, LEXICALLY_COMPLETE_IMPACT, PARSE_PHASE, PRESERVED_IMPACT, VALIDATION_PHASE,
};
use super::interface::{DiagnosticName, DiagnosticRows, RetainedDiagnostics};
use super::types::{Diagnostics, SyntaxCompleteness};
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::{Cells, FileId, ReportText, Rows, Symbol, syntax_error::SyntaxErrorRow};
use ryo_symbols::{Dictionary, Intern as _, TextBytes};
use ryo_table::ByteSpan;
use ryo_table::{Count, NameText, Offset};
use ryo_tree::{ChildOrdinal, FileTree, TreeText as _};
use ryo_tree::{Diagnostic, DiagnosticMetadata, DiagnosticPhase, TreeImpact};

/// Maximum diagnostic entry capacity retained between files.
const SOFT_CAP_DIAGNOSTICS: usize = 256;

/// Maximum diagnostic message text byte capacity retained between files (`4 KiB`).
const SOFT_CAP_DIAGNOSTIC_TEXT_BYTES: usize = 4 * 1024;

/// Clears `vec` and shrinks it back to `SOFT_CAP_DIAGNOSTICS` when oversized.
#[inline]
fn shrink_diag_vec<T>(vec: &mut Vec<T>) {
    vec.clear();
    if vec.capacity() > SOFT_CAP_DIAGNOSTICS {
        vec.shrink_to(SOFT_CAP_DIAGNOSTICS);
    }
}

impl RetainedDiagnostics for Diagnostics {
    fn clear(&mut self) {
        self.text.0.clear();
        if self.text.0.capacity() > SOFT_CAP_DIAGNOSTIC_TEXT_BYTES {
            self.text.0.shrink_to(SOFT_CAP_DIAGNOSTIC_TEXT_BYTES);
        }
        shrink_diag_vec(&mut self.from);
        shrink_diag_vec(&mut self.to);
        shrink_diag_vec(&mut self.start);
        shrink_diag_vec(&mut self.end);
        shrink_diag_vec(&mut self.code);
        shrink_diag_vec(&mut self.phase);
        shrink_diag_vec(&mut self.impact);
    }

    fn record(
        &mut self,
        metadata: DiagnosticMetadata,
        message: ReportText<'_>,
        start: Offset,
        end: Offset,
    ) {
        let from = Offset::from(u32::try_from(self.text.0.len()).unwrap_or(u32::MAX));
        self.from.push(from);
        self.text.0.push_str(<&str>::from(message));
        let to = Offset::from(u32::try_from(self.text.0.len()).unwrap_or(u32::MAX));
        self.to.push(to);
        self.start.push(start);
        self.end.push(end);
        self.code.push(metadata.code);
        self.phase.push(metadata.phase);
        self.impact.push(metadata.impact);
    }

    fn listed(&self) -> impl Iterator<Item = Diagnostic<'_>> {
        self.from
            .iter()
            .zip(&self.to)
            .enumerate()
            .map(|(number, (from, to))| {
                let from_index = usize::try_from(u32::from(*from)).unwrap_or(usize::MAX);
                let to_index = usize::try_from(u32::from(*to)).unwrap_or(usize::MAX);
                let message = self.text.0.get(from_index..to_index).unwrap_or_default();
                Diagnostic {
                    start: self.start.get(number).copied().unwrap_or_default(),
                    end: self.end.get(number).copied().unwrap_or_default(),
                    message: NameText::from(message),
                    metadata: DiagnosticMetadata {
                        phase: self
                            .phase
                            .get(number)
                            .copied()
                            .unwrap_or(DiagnosticPhase::Parse),
                        impact: self
                            .impact
                            .get(number)
                            .copied()
                            .unwrap_or(TreeImpact::Incomplete),
                        code: self.code.get(number).copied().unwrap_or(UNSPECIFIED_CODE),
                    },
                }
            })
    }

    fn incomplete_syntax(&self) -> SyntaxCompleteness {
        if self.from.iter().enumerate().any(|(index, _)| {
            self.impact
                .get(index)
                .is_none_or(|impact| *impact != TreeImpact::Preserved)
        }) {
            SyntaxCompleteness::Incomplete
        } else {
            SyntaxCompleteness::Complete
        }
    }

    #[cfg(test)]
    fn incomplete_lexical_stream(&self) -> SyntaxCompleteness {
        if self.from.iter().enumerate().any(|(index, _)| {
            self.impact
                .get(index)
                .is_none_or(|impact| *impact == TreeImpact::Incomplete)
        }) {
            SyntaxCompleteness::Incomplete
        } else {
            SyntaxCompleteness::Complete
        }
    }

    fn count(&self) -> Count {
        Count::from(self.from.len())
    }
}

impl DiagnosticName for DiagnosticPhase {
    fn diagnostic_name(self) -> NameText<'static> {
        NameText::from(match self {
            Self::Parse => PARSE_PHASE,
            Self::Validation => VALIDATION_PHASE,
        })
    }
}

impl DiagnosticName for TreeImpact {
    fn diagnostic_name(self) -> NameText<'static> {
        NameText::from(match self {
            Self::Preserved => PRESERVED_IMPACT,
            Self::LexicallyComplete => LEXICALLY_COMPLETE_IMPACT,
            Self::Incomplete => INCOMPLETE_IMPACT,
        })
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
                        <&str>::from(diagnostic.metadata.phase.diagnostic_name()).as_bytes(),
                    ),
                ),
                impact: intern_symbol(
                    words,
                    TextBytes::from(
                        <&str>::from(diagnostic.metadata.impact.diagnostic_name()).as_bytes(),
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
