//! Uniform syntax-only parse-memory multiplier contract check shared by every language adapter.

use super::constants::MIN_PARSE_MEMORY_SAMPLE_BYTES;
use super::errors::ParseMemoryError;
use super::types::{HeapBytes, ParseMemoryReport, ParseMemorySample};
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{FilePath, ObservedEntries, ObservedEntryState, ProjectSearchScope};
use crate::connection::concepts::file_project::interface::FileProject;
use crate::connection::concepts::language_connection::types::LanguageConnection;
use crate::connection::types::{
    FieldRequest, FillCompleteness, LanguageNaming, NoteRequest, RelationNeeds, VisitRequest,
    WalkRequest,
};
use core::hint::black_box;
use ryo_relations::FileId;
use ryo_table::Count;
use ryo_tree::{FileTree, TreeRead as _};
use std::path::Path;

impl ParseMemoryReport {
    /// Returns the hard peak-heap byte budget (`source_bytes * max_multiplier`).
    #[must_use = "discarding the computed byte budget drops the ceiling calculation"]
    pub fn budget_bytes(&self) -> HeapBytes {
        let source = usize::from(self.source_bytes);
        let mult = usize::try_from(u32::from(self.max_multiplier)).unwrap_or(usize::MAX);
        HeapBytes::from(source.saturating_mul(mult))
    }

    /// Returns the observed `peak_heap_bytes / source_bytes` ratio in integer hundredths
    /// (for example `1425` represents `14.25x`).
    #[must_use = "discarding the multiplier drops the measured memory amplification"]
    pub fn multiplier_hundredths(&self) -> Count {
        let source = usize::from(self.source_bytes);
        let peak = usize::from(self.peak_heap_bytes);
        if source == 0_usize {
            return Count::from(0_usize);
        }
        Count::from(peak.saturating_mul(100_usize) / source)
    }
}

/// Empty `FileProject` double used for standalone syntax-only parse-memory checks.
#[derive(Default)]
struct StandaloneProject {
    /// Undeclared search scope.
    scope: ProjectSearchScope,
}

impl FileProject for StandaloneProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }

    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

/// Runs a syntax-only walk (`needs = []`, `named = []`, `notes = Unwanted`, `fields = Unwanted`)
/// over a realistic ~200-300 KB source file and enforces `peak_heap_bytes <= max_multiplier * source_bytes`.
///
/// The caller supplies `peak_heap_bytes` (typically `|| HeapBytes::from(dhat::HeapStats::get().max_bytes)`
/// inside a fresh `dhat::Profiler` scope constructed after allocating `sample.source`) so peak live
/// heap across parser arenas and `FileTree` projection is measured with zero semantic fills requested.
///
/// # Errors
///
/// Returns [`ParseMemoryError`] if the sample is smaller than [`MIN_PARSE_MEMORY_SAMPLE_BYTES`],
/// the walk fails, syntax or fill completeness is incomplete, the resulting tree is empty, or
/// peak heap bytes exceed `sample.max_multiplier * sample.source.len()`.
pub fn check_parse_memory_multiplier<P>(
    linked: &LanguageConnection,
    sample: ParseMemorySample<'_>,
    mut peak_heap_bytes: P,
) -> Result<ParseMemoryReport, ParseMemoryError>
where
    P: FnMut() -> HeapBytes,
{
    let source_bytes = <&[u8]>::from(sample.source).len();
    if source_bytes < MIN_PARSE_MEMORY_SAMPLE_BYTES {
        return Err(ParseMemoryError::SampleTooSmall {
            source_bytes: Count::from(source_bytes),
            min_bytes: Count::from(MIN_PARSE_MEMORY_SAMPLE_BYTES),
        });
    }

    let project = StandaloneProject::default();
    let mut reader = linked.walk().open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let visit = VisitRequest {
        request: WalkRequest {
            path: sample.path,
            file: FileId::from(0_u32),
            source: sample.source,
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Unwanted,
        },
        needs: RelationNeeds(&[]),
        named: &[],
        project: &project,
    };

    let mut syntax = SyntaxCompleteness::Complete;
    let mut fills = FillCompleteness::Complete;
    let mut elements = Count::from(0_usize);
    let mut peak_during = HeapBytes::from(0_usize);

    reader.visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
        syntax = file.completeness.syntax;
        fills = file.facts.fills_are_complete();
        elements = file.tree.element_count();
        let _tree = black_box(file.tree);
        peak_during = peak_heap_bytes();
    })?;

    let peak_after = peak_heap_bytes();
    let peak = if peak_after > peak_during {
        peak_after
    } else {
        peak_during
    };

    if syntax != SyntaxCompleteness::Complete {
        return Err(ParseMemoryError::IncompleteSyntax(syntax));
    }
    if fills != FillCompleteness::Complete {
        return Err(ParseMemoryError::IncompleteFills(fills));
    }
    if usize::from(elements) == 0_usize {
        return Err(ParseMemoryError::EmptyTree);
    }

    let report = ParseMemoryReport {
        source_bytes: Count::from(source_bytes),
        peak_heap_bytes: peak,
        element_count: elements,
        max_multiplier: sample.max_multiplier,
    };
    let budget = report.budget_bytes();
    if peak > budget {
        return Err(ParseMemoryError::MultiplierExceeded {
            source_bytes: report.source_bytes,
            peak_heap_bytes: peak,
            max_multiplier: sample.max_multiplier,
            budget_bytes: budget,
        });
    }

    Ok(report)
}
