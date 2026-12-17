//! Shared integration-test support for `idiomatic-sh-ryo-go`: typed row expectations,
//! in-memory `Rows` and `TableFill` sinks, decoding helpers, and quiet measuring kit.

use super::observe::{Cell, DecodeContext, Point, QuietKit};
use super::wiring;
use ryo_language::CatalogServicePort as _;
use ryo_language::ColumnNumber;
use ryo_language::ColumnSet;
use ryo_language::Demand;
use ryo_language::Instruments;
use ryo_language::KindBits;
use ryo_language::NameText;
use ryo_language::Relation;
use ryo_language::TextCarriage;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::{
    CellKind, CellWord, CellsServicePort, FileId, Integer, Position, Symbol, Value,
};
use ryo_language::{Element, FileColumns, FileSummary};
use ryo_provider_fixtures::Collect;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
/// Builds a `Demand` requesting all `count` columns in positional order.
#[must_use = "constructs a full-column demand for a relation fill"]
pub(crate) fn all_columns(count: usize) -> Demand {
    let cols: Vec<ColumnNumber> = (0..count)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols.into_boxed_slice()))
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

/// Symbol text expectation used by `tests/fixtures/relations/*/expected.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Text {
    /// Literal symbol text.
    Written(&'static str),
    /// Declared unknown reason name.
    Unknown(&'static str),
}

impl Text {
    /// Converts into a `Cell`.
    #[must_use = "converts expected text into a Cell"]
    pub(crate) fn cell(self) -> Cell {
        match self {
            Self::Written(text) => Cell::Name(text.to_owned()),
            Self::Unknown(reason) => Cell::Unknown(reason.to_owned()),
        }
    }
}

/// File path expectation used by `tests/fixtures/relations/*/expected.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileName(pub(crate) &'static str);

/// Span expectation used by `tests/fixtures/relations/*/expected.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stretch {
    /// Whether located.
    pub(crate) located: bool,
    /// Start coordinate.
    pub(crate) from: Point,
    /// End coordinate.
    pub(crate) to: Point,
}

/// Signed integer expectation used by `tests/fixtures/relations/*/expected.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Count(pub(crate) i64);

/// Node position constructor for fixture `expected.rs` files.
#[must_use = "constructs an expected node position"]
pub(crate) const fn node(place: u32) -> Position {
    Position(place)
}

/// Symbol text constructor for fixture `expected.rs` files.
#[must_use = "constructs an expected symbol text"]
pub(crate) const fn name(text: &'static str) -> Text {
    Text::Written(text)
}

/// Unknown reason constructor for fixture `expected.rs` files.
#[must_use = "constructs an expected unknown reason"]
pub(crate) const fn unknown(reason: &'static str) -> Text {
    Text::Unknown(reason)
}

/// File path constructor for fixture `expected.rs` files.
#[must_use = "constructs an expected file path"]
pub(crate) const fn file(path: &'static str) -> FileName {
    FileName(path)
}

/// Span constructor for fixture `expected.rs` files.
#[must_use = "constructs an expected source span"]
pub(crate) const fn span(from: (u32, u32), to: (u32, u32)) -> Stretch {
    Stretch {
        located: true,
        from: Point {
            line: from.0,
            column: from.1,
        },
        to: Point {
            line: to.0,
            column: to.1,
        },
    }
}

/// Integer constructor for fixture `expected.rs` files.
#[must_use = "constructs an expected signed integer"]
pub(crate) const fn number(value: i64) -> Count {
    Count(value)
}

impl From<Stretch> for Cell {
    fn from(stretch: Stretch) -> Self {
        if stretch.located {
            Self::Span(stretch.from, stretch.to)
        } else {
            Self::Unlocated
        }
    }
}

/// Reading decoded rows for one relation fixture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Expected {
    /// Relation folder name.
    pub(crate) relation: &'static str,
    /// The decoded answer checked by both runners.
    pub(crate) reading: Reading,
}
/// Decoded rows sorted for comparison with fixture answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Reading {
    /// Expected rows in decoded `Cell` form.
    pub(crate) rows: Vec<Vec<Cell>>,
}

/// Trait converting one typed expected row into a `Vec<Cell>`.
pub(crate) trait ExpectedRow {
    /// Relation folder name.
    const FOLDER: &'static str;

    /// Converts this expected row into cells.
    fn cells(&self) -> Vec<Cell>;
}

/// Converts a slice of expected rows into an `Reading` value.
#[must_use = "converts expected rows into decoded cells"]
pub(crate) fn expected_rows<Row>(rows: &[Row]) -> Expected
where
    Row: ExpectedRow,
{
    let mut out: Vec<Vec<Cell>> = rows.iter().map(ExpectedRow::cells).collect();
    out.sort();
    Expected {
        relation: Row::FOLDER,
        reading: Reading { rows: out },
    }
}

/// Field type for one column kind in an `*ExpectedRow` struct.
macro_rules! expected_field_ty {
    (Node) => {
        Position
    };
    (Number) => {
        Count
    };
    (Symbol) => {
        Text
    };
    (File) => {
        FileName
    };
    (Span) => {
        Stretch
    };
    (Flag) => {
        bool
    };
}

/// Cell conversion for one column kind in an `*ExpectedRow` struct.
macro_rules! expected_cell {
    (Node, $value:expr) => {
        Cell::Node(u32::from($value))
    };
    (Number, $value:expr) => {
        Cell::Number(Integer::from($value.0))
    };
    (Symbol, $value:expr) => {
        $value.cell()
    };
    (File, $value:expr) => {
        Cell::File($value.0.to_owned())
    };
    (Span, $value:expr) => {
        Cell::from($value)
    };
    (Flag, $value:expr) => {
        Cell::Flag($value)
    };
}

/// Generates `*ExpectedRow` structs and `ExpectedRow` impls for Go relation fixtures.
macro_rules! define_expected_rows {
    (
        $(
            $name:ident ($folder:literal) {
                $( $field:ident : $kind:ident ),+ $(,)?
            }
        )*
    ) => {
        $(
            /// Typed expected row for this relation fixture.
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            pub(crate) struct $name {
                $(
                    /// Column value.
                    pub(crate) $field: expected_field_ty!($kind),
                )+
            }

            impl ExpectedRow for $name {
                const FOLDER: &'static str = $folder;

                fn cells(&self) -> Vec<Cell> {
                    vec![ $( expected_cell!($kind, self.$field) ),+ ]
                }
            }
        )*
    };
}

define_expected_rows! {
    AnnotatesExpectedRow("annotates") { occurrence: Node, owner: Node, annotation: Symbol, file: File, span: Span }
    AssignsExpectedRow("assigns") { occurrence: Node, binding: Node, value: Node, owner: Node, file: File, span: Span }
    CallArgumentExpectedRow("call_argument") { call: Node, position: Number, expression: Node, passes: Symbol, file: File, span: Span }
    CommentExpectedRow("comment") { id: Node, text: Symbol, file: File, span: Span, doc: Flag }
    DefinesExpectedRow("defines") { id: Node, kind: Symbol, refinement: Symbol, name: Symbol, owner: Node, file: File, span: Span }
    DirectiveExpectedRow("directive") { file: File, span: Span, kind: Symbol, text: Symbol }
    EntryExpectedRow("entry") {
        decoded: Symbol, key: Symbol, kind: Symbol, occurrence: Node, ordinal: Number, owner: Node,
        file: File, span: Span, text: Symbol, boolean: Flag, integer: Number, float: Symbol,
        datetime: Symbol, radix: Number
    }
    FunctionExpectedRow("function") { id: Node, name: Symbol, file: File, span: Span }
    InheritsExpectedRow("inherits") { occurrence: Node, declaration: Node, target: Symbol, file: File, span: Span }
    MappingExpectedRow("mapping") { id: Node, kind: Symbol, ordinal: Number, owner: Node, file: File }
    ParameterExpectedRow("parameter") { id: Node, kind: Symbol, refinement: Symbol, name: Symbol, ordinal: Number, owner: Node, file: File, span: Span }
    ReferenceExpectedRow("reference") { occurrence: Node, owner: Node, target: Symbol, file: File, span: Span }
    ResolvesExpectedRow("resolves") { occurrence: Node, owner: Node, name: Symbol, definition: Node, file: File, span: Span }
    ScopeExpectedRow("scope") { parent: Node, child: Node, file: File, span: Span }
    SemanticChildExpectedRow("semantic_child") { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    SemanticSyntaxExpectedRow("semantic_syntax") { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
    SourceLocationExpectedRow("source_location") {
        id: Node, file: File, span: Span, start_line: Number, end_line: Number,
        start_byte: Number, end_byte: Number, start_column: Number, end_column: Number
    }
    StaticCallExpectedRow("static_call") { occurrence: Node, owner: Node, target: Symbol, file: File, span: Span }
    StaticImportExpectedRow("static_import") { occurrence: Node, owner: Node, binding: Symbol, target: Symbol, file: File, span: Span }
    StringLiteralExpectedRow("string_literal") { occurrence: Node, owner: Node, value: Symbol, file: File, span: Span, import: Flag }
    SyntaxChildExpectedRow("syntax_child") { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    SyntaxErrorExpectedRow("syntax_error") { id: Node, message: Symbol, phase: Symbol, impact: Symbol, code: Symbol, file: File, span: Span }
    SyntaxTreeExpectedRow("syntax_tree") { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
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
                .map(|(kind, word)| {
                    super::observe::decode_word(*kind, CellWord::from(*word), &context)
                })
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

/// Build the provider with the same instrumentation for files and dictionaries.
pub(crate) fn provider<I>(
    kit: I,
) -> Result<LanguageConnection<impl NumberedServicePort, impl LinkedServicePort>, FixedNamesError>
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
            relations: ryo_provider_fixtures::terms(observer.clone()),
        });
    ryo_go::factory::new(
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
