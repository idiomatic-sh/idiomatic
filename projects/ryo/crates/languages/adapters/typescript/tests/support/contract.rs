//! Shared integration-test support for `idiomatic-sh-ryo-typescript`: typed row expectations,
//! in-memory `RowWriter` and `TableFill` sinks, decoding helpers, and quiet measuring kit.
use super::tables_fake::Point;
use super::tables_fake::{self as reading, Cell, DecodeContext};
use super::wiring;
use ryo_language::CellsServicePort;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::{Element, Symbol};
use ryo_provider_fixtures::Collect;

use ryo_language::CatalogServicePort as _;
use ryo_language::ColumnNumber;
use ryo_language::ColumnSet;
use ryo_language::Demand;
use ryo_language::Instruments;
use ryo_language::KindBits;
use ryo_language::MeasurementCount;
use ryo_language::NameText;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::TextCarriage;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::{FactAnswer, FillExtent};

use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::types::FlowRoles;
use ryo_language::project::types::TextRoles;

use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::syntax_tree_factory::interface::SyntaxTreeFactoryServicePort;

use ryo_language::{CellKind, CellWord, FileColumns, FileId, FileSummary, Position, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Measuring kit that records nothing, for tests that do not inspect instrumentation points.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: PointName) {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Builds a `Demand` requesting all `count` columns in positional order.
#[must_use = "constructs a full-column demand for a relation fill"]
pub(crate) fn all_columns(count: usize) -> Demand {
    let cols: Vec<ColumnNumber> = (0..count)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols.into_boxed_slice()))
}

/// Expected answer for one typed relation fixture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Expected {
    /// Relation folder name.
    pub(crate) relation: &'static str,
    /// Independently declared rows and coverage.
    pub(crate) reading: Reading,
}

/// A complete relation observation on the source fixture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Reading {
    /// Decoded cells using the fixture's independent node numbering.
    pub(crate) rows: Vec<Vec<Cell>>,
    /// Tree projections have no fact fill. Provider fills carry their original answer.
    pub(crate) answer: Option<FactAnswer>,
}

impl From<(&'static str, Vec<Vec<Cell>>)> for Expected {
    fn from((relation, rows): (&'static str, Vec<Vec<Cell>>)) -> Self {
        let answer = match relation {
            "syntax_child" | "syntax_tree" | "semantic_child" | "semantic_syntax" => None,
            _ => Some(FactAnswer::Answered(FillExtent::Asked)),
        };
        Self {
            relation,
            reading: Reading { rows, answer },
        }
    }
}

/// Static cell expectation matching build-139 `Want` debug formatting for frozen route digests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Want<'a> {
    /// Absent source location.
    Unlocated,
    /// Node position or hashed node key.
    Node(u32),
    /// Interned symbol text.
    Name(&'a str),
    /// Declared unknown reason name.
    Unknown(&'a str),
    /// File path.
    File(&'a str),
    /// Source span.
    Span(Point, Point),
    /// Signed integer.
    Number(i64),
    /// Boolean flag.
    Flag(bool),
}

impl Cell {
    /// Borrows this decoded cell as a `Want` for build-139-compatible `Debug` formatting.
    #[must_use = "converts a decoded cell into its build-139 Want view"]
    pub(crate) fn as_want(&self) -> Want<'_> {
        match self {
            Self::Unlocated => Want::Unlocated,
            Self::Node(place) => Want::Node(*place),
            Self::Name(text) => Want::Name(text.as_str()),
            Self::Unknown(reason) => Want::Unknown(reason.as_str()),
            Self::File(path) => Want::File(path.as_str()),
            Self::Span(from, to) => Want::Span(*from, *to),
            Self::Number(num) => Want::Number(i64::from(*num)),
            Self::Flag(flag) => Want::Flag(*flag),
        }
    }
}

/// Decodes all collected rows for `relation` from a `Collect` manifest read, using each row's
/// leading `File` column to resolve `Span` coordinates against that file's source bytes.
#[must_use = "decodes collected manifest rows into sorted cells"]
pub(crate) fn decoded_collected_with_bytes(
    collected: &Collect<impl CellsServicePort>,
    symbols: &Symbols,
    files: &[&str],
    file_bytes: &[Vec<u8>],
    shown: &str,
    relation: Relation,
) -> Vec<Vec<Cell>> {
    let kinds = ryo_provider_fixtures::catalog(QuietKit).kinds(relation);
    let mut rows = Vec::new();
    if let Some(raw_rows) = collected.rows().get(&relation) {
        for raw in raw_rows {
            let row_bytes: &[u8] = if kinds.first() == Some(&CellKind::File)
                && let Some(&first_word) = raw.first()
                && let Value::File(file_id) = ryo_provider_fixtures::cells(QuietKit)
                    .decode(CellKind::File, CellWord::from(first_word))
                && file_id != FileId::NO_FILE
                && let Ok(idx) = usize::try_from(u32::from(file_id))
                && let Some(bytes) = file_bytes.get(idx)
            {
                bytes.as_slice()
            } else {
                b""
            };
            let context = DecodeContext {
                symbols: Some(symbols),
                lookup: None,
                bytes: row_bytes,
                files,
                shown,
                unknowns: &[],
            };
            let decoded: Vec<Cell> = kinds
                .iter()
                .zip(raw.iter())
                .map(|(kind, word)| reading::decode_word(*kind, CellWord::from(*word), &context))
                .collect();
            rows.push(decoded);
        }
    }
    rows.sort();
    rows
}

/// Parses `tests/fixtures/unreachable_kinds.tsv`, rejecting malformed lines, empty reasons, or
/// duplicate entries.
pub(crate) fn load_unreachable_kinds(
    fixtures_root: &Path,
) -> Result<BTreeMap<String, String>, String> {
    let path = fixtures_root.join("unreachable_kinds.tsv");
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    let text =
        std::fs::read_to_string(&path).map_err(|err| format!("read {}: {err}", path.display()))?;
    let mut entries = BTreeMap::new();
    for (line_no, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let (Some(kind), Some(reason), None) = (parts.next(), parts.next(), parts.next()) else {
            return Err(format!(
                "malformed line {} in {}: expected `<kind>\\t<reason>`, got `{line}`",
                line_no + 1,
                path.display()
            ));
        };
        if kind.trim().is_empty() || reason.trim().is_empty() {
            return Err(format!(
                "empty kind or reason on line {} in {}",
                line_no + 1,
                path.display()
            ));
        }
        if entries.insert(kind.to_owned(), reason.to_owned()).is_some() {
            return Err(format!("duplicate kind `{kind}` in {}", path.display()));
        }
    }
    Ok(entries)
}

/// Records every spelled kind seen with a present token word in `tree` into `seen_spelled`.
pub(crate) fn record_spelled_kinds(
    tree: &FileColumns,
    words: &[Symbol],
    kinds: &[NameText<'static>],
    seen_spelled: &mut BTreeSet<String>,
) {
    let total = usize::from(FileSummary::from(tree).elements);
    for raw in 0..total {
        let sym = words.get(raw).copied().unwrap_or(Symbol::NO_SYMBOL);
        if sym == Symbol::NO_SYMBOL {
            continue;
        }
        let pos = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
        let kind_idx = usize::from(u16::from(Element::from((tree, pos)).kind));
        if let Some(name) = kinds.get(kind_idx) {
            let _: bool = seen_spelled.insert(<&str>::from(*name).to_owned());
        }
    }
}

/// Verifies that every spelled kind in `linked.as_ref().walk.as_ref().vocabulary().kinds` is either seen in
/// `seen_spelled` or listed in `unreachable`, and that no entry in `unreachable` is stale or non-spelled.
pub(crate) fn verify_spelled_kind_coverage(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    seen_spelled: &BTreeSet<String>,
    unreachable: &BTreeMap<String, String>,
) -> Result<(), String> {
    let walk = linked.as_ref().walk.as_ref();
    let vocabulary = walk.vocabulary();
    let mut all_spelled = BTreeSet::new();
    for (idx, name) in vocabulary.kinds.0.iter().enumerate() {
        let bits = KindBits::from(u16::try_from(idx).unwrap_or(u16::MAX));
        if walk.spells(bits) == TextCarriage::Carries {
            let _: bool = all_spelled.insert(<&str>::from(*name).to_owned());
        }
    }
    for kind in unreachable.keys() {
        if !all_spelled.contains(kind) {
            return Err(format!(
                "unreachable_kinds.tsv lists `{kind}` which is not a spelled kind in vocabulary()"
            ));
        }
        if seen_spelled.contains(kind) {
            return Err(format!(
                "stale entry in unreachable_kinds.tsv: `{kind}` WAS seen with text in fixture walks"
            ));
        }
    }
    let missing: Vec<&str> = all_spelled
        .iter()
        .filter(|kind| !seen_spelled.contains(*kind) && !unreachable.contains_key(*kind))
        .map(String::as_str)
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "spelled kinds missing from fixture walks and unreachable_kinds.tsv: {missing:?}"
        ));
    }
    Ok(())
}

/// Build the provider with the same instrumentation for project dependencies and dictionaries.
pub(crate) fn provider<I>(
    kit: I,
) -> Result<
    LanguageConnection<
        impl NumberedServicePort<Worker: SyntaxTreeFactoryServicePort>,
        impl LinkedServicePort,
    >,
    FixedNamesError,
>
where
    I: Instruments,
{
    let project_kit = kit.clone();
    let dependencies = move || ProjectDependencies {
        files: ryo_language::author::concepts::files::factory::new(project_kit.clone()),
        context: ryo_language::author::concepts::project_context::factory::new(project_kit.clone()),
    };
    let dictionaries = ryo_provider_fixtures::dictionaries(kit.clone());
    let trees = ryo_provider_fixtures::trees(kit.clone());
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(&trees).clone();
    let keys = ryo_language::author::concepts::keys::factory::new(kit.clone());
    let selected =
        ryo_language::factory::new(kit.clone(), dependencies, move |observer: I| TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_provider_fixtures::cells(observer.clone()),
            source: wiring::source(observer.clone()),
            diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                observer.clone(),
                words.clone(),
                ryo_provider_fixtures::cells(observer.clone()),
            ),
            relations: FlowRoles {
                keys: keys.clone(),
                flow_source: wiring::source(observer.clone()),
                decoded: ryo_language::author::concepts::decoded::factory::new(observer.clone()),
                flow_words: ryo_language::author::concepts::flow::factory::new(observer.clone()),
                terms: ryo_provider_fixtures::terms(observer.clone()),
            },
        });
    ryo_typescript::factory::new(
        selected,
        dictionaries,
        ryo_provider_fixtures::cells(kit.clone()),
        ryo_provider_fixtures::catalog(kit.clone()),
        ryo_provider_fixtures::description(kit.clone()),
        &ryo_language::walk::concepts::registrar::factory::new(
            ryo_language::author::concepts::token_words::factory::new(
                wiring::table(kit.clone()),
                kit.clone(),
            ),
            trees,
            kit,
        ),
    )
}

ryo_replay::provider_fixture!(provider);
