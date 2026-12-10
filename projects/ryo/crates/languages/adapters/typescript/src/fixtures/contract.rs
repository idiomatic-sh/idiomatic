//! Local test-support contract types owned by the TypeScript language provider.

use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, CellWord, ColumnNumber, ColumnSet, Demand, Dictionary,
    FactAnswer, FieldRequest, FileId, FilePath, FileProject, FileTree, FillItem, Instruments,
    KindBits, LanguageConnection, LanguageNaming, MeasurementCount, NoteRequest, ObservedEntries,
    ObservedEntryState, OutcomeName, PointName, ProjectSearchScope, RelationNeeds, RelationsItem,
    SourcePath, Symbols, TableFill, VisitRequest, WalkError, WalkRequest,
};
use std::path::Path;

/// Quiet `Instruments` implementation for unit tests.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Empty `FileProject` implementation for unit tests without project entries.
#[derive(Clone, Debug, Default)]
pub(crate) struct EmptyProject {
    /// Undeclared search scope retained so `search_scope` can return a reference.
    scope: ProjectSearchScope,
}

impl FileProject for EmptyProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Missing
    }

    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

/// Text showing a single syntax kind in fixture verification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SampleText(pub(crate) &'static str);

/// Reason why a syntax kind or column is unread in fixture verification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Why(pub(crate) &'static str);

/// Name of a syntax kind in fixture verification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KindName(pub(crate) Box<str>);

/// How a syntax kind is demonstrated or marked unreachable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sample {
    /// Shown by a small valid TypeScript snippet producing a node.
    Node(SampleText),
    /// Shown by a small valid TypeScript snippet producing a token.
    Token(SampleText),
    /// Cannot be produced or is not read; cites why.
    Unread(Why),
}

/// One kind paired with its bits and how it is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KindSample {
    /// Kind name.
    pub(crate) kind: KindName,
    /// Kind bits.
    pub(crate) bits: KindBits,
    /// Sample or unreachable reason.
    pub(crate) sample: Sample,
}

/// Placeholder for expected relation rows in local unit-test fixture wiring.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Expected;

/// Placeholder for expected manifest rows in local unit-test fixture wiring.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ManifestExpected;

/// Placeholder for unfilled column reasons in local unit-test fixture wiring.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Unfilled;

/// Bundle of fixtures assembled for local unit-test checks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Fixtures {
    /// Demonstrated kinds.
    pub(crate) kinds: Vec<KindSample>,
    /// Expected relation entries.
    pub(crate) relations: Vec<Expected>,
    /// Expected manifest entries.
    pub(crate) manifests: Vec<ManifestExpected>,
    /// Unfilled column reasons.
    pub(crate) unfilled: Vec<Unfilled>,
}

/// Lends a string slice as a `ByteSlice` without allocating.
#[must_use = "caller passes the borrowed bytes into a walk request"]
pub(crate) fn bytes_of(text: &str) -> ByteSlice<'_> {
    ByteSlice::from(text.as_bytes())
}

/// Column-buffered `TableFill` sink with spare-vector reuse for unit tests.
#[derive(Debug, Default)]
pub(crate) struct ColumnSink {
    /// Completed column buffers in declaration order.
    pub(crate) columns: Vec<Vec<CellWord>>,
    /// Recycled spare buffers handed back to `take` on subsequent fills.
    pub(crate) spare: Vec<Vec<CellWord>>,
}

impl TableFill for ColumnSink {
    fn take(&mut self) -> Vec<CellWord> {
        self.spare.pop().unwrap_or_default()
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        self.columns.push(cells);
    }
}

/// Summary of rows and columns produced by reading one sample through a `FillItem`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Reading {
    /// Number of rows written for the item's relation.
    pub(crate) rows: usize,
    /// Number of columns written for the item's relation.
    pub(crate) columns: usize,
}

/// Walks `source` as `path` through `language` and fills `Item`'s relation into a column sink.
///
/// # Errors
///
/// Returns `WalkError` if walking `source` fails.
pub(crate) fn reading<Item>(
    language: &LanguageConnection,
    path: SourcePath<'_>,
    source: SampleText,
) -> Result<Reading, WalkError>
where
    Item: FillItem,
    ryo_language::CatalogMembership: From<[Item::Relation; 0]>,
{
    let walk = language.walk();
    let mut reader = walk.open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let project = EmptyProject::default();
    let relation = <Item::Relation as RelationsItem>::relation();
    let width = CatalogService.kinds(relation).len();
    let cols: Box<[ColumnNumber]> = (0..width)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    let demand = Demand::Columns(ColumnSet(cols));
    let needs = [relation];
    let request = VisitRequest {
        request: WalkRequest {
            path,
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.0.as_bytes()),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Wanted,
        },
        needs: RelationNeeds(&needs),
        named: &[],
        project: &project,
    };
    let mut summary = Reading::default();
    reader.visit(request, &mut tree, &mut symbols, &mut |file, _symbols| {
        let mut sink = ColumnSink::default();
        let words: &mut Dictionary = file.fact_words;
        let answer = file.facts.fill(relation, &demand, words, &mut sink);
        assert!(
            !matches!(answer, FactAnswer::Refused(_)),
            "item relation {relation:?} refused sample: {answer:?}"
        );
        summary.columns = sink.columns.len();
        summary.rows = sink.columns.first().map_or(0_usize, Vec::len);
    })?;
    Ok(summary)
}

/// Checks that `Item`'s relation is answered by `crate::linked(QuietKit)`.
pub(crate) fn check_item<Item>()
where
    Item: FillItem,
    ryo_language::CatalogMembership: From<[Item::Relation; 0]>,
{
    let relation = <Item::Relation as RelationsItem>::relation();
    let language = match crate::linked(QuietKit) {
        Ok(linked) => linked,
        Err(error) => panic!("typescript language links cleanly for item check: {error}"),
    };
    assert_eq!(
        language.walk().coverage(relation),
        ryo_language::Coverage::Answers,
        "item relation {relation:?} must be answered by typescript walk",
    );
}
