//! Record parser diagnostics, recover message slices and classify incomplete files.
use super::interface::RetainedDiagnostics;
use super::types::Diagnostics;
use crate::author::concepts::diagnostics::constants::UNSPECIFIED_CODE;
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use ryo_relations::ReportText;
use ryo_table::{Count, NameText, Offset};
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
