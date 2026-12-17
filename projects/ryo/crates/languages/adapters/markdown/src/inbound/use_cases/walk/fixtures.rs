//! Unit test helpers for the `walk` use case.
use crate::fixtures::contract::{ColumnSink, QuietKit};
use ryo_language::AbsenceCause;
use ryo_language::ColumnNumber;
use ryo_language::ColumnSet;
use ryo_language::Count;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::FrozenDictionary;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::Position;
use ryo_language::Relation;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::NamedFillServicePort as _;
use ryo_language::connection::types::{FileRelation, FileRows, NamedRequest};

use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort as _, FactsServicePort, FileFactsServicePort,
    WorkerFactsServicePort as _,
};
use ryo_language::connection::concepts::fillers::interface::FillersServicePort;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FieldRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as _;

/// Result of running one walk and filling one relation.
#[derive(Debug)]
pub(crate) struct FillSummary {
    /// Fixture node numbers by tree storage position.
    pub(crate) preorder: Vec<u32>,
    /// Columns in catalog order, before decoding.
    pub(crate) sink: ColumnSink,
    /// Dictionary containing the symbols written during this fill.
    pub(crate) lookup: Dictionary,
    /// Answer returned by `FactSource::fill`.
    pub(crate) answer: FactAnswer,
    /// Number of rows written into the first column.
    pub(crate) row_count: usize,
}

/// Builds a `Demand::Columns` requesting every column of a relation with `count` columns.
#[must_use = "builds a full-column demand for testing relation fills"]
pub(crate) fn all_columns(count: Count) -> Demand {
    let cols: Vec<ColumnNumber> = (0..usize::from(count))
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols.into_boxed_slice()))
}

/// Parsed file callback capturing a single relation fill during unit tests.
struct CaptureFill<'a, W, I> {
    /// Instruments for dictionary storage.
    storage: I,
    /// Same worker that owns the parsed model.
    pub(super) worker: &'a W,
    /// Relation to fill.
    relation: Relation,
    /// Demand passed to `FactSource::fill`.
    demand: Demand,
    /// Captured summary once visited.
    summary: Option<FillSummary>,
}

impl<I: Instruments, W: FillersServicePort<Instruments = I>> ParsedVisitServicePort<W>
    for CaptureFill<'_, W, I>
{
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let policies = ryo_language::connection::concepts::facts::factory::new(
            ryo_language::connection::concepts::filler_writer::factory::new(
                ryo_provider_fixtures::cells(self.worker.instruments().clone()),
                self.worker.instruments().clone(),
            ),
            self.worker.instruments().clone(),
        );
        let bound = bind(&policies, self.worker);
        let mut facts = bound.open(file.model);

        let mut words = Dictionaries::layer(
            &ryo_provider_fixtures::dictionaries(self.storage.clone()),
            &FrozenDictionary::default(),
        );
        let mut sink = ColumnSink::default();
        let answer = bind_sink(&mut facts, &mut sink).fill(self.relation, &self.demand, &mut words);
        let row_count = sink.columns.first().map_or(0, Vec::len);
        self.summary = Some(FillSummary {
            answer,
            row_count,
            sink,
            preorder: fixture_nodes(file.tree),
            lookup: words,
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

impl<'a, W: WalkProviderServicePort<Instruments = I>, I: Instruments> FillProbe<'a, W, I> {
    /// Select the worker and the storage kit independently.
    pub(crate) fn new(walk: &'a W, storage: I) -> Self {
        Self { walk, storage }
    }

    /// Walk the file and capture the requested relation.
    pub(crate) fn fill(
        self,
        path: SourcePath<'_>,
        source: ByteSlice<'_>,
        relation: Relation,
        demand: Demand,
    ) -> Result<FillSummary, WalkError> {
        let walk = self.walk;
        let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(self.storage.clone()));
        let builder = TreeRead::writer(&mut tree, W::KIND_COUNT);
        let mut scratch = walk.parser_scratch();
        let mut capture = CaptureFill {
            worker: walk,
            storage: self.storage.clone(),
            relation,
            demand,
            summary: None,
        };
        W::UseCase::from((walk, &mut *builder, &mut scratch, &mut capture)).walk(WalkRequest {
            path,
            file: FileId::from(0_u32),
            source,
            fields: FieldRequest::Wanted,
        })?;
        Ok(capture.summary.unwrap_or(FillSummary {
            answer: FactAnswer::Refused(AbsenceCause::NotYetRead),
            row_count: 0,
            sink: ColumnSink::default(),
            preorder: Vec::new(),
            lookup: Dictionaries::layer(
                &ryo_provider_fixtures::dictionaries(self.storage),
                &FrozenDictionary::default(),
            ),
        }))
    }
}

/// The typed references number nodes and tokens together in depth-first source order.
fn fixture_nodes(tree: &FileColumns) -> Vec<u32> {
    let mut preorder = vec![u32::MAX; usize::from(ryo_language::FileSummary::from(tree).elements)];
    let mut stack = Vec::new();
    if !preorder.is_empty() {
        stack.push(Position::from(0_u32));
    }
    let mut next = 0_u32;
    while let Some(position) = stack.pop() {
        let index = usize::try_from(u32::from(position)).unwrap_or(usize::MAX);
        let slot = preorder
            .get_mut(index)
            .expect("known position in the fixture tree");
        assert_eq!(*slot, u32::MAX, "node visited twice");
        *slot = next;
        next += 1;
        stack.extend(
            Element::from((tree, position))
                .children
                .iter()
                .rev()
                .copied(),
        );
    }
    preorder
}

fn bind_sink<'a, F>(facts: &'a mut F, sink: &'a mut ColumnSink) -> F::Fill<'a, ColumnSink>
where
    F: FileFactsServicePort,
{
    F::Fill::from((facts, sink))
}
fn bind<'a, W, F>(factory: &'a F, worker: &'a W) -> F::Session<'a, W>
where
    W: FillersServicePort,
    F: FactsServicePort<W::Instruments>,
{
    F::Session::from((factory, worker))
}

/// Visitor probing `FactSource::named` with an unsupported named relation.
pub(crate) struct UnsupportedNamedVisitor<'a, W> {
    /// Same worker that owns the parsed model.
    pub(super) worker: &'a W,
    /// Named relation to probe.
    pub(crate) unknown: FileRelation,
    /// Raised when `named` returns `Err(WalkError::Unsupported)`.
    pub(crate) unsupported: Flag,
}

impl<W: FillersServicePort<Instruments = QuietKit>> ParsedVisitServicePort<W>
    for UnsupportedNamedVisitor<'_, W>
{
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let policies = ryo_language::connection::concepts::facts::factory::new(
            ryo_language::connection::concepts::filler_writer::factory::new(
                ryo_provider_fixtures::cells(*self.worker.instruments()),
                *self.worker.instruments(),
            ),
            *self.worker.instruments(),
        );
        let bound = bind(&policies, self.worker);
        let mut facts = bound.open(file.model);

        let mut words = Dictionaries::layer(
            &ryo_provider_fixtures::dictionaries(QuietKit),
            &FrozenDictionary::default(),
        );
        let mut sink = ColumnSink::default();
        let relations = [&self.unknown];
        let named_req = NamedRequest {
            relations: &relations,
            words: &mut words,
        };
        let answers = fill_named(&mut facts, named_req, &mut sink);
        if matches!(answers.as_slice(), [Err(WalkError::Unsupported)]) {
            self.unsupported = Flag::Raised;
        }
    }
}
fn fill_named<F>(
    facts: &mut F,
    request: NamedRequest<'_, '_>,
    sink: &mut ColumnSink,
) -> Vec<Result<FileRows, WalkError>>
where
    F: FileFactsServicePort,
{
    F::Named::from((facts, &mut [sink][..])).named(request)
}
