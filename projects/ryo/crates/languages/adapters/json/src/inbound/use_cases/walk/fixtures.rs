//! Test support for the JSON `walk` use case: column sink, full-column demand builder, and walk runner.

use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase as _};
use ryo_language::{
    ByteSlice, ColumnNumber, ColumnSet, Count, Demand, FactAnswer, FactSource as _, FieldRequest,
    FileId, FileRelation, Flag, FrozenDictionary, NamedRequest, Relation, SourcePath, WalkError,
    WalkRequest, writer,
};

/// Summary of one relation fill produced by `FillProbe`.
#[derive(Debug)]
pub(crate) struct FillSummary {
    /// Fixture node numbers by tree storage position.
    pub(crate) preorder: Vec<u32>,
    /// Columns in catalog order, before decoding.
    pub(crate) sink: ColumnSink,
    /// Dictionary containing the symbols written during this fill.
    pub(crate) lookup: FrozenDictionary,
    /// Answer returned by `FactSource::fill`.
    pub(crate) answer: FactAnswer,
    /// Number of columns pushed into the sink.
    pub(crate) columns: Count,
    /// Number of rows written in the first column.
    pub(crate) rows: Count,
}

/// Builds a full-column demand for `count` columns.
#[must_use = "constructs a full-column demand for unit tests"]
pub(crate) fn all_columns(count: Count) -> Demand {
    let cols: Vec<ColumnNumber> = (0..usize::from(count))
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols.into_boxed_slice()))
}

/// Visitor that fills one relation inside `WalkUseCase::walk`.
struct SingleFillVisitor<'a, W, I> {
    /// Instruments for dictionary storage.
    storage: I,
    /// Same worker that owns the parsed model.
    pub(super) worker: &'a W,
    /// Relation to fill.
    relation: Relation,
    /// Column demand.
    demand: &'a Demand,
    /// Captured summary after the fill.
    summary: Option<FillSummary>,
}

impl<I: ryo_language::Instruments, W: ryo_language::Fillers<Instruments = I>>
    ryo_language::ParsedVisitServicePort<W> for SingleFillVisitor<'_, W, I>
{
    fn visit<'file>(
        &mut self,
        file: ryo_language::ParsedFile<'file, W::Instruments, &mut W::File<'file>>,
    ) where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::DictionaryFactory::new(self.storage.clone()),
            &FrozenDictionary::default(),
        );
        let mut sink = ColumnSink::default();
        let answer = facts.fill(self.relation, self.demand, &mut words, &mut sink);
        let columns = Count::from(sink.columns.len());
        let rows = Count::from(sink.columns.first().map_or(0, Vec::len));
        self.summary = Some(FillSummary {
            answer,
            columns,
            rows,
            sink,
            preorder: fixture_nodes(file.tree),
            lookup: ryo_language::freeze(words),
        });
    }
}

/// Bind the worker and storage before walking a sample.
pub(crate) struct FillProbe<'a, W, I> {
    /// Worker under test.
    walk: &'a W,
    /// Instruments for tree and dictionary storage.
    storage: I,
}

impl<'a, W: WalkProviderServicePort<Instruments = I>, I: ryo_language::Instruments>
    FillProbe<'a, W, I>
{
    /// Select the worker and the storage kit independently.
    pub(crate) fn new(walk: &'a W, storage: I) -> Self {
        Self { walk, storage }
    }

    /// Walk the file and capture the requested relation.
    pub(crate) fn fill(
        self,
        path: SourcePath<'_>,
        source: SyntaxSource<'_>,
        relation: Relation,
        demand: &Demand,
    ) -> Result<FillSummary, WalkError> {
        let walk = self.walk;
        let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
            self.storage.clone(),
        ));
        let mut builder = writer(&mut tree, W::KIND_COUNT);
        let mut scratch = W::Scratch::default();
        let request = WalkRequest {
            path,
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.0),
            fields: FieldRequest::Wanted,
        };
        let mut visitor = SingleFillVisitor {
            worker: walk,
            storage: self.storage,
            relation,
            demand,
            summary: None,
        };
        ryo_language::walk::factory::new(walk, &mut builder, &mut scratch, &mut visitor)
            .walk(request)?;
        visitor.summary.ok_or(WalkError::Unsupported)
    }
}

/// Visitor probing `FactSource::named` for an unsupported named relation.
pub(crate) struct UnsupportedNamedVisitor<'a, W> {
    /// Same worker that owns the parsed model.
    pub(super) worker: &'a W,
    /// Named relation to request.
    pub(crate) unknown: FileRelation,
    /// Raised when `FactSource::named` returns `[Err(WalkError::Unsupported)]`.
    pub(crate) unsupported: Flag,
}

impl<W: ryo_language::Fillers<Instruments = QuietKit>> ryo_language::ParsedVisitServicePort<W>
    for UnsupportedNamedVisitor<'_, W>
{
    fn visit<'file>(
        &mut self,
        file: ryo_language::ParsedFile<'file, W::Instruments, &mut W::File<'file>>,
    ) where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::DictionaryFactory::new(QuietKit),
            &FrozenDictionary::default(),
        );
        let mut sink = ColumnSink::default();
        let relations = [&self.unknown];
        let req = NamedRequest {
            relations: &relations,
            words: &mut words,
        };
        let answers = facts.named(req, &mut [&mut sink]);
        if matches!(answers.as_slice(), [Err(WalkError::Unsupported)]) {
            self.unsupported = Flag::Raised;
        }
    }
}

/// Records how many complete ordinal passes a visit performs.
#[derive(Clone, Debug, Default)]
pub(crate) struct OrdinalPasses(std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl ryo_language::Instruments for OrdinalPasses {
    type Start = ryo_language::PointName;

    fn enter(&self, point: Self::Start) -> Self::Start {
        point
    }
    fn leave(&self, start: Self::Start, _counts: &[ryo_language::MeasurementCount]) {
        if <&str>::from(start) == "ryo_json::domain::walked_values::service::FileViews.places" {
            let _previous = self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    fn outcome(&self, _point: Self::Start, _outcome: ryo_language::OutcomeName) {}
}

/// Bind one instrumented worker for the repeated ordinal checks.
pub(super) struct OrdinalVisitor<'a, W> {
    /// Worker under test.
    pub(super) worker: &'a W,
    /// Observe the worker's ordinal passes.
    pub(super) probe: &'a OrdinalPasses,
}

impl<W: ryo_language::Fillers<Instruments = OrdinalPasses>> ryo_language::ParsedVisitServicePort<W>
    for OrdinalVisitor<'_, W>
{
    fn visit<'file>(
        &mut self,
        file: ryo_language::ParsedFile<'file, W::Instruments, &mut W::File<'file>>,
    ) where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::DictionaryFactory::new(self.probe.clone()),
            &FrozenDictionary::default(),
        );
        let before = self.probe.0.load(std::sync::atomic::Ordering::Relaxed);
        for (relation, passes) in [
            (Relation::Comment, 0),
            (Relation::Entry, 1),
            (Relation::Mapping, 1),
            (Relation::SequenceElement, 1),
        ] {
            let mut sink = ColumnSink::default();
            let answer = facts.fill(relation, &Demand::Exists, &mut words, &mut sink);
            assert!(matches!(
                answer,
                FactAnswer::Answered(ryo_language::FillExtent::Asked)
            ));
            assert_eq!(
                self.probe.0.load(std::sync::atomic::Ordering::Relaxed),
                before + passes
            );
        }
    }
}

/// The typed references number nodes and tokens together in depth-first source order.
fn fixture_nodes(tree: &ryo_language::FileTree<impl ryo_language::Instruments>) -> Vec<u32> {
    use ryo_language::TreeRead as _;
    let mut preorder = vec![u32::MAX; usize::from(tree.element_count())];
    let mut stack = Vec::new();
    if !preorder.is_empty() {
        stack.push(ryo_language::Position::from(0_u32));
    }
    let mut next = 0_u32;
    while let Some(position) = stack.pop() {
        let index = usize::try_from(u32::from(position)).unwrap_or(usize::MAX);
        let slot = preorder
            .get_mut(index)
            .unwrap_or_else(|| panic!("unknown position {index}"));
        assert_eq!(*slot, u32::MAX, "node visited twice");
        *slot = next;
        next += 1;
        stack.extend(tree.children_of(position).iter().rev().copied());
    }
    preorder
}
