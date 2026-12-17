//! Operations over retained parser diagnostics and tree diagnostic streams.
use super::constants::{
    INCOMPLETE_IMPACT, LEXICALLY_COMPLETE_IMPACT, PARSE_PHASE, PRESERVED_IMPACT, UNSPECIFIED_CODE,
    VALIDATION_PHASE,
};
use super::interface::DiagnosticRows;
use super::types::{Diagnostics, SyntaxCompleteness};
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::CellsService;
use ryo_relations::catalog::schema::SyntaxErrorRow;
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::FileId;
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::row_writer::types::ReportText;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::{ByteSpan, Count, NameText, Offset};
use ryo_tree::tree_read::types::{
    ChildOrdinal, Diagnostic, DiagnosticMetadata, DiagnosticPhase, TreeImpact,
};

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

/// Empties recorded diagnostics and shrinks oversized buffers back to soft caps.
pub(crate) fn clear(found: &mut Diagnostics) {
    found.text.0.clear();
    if found.text.0.capacity() > SOFT_CAP_DIAGNOSTIC_TEXT_BYTES {
        found.text.0.shrink_to(SOFT_CAP_DIAGNOSTIC_TEXT_BYTES);
    }
    shrink_diag_vec(&mut found.from);
    shrink_diag_vec(&mut found.to);
    shrink_diag_vec(&mut found.start);
    shrink_diag_vec(&mut found.end);
    shrink_diag_vec(&mut found.code);
    shrink_diag_vec(&mut found.phase);
    shrink_diag_vec(&mut found.impact);
}

/// Records one diagnostic with its producer stage, stable code, and tree impact.
pub(crate) fn record(
    found: &mut Diagnostics,
    metadata: DiagnosticMetadata,
    message: ReportText<'_>,
    start: Offset,
    end: Offset,
) {
    let from = Offset::from(u32::try_from(found.text.0.len()).unwrap_or(u32::MAX));
    found.from.push(from);
    found.text.0.push_str(<&str>::from(message));
    let to = Offset::from(u32::try_from(found.text.0.len()).unwrap_or(u32::MAX));
    found.to.push(to);
    found.start.push(start);
    found.end.push(end);
    found.code.push(metadata.code);
    found.phase.push(metadata.phase);
    found.impact.push(metadata.impact);
}

/// Iterates over every recorded diagnostic in insertion order.
pub(crate) fn listed(found: &Diagnostics) -> impl Iterator<Item = Diagnostic<'_>> {
    found
        .from
        .iter()
        .zip(&found.to)
        .enumerate()
        .map(|(number, (from, to))| {
            let from_index = usize::try_from(u32::from(*from)).unwrap_or(usize::MAX);
            let to_index = usize::try_from(u32::from(*to)).unwrap_or(usize::MAX);
            let message = found.text.0.get(from_index..to_index).unwrap_or_default();
            Diagnostic {
                start: found.start.get(number).copied().unwrap_or_default(),
                end: found.end.get(number).copied().unwrap_or_default(),
                message: NameText::from(message),
                metadata: DiagnosticMetadata {
                    phase: found
                        .phase
                        .get(number)
                        .copied()
                        .unwrap_or(DiagnosticPhase::Parse),
                    impact: found
                        .impact
                        .get(number)
                        .copied()
                        .unwrap_or(TreeImpact::Incomplete),
                    code: found.code.get(number).copied().unwrap_or(UNSPECIFIED_CODE),
                },
            }
        })
}

/// Whether any recorded diagnostic indicates missing or recovered syntax.
#[must_use = "discarding syntax completeness drops the diagnostic verdict"]
pub(crate) fn incomplete_syntax(found: &Diagnostics) -> SyntaxCompleteness {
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
pub(crate) fn incomplete_lexical_stream(found: &Diagnostics) -> SyntaxCompleteness {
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
pub(crate) fn count(found: &Diagnostics) -> Count {
    Count::from(found.from.len())
}

/// Stable query vocabulary name for a diagnostic phase.
#[must_use = "discarding the phase name drops the query vocabulary label"]
pub(crate) fn phase_name(phase: DiagnosticPhase) -> NameText<'static> {
    NameText::from(match phase {
        DiagnosticPhase::Parse => PARSE_PHASE,
        DiagnosticPhase::Validation => VALIDATION_PHASE,
    })
}

/// Stable query vocabulary name for a diagnostic tree impact.
#[must_use = "discarding the impact name drops the query vocabulary label"]
pub(crate) fn impact_name(impact: TreeImpact) -> NameText<'static> {
    NameText::from(match impact {
        TreeImpact::Preserved => PRESERVED_IMPACT,
        TreeImpact::LexicallyComplete => LEXICALLY_COMPLETE_IMPACT,
        TreeImpact::Incomplete => INCOMPLETE_IMPACT,
    })
}

/// Writes diagnostic batches with the observing kit bound by the relation filler.
#[derive(Clone, Debug)]
pub struct DiagnosticRowsService<I: Instruments, D> {
    /// Observes this worker's nonempty batches.
    instruments: I,
    /// Resolve diagnostic spellings in the caller's worker layer.
    dictionaries: D,
}

impl<I: Instruments, D: InternServicePort> DiagnosticRowsService<I, D> {
    /// Intern one diagnostic spelling in the caller's file dictionary.
    fn intern_symbol(&self, words: &mut Dictionary, text: TextBytes<'_>) -> Symbol {
        Symbol::from(u32::from(self.dictionaries.intern(words, text)))
    }

    /// Bind the source worker's kit for this relation request.
    #[must_use = "use the bound service to write diagnostic rows"]
    pub fn new(instruments: I, dictionaries: D) -> Self {
        Self {
            instruments,
            dictionaries,
        }
    }
}

impl<I: Instruments, D: InternServicePort> DiagnosticRows for DiagnosticRowsService<I, D> {
    fn write_diagnostics<'a>(
        &self,
        diagnostics: impl ExactSizeIterator<Item = Diagnostic<'a>>,
        file: FileId,
        words: &mut Dictionary,
        rows: &mut impl Rows<SyntaxErrorRow>,
    ) {
        let count = diagnostics.len();
        if count == 0 {
            return;
        }
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::DiagnosticRows));
        self.syntax_error_rows(diagnostics, file, words, rows);
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Rows),
                value: CountAmount::from(u64::try_from(count).unwrap_or(u64::MAX)),
            }],
        );
    }

    fn syntax_error_rows<'a>(
        &self,
        diagnostics: impl ExactSizeIterator<Item = Diagnostic<'a>>,
        file: FileId,
        words: &mut Dictionary,
        rows: &mut impl Rows<SyntaxErrorRow>,
    ) {
        for (number, diagnostic) in diagnostics.enumerate() {
            let ordinal = ChildOrdinal::from(u32::try_from(number).unwrap_or(u32::MAX));
            rows.write(SyntaxErrorRow {
                id: CellsService.diagnostic_id(file, ordinal),
                message: self.intern_symbol(
                    words,
                    TextBytes::from(<&str>::from(diagnostic.message).as_bytes()),
                ),
                phase: self.intern_symbol(
                    words,
                    TextBytes::from(<&str>::from(phase_name(diagnostic.metadata.phase)).as_bytes()),
                ),
                impact: self.intern_symbol(
                    words,
                    TextBytes::from(
                        <&str>::from(impact_name(diagnostic.metadata.impact)).as_bytes(),
                    ),
                ),
                code: self.intern_symbol(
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
    }
}
