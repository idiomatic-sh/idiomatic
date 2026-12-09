//! Operations over retained parser diagnostics and tree diagnostic streams.

use super::constants::UNSPECIFIED_CODE;
#[cfg(test)]
use super::constants::{
    INCOMPLETE_IMPACT, LEXICALLY_COMPLETE_IMPACT, PARSE_PHASE, PRESERVED_IMPACT, VALIDATION_PHASE,
};
use super::types::{Diagnostics, SyntaxCompleteness};
use ryo_relations::ReportText;
use ryo_table::{Count, NameText, Offset};
#[cfg(test)]
use ryo_tree::TreeText;
use ryo_tree::{Diagnostic, DiagnosticMetadata, DiagnosticPhase, TreeImpact};

/// Empties recorded diagnostics while retaining vector allocations.
pub(crate) fn clear(found: &mut Diagnostics) {
    found.text.0.clear();
    found.from.clear();
    found.to.clear();
    found.start.clear();
    found.end.clear();
    found.code.clear();
    found.phase.clear();
    found.impact.clear();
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

/// Whether any diagnostic on a finished `TreeText` compromises syntax completeness.
#[cfg(test)]
#[must_use = "discarding syntax completeness drops the tree diagnostic verdict"]
pub(crate) fn incomplete_syntax_of(tree: &impl TreeText) -> SyntaxCompleteness {
    if tree
        .diagnostics()
        .any(|diagnostic| diagnostic.metadata.impact != TreeImpact::Preserved)
    {
        SyntaxCompleteness::Incomplete
    } else {
        SyntaxCompleteness::Complete
    }
}

/// Whether any diagnostic on a finished `TreeText` compromises lexical completeness.
#[cfg(test)]
#[must_use = "discarding lexical completeness drops the tree lexical verdict"]
pub(crate) fn incomplete_lexical_stream_of(tree: &impl TreeText) -> SyntaxCompleteness {
    if tree
        .diagnostics()
        .any(|diagnostic| diagnostic.metadata.impact == TreeImpact::Incomplete)
    {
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
#[cfg(test)]
#[must_use = "discarding the phase name drops the query vocabulary label"]
pub(crate) fn phase_name(phase: DiagnosticPhase) -> NameText<'static> {
    NameText::from(match phase {
        DiagnosticPhase::Parse => PARSE_PHASE,
        DiagnosticPhase::Validation => VALIDATION_PHASE,
    })
}

/// Stable query vocabulary name for a diagnostic tree impact.
#[cfg(test)]
#[must_use = "discarding the impact name drops the query vocabulary label"]
pub(crate) fn impact_name(impact: TreeImpact) -> NameText<'static> {
    NameText::from(match impact {
        TreeImpact::Preserved => PRESERVED_IMPACT,
        TreeImpact::LexicallyComplete => LEXICALLY_COMPLETE_IMPACT,
        TreeImpact::Incomplete => INCOMPLETE_IMPACT,
    })
}
