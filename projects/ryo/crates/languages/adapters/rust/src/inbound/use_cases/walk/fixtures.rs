//! Test support for the per-file `walk` use case: fake syntax port returning `WalkError::Library`
//! and helper visitor for exercising `WalkUseCase::walk`.

use crate::domain::file_view::types::RustWalk;
use crate::fixtures::contract::{ColumnSink, EmptyProject, QuietKit};
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::Output;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    AbsenceCause, ByteSlice, ColumnNumber, ColumnSet, Count, Demand, FactAnswer, FactSource,
    FieldRequest, FileFacts, FileId, FileRelation, FileTree, FileVisit, Flag, Instruments,
    LanguageNaming, MeasurementCount, NamedRequest, NoteRequest, OutcomeName, PointName, Relation,
    RelationNeeds, SourcePath, SourceWords, Symbols, WalkError, WalkRequest,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Thread-safe `Instruments` spy counting enter/leave pairs for error-path span-balance tests.
#[derive(Clone, Debug, Default)]
pub(crate) struct CountingKit {
    /// Count of `enter` calls recorded.
    pub(crate) enters: Arc<AtomicUsize>,
    /// Count of `leave` calls recorded.
    pub(crate) leaves: Arc<AtomicUsize>,
}

impl Instruments for CountingKit {
    type Start = ();

    fn enter(&self, _point: PointName) {
        let _prev = self.enters.fetch_add(1, Ordering::Relaxed);
    }

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {
        let _prev = self.leaves.fetch_add(1, Ordering::Relaxed);
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Builds a walk wired with `FailingSyntax` and a caller-provided `Instruments` spy.
#[must_use = "constructs a walk wired with a failing syntax double and measuring kit"]
pub(crate) fn failing_walk_with<I>(
    instruments: I,
) -> RustWalk<WalkPorts<FailingSyntax, impl NotesPort, I>>
where
    I: Instruments,
{
    RustWalk {
        ports: WalkPorts {
            syntax: FailingSyntax,
            notes: postcard(),
            instruments,
        },
    }
}

/// Syntax port double that always fails with `WalkError::Library`.
pub(crate) struct FailingSyntax;

impl SyntaxPort for FailingSyntax {
    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }

    fn read(&self, _text: SyntaxSource<'_>, _out: &mut impl Output) -> Result<(), WalkError> {
        Err(WalkError::Library)
    }
}

/// Builds a walk wired with `FailingSyntax` to test `WalkError::Library` propagation.
#[must_use = "constructs a walk wired with a failing syntax double for unit tests"]
pub(crate) fn failing_walk() -> RustWalk<WalkPorts<FailingSyntax, impl NotesPort, QuietKit>> {
    RustWalk {
        ports: WalkPorts {
            syntax: FailingSyntax,
            notes: postcard(),
            instruments: QuietKit,
        },
    }
}

/// Summary of one relation fill produced by `fill_with`.
#[derive(Clone, Debug)]
pub(crate) struct FillSummary {
    /// Answer returned by `FactSource::fill`.
    pub(crate) answer: FactAnswer,
    /// Number of columns written into the sink.
    pub(crate) columns: Count,
    /// Number of rows written into the sink.
    pub(crate) rows: Count,
}

/// Visitor recording a relation fill's `FactAnswer` and row count.
pub(crate) struct DemandVisitor {
    /// Relation to request during the visit.
    pub(crate) relation: Relation,
    /// Demand passed to `facts.fill`.
    pub(crate) demand: Demand,
    /// Observed answer returned by `facts.fill`.
    pub(crate) answer: Option<FactAnswer>,
    /// Number of rows written into the column sink.
    pub(crate) row_count: Count,
    /// Number of columns written into the column sink.
    pub(crate) column_count: Count,
}

impl FileVisit for DemandVisitor {
    fn visit<F>(&mut self, file: FileFacts<'_, F>)
    where
        F: FactSource,
    {
        let mut words = ryo_language::layer(&ryo_language::FrozenDictionary::default());
        let mut sink = ColumnSink::default();
        let answer = file
            .facts
            .fill(self.relation, &self.demand, &mut words, &mut sink);
        self.answer = Some(answer);
        self.column_count = Count::from(sink.columns.len());
        self.row_count = Count::from(sink.columns.first().map_or(0, Vec::len));
    }
}

/// Runs `walk` over `source` at `path` and fills `relation` under `demand`.
///
/// # Errors
///
/// Propagates any `WalkError` returned by `WalkUseCase::walk`.
pub(crate) fn fill_with<W>(
    walk: &W,
    path: SourcePath<'_>,
    source: SyntaxSource<'_>,
    relation: Relation,
    demand: Demand,
) -> Result<FillSummary, WalkError>
where
    W: WalkUseCase,
{
    let mut scratch = W::Scratch::default();
    let mut file_tree = FileTree::default();
    let mut tree = ryo_language::writer(&mut file_tree, W::KIND_COUNT);
    let mut visitor = DemandVisitor {
        relation,
        demand,
        answer: None,
        row_count: Count::from(0_usize),
        column_count: Count::from(0_usize),
    };
    let request = WalkRequest {
        path,
        file: FileId::from(0_u32),
        source: ByteSlice::from(source.0),
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        fields: FieldRequest::Wanted,
    };
    walk.walk(
        request,
        RelationNeeds(&[relation]),
        &mut tree,
        &mut scratch,
        &mut visitor,
    )?;
    let answer = visitor
        .answer
        .unwrap_or(FactAnswer::Refused(AbsenceCause::NotYetRead));
    Ok(FillSummary {
        answer,
        columns: visitor.column_count,
        rows: visitor.row_count,
    })
}

/// Visitor probing an unsupported named relation request.
pub(crate) struct UnsupportedNamedVisitor<'a> {
    /// Original walk request forwarded to `NamedRequest`.
    pub(crate) request: WalkRequest<'a>,
    /// Unknown relation descriptor sent to `FactSource::named`.
    pub(crate) unknown: FileRelation,
    /// Whether `WalkError::Unsupported` was returned.
    pub(crate) unsupported: Flag,
}

impl FileVisit for UnsupportedNamedVisitor<'_> {
    fn visit<F>(&mut self, file: FileFacts<'_, F>)
    where
        F: FactSource,
    {
        let mut words = ryo_language::layer(&ryo_language::FrozenDictionary::default());
        let mut symbols = Symbols::default();
        let project = EmptyProject::default();
        let mut sink = ColumnSink::default();
        let results = file.facts.named(
            NamedRequest {
                tree: file.tree,
                relations: &[&self.unknown],
                request: self.request,
                project: &project,
                words: &mut words,
                symbols: &mut symbols,
            },
            &mut [&mut sink],
        );
        self.unsupported = if matches!(results.as_slice(), [Err(WalkError::Unsupported)]) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    }
}

/// Convenience helper constructing a `Demand::Columns` over `0..count`.
#[must_use = "constructs a Demand::Columns covering the requested column ordinals"]
pub(crate) fn all_columns(count: Count) -> Demand {
    let limit = u32::try_from(usize::from(count)).unwrap_or(u32::MAX);
    let cols: Vec<ColumnNumber> = (0_u32..limit).map(ColumnNumber::from).collect();
    Demand::Columns(ColumnSet(cols.into_boxed_slice()))
}
