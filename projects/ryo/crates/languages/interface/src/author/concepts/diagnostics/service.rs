//! Operations over retained parser diagnostics and tree diagnostic streams.
use super::constants::{
    INCOMPLETE_IMPACT, LEXICALLY_COMPLETE_IMPACT, PARSE_PHASE, PRESERVED_IMPACT, VALIDATION_PHASE,
};
use super::interface::DiagnosticsServicePort;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::catalog::schema::SyntaxErrorRow;
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::cells::types::FileId;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::{ByteSpan, NameText};
use ryo_tree::tree_read::types::{ChildOrdinal, Diagnostic, DiagnosticPhase, TreeImpact};
use std::marker::PhantomData;

/// A lazy batch closes on its final row, early drop or unwind on the opening thread.
struct DiagnosticBatch<'a, I: Instruments> {
    /// Recorder selected for the projection.
    observer: &'a I,
    /// Filled by the first pull, then consumed on close.
    start: Option<I::Start>,
    /// Rows already returned to the consumer.
    emitted: CountAmount,
    /// Always close the span on its opening thread.
    thread_bound: PhantomData<*const ()>,
}

impl<'a, I: Instruments> DiagnosticBatch<'a, I> {
    /// Prepare a thread-local measurement without timing an unpolled iterator.
    pub(super) fn new(observer: &'a I) -> Self {
        Self {
            observer,
            start: None,
            emitted: CountAmount::from(0),
            thread_bound: PhantomData,
        }
    }
}

impl<I: Instruments> Drop for DiagnosticBatch<'_, I> {
    fn drop(&mut self) {
        if let Some(mark) = self.start.take() {
            self.observer.leave(
                mark,
                &[MeasurementCount {
                    name: CountName::from(LanguageCount::Rows),
                    value: self.emitted,
                }],
            );
        }
    }
}

/// Stable query vocabulary name for a diagnostic phase.
#[must_use = "discarding the phase name drops the query vocabulary label"]
fn phase_name(phase: DiagnosticPhase) -> NameText<'static> {
    NameText::from(match phase {
        DiagnosticPhase::Parse => PARSE_PHASE,
        DiagnosticPhase::Validation => VALIDATION_PHASE,
    })
}

/// Stable query vocabulary name for a diagnostic tree impact.
#[must_use = "discarding the impact name drops the query vocabulary label"]
fn impact_name(impact: TreeImpact) -> NameText<'static> {
    NameText::from(match impact {
        TreeImpact::Preserved => PRESERVED_IMPACT,
        TreeImpact::LexicallyComplete => LEXICALLY_COMPLETE_IMPACT,
        TreeImpact::Incomplete => INCOMPLETE_IMPACT,
    })
}

/// Writes diagnostic batches with the observing kit bound by the relation filler.
#[derive(Clone, Debug)]
pub(super) struct DiagnosticsService<I: Instruments, D, C> {
    /// Observes this worker's nonempty batches.
    instruments: I,
    /// Resolve diagnostic spellings in the caller's worker layer.
    dictionaries: D,
    /// Construct diagnostic identifiers.
    cells: C,
}

impl<I: Instruments, D: InternServicePort, C: CellsServicePort> DiagnosticsService<I, D, C> {
    /// Intern one diagnostic spelling in the caller's file dictionary.
    fn intern_symbol(&self, words: &mut Dictionary, text: TextBytes<'_>) -> Symbol {
        Symbol::from(u32::from(self.dictionaries.intern(words, text)))
    }

    /// Bind the source worker's kit for this relation request.
    #[must_use = "use the bound service to write diagnostic rows"]
    pub(super) fn new(instruments: I, dictionaries: D, cells: C) -> Self {
        Self {
            instruments,
            dictionaries,
            cells,
        }
    }
}

impl<I: Instruments, D: InternServicePort, C: CellsServicePort> DiagnosticsServicePort
    for DiagnosticsService<I, D, C>
{
    fn write_diagnostics<'a>(
        &'a self,
        diagnostics: impl ExactSizeIterator<Item = Diagnostic<'a>> + 'a,
        file: FileId,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = SyntaxErrorRow> + 'a {
        let mut remaining = diagnostics.len();
        let mut rows = self.syntax_error_rows(diagnostics, file, words);
        let mut batch = Some(DiagnosticBatch::new(&self.instruments));
        std::iter::from_fn(move || {
            // A size hint can end measurement, but only the source can end the stream.
            let Some(active) = batch.as_mut().filter(|_| remaining > 0) else {
                return rows.next();
            };
            if active.start.is_none() {
                active.start = Some(
                    active
                        .observer
                        .enter(PointName::from(LanguagePoint::DiagnosticRows)),
                );
            }
            let row = rows.next();
            if row.is_some() {
                active.emitted = CountAmount::from(u64::from(active.emitted) + 1);
                remaining -= 1;
            }
            if row.is_none() || remaining == 0 {
                drop(batch.take());
            }
            row
        })
    }

    fn syntax_error_rows<'a>(
        &'a self,
        diagnostics: impl ExactSizeIterator<Item = Diagnostic<'a>> + 'a,
        file: FileId,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = SyntaxErrorRow> + 'a {
        diagnostics.enumerate().map(move |(number, diagnostic)| {
            let ordinal = ChildOrdinal::from(u32::try_from(number).unwrap_or(u32::MAX));
            SyntaxErrorRow {
                id: self.cells.diagnostic_id(file, ordinal),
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
            }
        })
    }
}
#[cfg(test)]
pub(super) fn phase_spelling(phase: DiagnosticPhase) -> NameText<'static> {
    phase_name(phase)
}
#[cfg(test)]
pub(super) fn impact_spelling(impact: TreeImpact) -> NameText<'static> {
    impact_name(impact)
}
