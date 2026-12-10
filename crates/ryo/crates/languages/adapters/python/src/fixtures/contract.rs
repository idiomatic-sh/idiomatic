//! Local test-support contract types owned by the Python language provider.

use ryo_language::{
    ByteSlice, FilePath, FileProject, Instruments, KindBits, LanguageConnection, MeasurementCount,
    ObservedEntries, ObservedEntryState, OutcomeName, PointName, ProjectSearchScope,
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

/// Reason why a syntax kind is unread in fixture verification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Why(pub(crate) &'static str);

/// Name of a syntax kind in fixture verification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KindName(pub(crate) Box<str>);

/// How a syntax kind is demonstrated or marked unreachable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sample {
    /// Shown by a small valid Python snippet producing a node.
    Node(SampleText),
    /// Shown by a small valid Python snippet producing a token.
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

/// Placeholder for expected rows in local fixture wiring.
#[derive(Clone, Debug, Default)]
pub(crate) struct Expected;

/// Placeholder for expected manifest rows in local fixture wiring.
#[derive(Clone, Debug, Default)]
pub(crate) struct ManifestExpected;

/// Placeholder for unfilled column reasons in local fixture wiring.
#[derive(Clone, Debug, Default)]
pub(crate) struct Unfilled;

/// Configured Python connection produced by fixture target selection.
pub(crate) struct ConfiguredFixture {
    /// Linked Python language connection under the selected parser settings.
    pub(crate) language: LanguageConnection,
}

/// Outcome of inspecting a fixture source for `# parse_options`.
pub(crate) enum SelectedFixture {
    /// No target-version option was declared; retain the caller's default.
    Inherit,
    /// Explicit target-version option was declared and linked.
    Configured(ConfiguredFixture),
}

/// Fixture bundle gathered by `crate::fixtures::expected`.
#[derive(Default)]
pub(crate) struct Fixtures {
    /// Every syntax kind and how it is shown.
    pub(crate) kinds: Vec<KindSample>,
    /// Expected tree-relation rows.
    pub(crate) relations: Vec<Expected>,
    /// Expected manifest-relation rows.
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
    pub(crate) columns: Vec<Vec<ryo_language::CellWord>>,
    /// Recycled spare buffers handed back to `take` on subsequent fills.
    pub(crate) spare: Vec<Vec<ryo_language::CellWord>>,
    /// Number of `take` calls since creation or the last recycle.
    pub(crate) takes: usize,
    /// Number of `column` calls since creation or the last recycle.
    pub(crate) puts: usize,
}

impl ColumnSink {
    /// Reclaims filled column vectors into `spare` with capacity preserved for the next fill.
    pub(crate) fn recycle(&mut self) {
        self.takes = 0_usize;
        self.puts = 0_usize;
        while let Some(mut column) = self.columns.pop() {
            column.clear();
            self.spare.push(column);
        }
    }
}

impl ryo_language::TableFill for ColumnSink {
    fn take(&mut self) -> Vec<ryo_language::CellWord> {
        self.takes = self.takes.saturating_add(1_usize);
        self.spare.pop().unwrap_or_default()
    }

    fn column(&mut self, cells: Vec<ryo_language::CellWord>) {
        self.puts = self.puts.saturating_add(1_usize);
        self.columns.push(cells);
    }
}

/// Summary of rows and partial causes produced by reading one sample through a `FillItem`.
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
    path: ryo_language::SourcePath<'_>,
    source: SampleText,
) -> Result<Reading, ryo_language::WalkError>
where
    Item: ryo_language::FillItem,
    ryo_language::CatalogMembership: From<[Item::Relation; 0]>,
{
    use ryo_language::Catalog as _;
    let walk = language.walk();
    let mut reader = walk.open();
    let mut tree = ryo_language::FileTree::default();
    let mut symbols = ryo_language::Symbols::default();
    let project = EmptyProject::default();
    let relation = <Item::Relation as ryo_language::RelationsItem>::relation();
    let width = ryo_language::CatalogService.kinds(relation).len();
    let cols: Box<[ryo_language::ColumnNumber]> = (0..width)
        .map(|idx| ryo_language::ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    let demand = ryo_language::Demand::Columns(ryo_language::ColumnSet(cols));
    let needs = [relation];
    let request = ryo_language::VisitRequest {
        request: ryo_language::WalkRequest {
            path,
            file: ryo_language::FileId::from(0_u32),
            source: ByteSlice::from(source.0.as_bytes()),
            naming: ryo_language::LanguageNaming::Detected,
            notes: ryo_language::NoteRequest::Unwanted,
            fields: ryo_language::FieldRequest::Wanted,
        },
        needs: ryo_language::RelationNeeds(&needs),
        named: &[],
        project: &project,
    };
    let mut summary = Reading::default();
    reader.visit(request, &mut tree, &mut symbols, &mut |file, _symbols| {
        let mut sink = ColumnSink::default();
        let answer = file
            .facts
            .fill(relation, &demand, file.fact_words, &mut sink);
        assert!(
            !matches!(answer, ryo_language::FactAnswer::Refused(_)),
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
    Item: ryo_language::FillItem,
    ryo_language::CatalogMembership: From<[Item::Relation; 0]>,
{
    let relation = <Item::Relation as ryo_language::RelationsItem>::relation();
    let language = match crate::linked(QuietKit) {
        Ok(linked) => linked,
        Err(error) => panic!("python language links cleanly for item check: {error}"),
    };
    assert_eq!(
        language.walk().coverage(relation),
        ryo_language::Coverage::Answers,
        "item relation {relation:?} must be answered by python walk",
    );
}
