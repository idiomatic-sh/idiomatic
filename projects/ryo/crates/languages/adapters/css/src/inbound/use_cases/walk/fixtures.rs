//! Unit test helpers for the `walk` use case.

use crate::fixtures::contract::ColumnSink;
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase as _};
use ryo_language::{
    ByteSlice, ColumnNumber, ColumnSet, Count, Demand, FactAnswer, FactSource as _, FieldRequest,
    FileId, FrozenDictionary, Relation, SourcePath, WalkError, WalkRequest,
};

/// Result of running one walk and filling one relation.
#[derive(Debug)]
pub(crate) struct FillSummary {
    /// Fixture node numbers by tree storage position.
    pub(crate) preorder: Vec<u32>,
    /// Columns in catalog order, before decoding.
    pub(crate) sink: ColumnSink,
    /// Dictionary containing the symbols written during this fill.
    pub(crate) lookup: ryo_language::Dictionary,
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

impl<I: ryo_language::Instruments, W: ryo_language::Fillers<Instruments = I>>
    ryo_language::ParsedVisitServicePort<W> for CaptureFill<'_, W, I>
{
    fn visit<'file>(&mut self, file: ryo_language::ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::testing::dictionaries::factory::new(self.storage.clone()),
            &FrozenDictionary::default(),
        );
        let mut sink = ColumnSink::default();
        let answer = facts.fill(self.relation, &self.demand, &mut words, &mut sink);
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
        source: ByteSlice<'_>,
        relation: Relation,
        demand: Demand,
    ) -> Result<FillSummary, WalkError> {
        let walk = self.walk;
        let mut tree = ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
            self.storage.clone(),
        ));
        let builder = ryo_language::TreeRead::writer(&mut tree, W::KIND_COUNT);
        let mut scratch = W::Scratch::default();
        let mut capture = CaptureFill {
            worker: walk,
            storage: self.storage.clone(),
            relation,
            demand,
            summary: None,
        };
        ryo_language::walk::factory::new(walk, &mut *builder, &mut scratch, &mut capture).walk(
            WalkRequest {
                path,
                file: FileId::from(0_u32),
                source,
                fields: FieldRequest::Wanted,
            },
        )?;
        Ok(capture.summary.unwrap_or(FillSummary {
            answer: FactAnswer::Refused(ryo_language::AbsenceCause::NotYetRead),
            row_count: 0,
            sink: ColumnSink::default(),
            preorder: Vec::new(),
            lookup: ryo_language::Dictionaries::layer(
                &ryo_language::testing::dictionaries::factory::new(self.storage),
                &FrozenDictionary::default(),
            ),
        }))
    }
}

/// The typed references number nodes and tokens together in depth-first source order.
fn fixture_nodes(tree: &ryo_language::FileColumns) -> Vec<u32> {
    let mut preorder = vec![u32::MAX; usize::from(ryo_language::FileSummary::from(tree).elements)];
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
        stack.extend(
            ryo_language::Element::from((tree, position))
                .children
                .iter()
                .rev()
                .copied(),
        );
    }
    preorder
}
