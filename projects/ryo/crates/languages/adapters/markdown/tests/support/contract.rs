//! Shared integration-test support for `idiomatic-sh-ryo-markdown`: typed row expectations,
//! decoding helpers, spelled-kind coverage checks, and quiet measuring kit.
use super::tables_fake::ColumnSink;
use super::wiring;
use ryo_language::CellKind;
use ryo_language::CellWord;
use ryo_language::CellsServicePort as _;
use ryo_language::ColumnNumber;
use ryo_language::ColumnSet;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::KindBits;
use ryo_language::MeasurementCount;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::TermsServicePort as _;
use ryo_language::TextBytes;
use ryo_language::TextCarriage;
use ryo_language::TextId;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::UnknownName;
use ryo_language::Value;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::{ByteSpan, Relation};

use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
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

/// One-based line and column coordinate matching build-139 `Want` debug formatting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Point {
    /// One-based line number.
    pub(crate) line: u32,
    /// One-based column number.
    pub(crate) column: u32,
}

/// Decoded cell value for exact fixture and frozen-route comparisons.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Cell {
    /// Absent source location.
    Unlocated,
    /// Node position (or canonical hashed node id in frozen route digests).
    Node(u32),
    /// Interned symbol text.
    Name(String),
    /// Declared unknown reason name.
    Unknown(String),
    /// File path.
    File(String),
    /// Source span `(start, end)`.
    Span(Point, Point),
    /// Signed integer.
    Number(Integer),
    /// Boolean flag.
    Flag(bool),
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
}

impl Text {
    /// Converts into a `Cell`.
    #[must_use = "converts expected text into a Cell"]
    pub(crate) fn cell(self) -> Cell {
        match self {
            Self::Written(text) => Cell::Name(text.to_owned()),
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

/// Expected decoded rows for one relation fixture.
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

/// Trait converting one typed expected row into a `Vec<Cell>`.
pub(crate) trait ExpectedRow {
    /// Relation folder name.
    const FOLDER: &'static str;

    /// Expected coverage for this relation, independent of the provider's fill result.
    fn expected_answer() -> Option<FactAnswer>;

    /// Converts this expected row into cells.
    fn cells(&self) -> Vec<Cell>;
}

/// Converts a slice of expected rows into an `Expected` value.
#[must_use = "converts expected rows into decoded cells"]
pub(crate) fn expected_rows<Row>(rows: &[Row]) -> Expected
where
    Row: ExpectedRow,
{
    let mut out: Vec<Vec<Cell>> = rows.iter().map(ExpectedRow::cells).collect();
    out.sort();
    let answer = Row::expected_answer();
    Expected {
        relation: Row::FOLDER,
        reading: Reading { rows: out, answer },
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

/// Defines typed `*ExpectedRow` structs matching `tests/fixtures/relations/*/expected.rs`.
macro_rules! define_expected_rows {
    (
        $(
            $name:ident ($folder:literal, $relation:ident, $answer:expr) {
                $( $field:ident : $kind:ident ),+ $(,)?
            }
        )*
    ) => {
        $(
            /// Typed expected row struct for relation fixtures.
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            pub(crate) struct $name {
                $(
                    /// Column value.
                    pub(crate) $field: expected_field_ty!($kind),
                )+
            }

            impl ExpectedRow for $name {
                const FOLDER: &'static str = $folder;

                fn expected_answer() -> Option<FactAnswer> {
                    $answer
                }

                fn cells(&self) -> Vec<Cell> {
                    vec![ $( expected_cell!($kind, self.$field) ),+ ]
                }
            }
        )*

        /// Check coverage independently even when a replay returns the correct rows.
        pub(crate) fn matches_answer(relation: Relation, answer: Option<&FactAnswer>) -> bool {
            match relation {
                $( Relation::$relation => $name::expected_answer().as_ref() == answer, )*
                _ => false,
            }
        }
    };
}

/// A complete fill must have answered exactly the requested columns.
const COMPLETE: Option<FactAnswer> = Some(FactAnswer::Answered(FillExtent::Asked));

define_expected_rows! {
    CommentExpectedRow("comment", Comment, COMPLETE) { id: Node, text: Symbol, file: File, span: Span, doc: Flag }
    DefinesExpectedRow("defines", Defines, COMPLETE) { id: Node, kind: Symbol, refinement: Symbol, name: Symbol, owner: Node, file: File, span: Span }
    ProseExpectedRow("prose", Prose, COMPLETE) { id: Node, owner: Node, text: Symbol, file: File, span: Span }
    ReferenceExpectedRow("reference", Reference, COMPLETE) { occurrence: Node, owner: Node, target: Symbol, file: File, span: Span }
    ScopeExpectedRow("scope", Scope, COMPLETE) { parent: Node, child: Node, file: File, span: Span }
    SemanticChildExpectedRow("semantic_child", SemanticChild, None) { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    SemanticSyntaxExpectedRow("semantic_syntax", SemanticSyntax, None) { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
    SourceLocationExpectedRow("source_location", SourceLocation, COMPLETE) {
        id: Node, file: File, span: Span, start_line: Number, end_line: Number,
        start_byte: Number, end_byte: Number, start_column: Number, end_column: Number
    }
    StringLiteralExpectedRow("string_literal", StringLiteral, COMPLETE) { occurrence: Node, owner: Node, value: Symbol, file: File, span: Span, import: Flag }
    SyntaxChildExpectedRow("syntax_child", SyntaxChild, None) { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    SyntaxErrorExpectedRow("syntax_error", SyntaxError, COMPLETE) { id: Node, message: Symbol, phase: Symbol, impact: Symbol, code: Symbol, file: File, span: Span }
    SyntaxTreeExpectedRow("syntax_tree", SyntaxTree, None) { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
}

/// Converts a byte offset into one-based `(line, column)`.
#[must_use = "converts a byte offset to its one-based line and column"]
pub(crate) fn offset_to_point(bytes: &[u8], offset: Offset) -> Point {
    let target = usize::try_from(u32::from(offset))
        .unwrap_or(bytes.len())
        .min(bytes.len());
    let mut line = 1_u32;
    let mut line_start = 0_usize;
    let mut idx = 0_usize;
    while idx < target {
        if bytes.get(idx) == Some(&b'\n') {
            line = line.saturating_add(1);
            line_start = idx + 1;
        }
        idx += 1;
    }
    let column =
        u32::try_from(target.saturating_sub(line_start).saturating_add(1)).unwrap_or(u32::MAX);
    Point { line, column }
}

/// Dictionary and source evidence used to decode a row.
struct DecodeContext<'a> {
    /// Frozen dictionary snapshot.
    lookup: &'a Dictionary,
    /// Source bytes for span decoding.
    bytes: &'a [u8],
    /// Display path for single-file reads.
    shown: &'a str,
    /// Declared unknown reasons.
    unknowns: &'a [UnknownName],
}

/// Dictionary and source evidence used to decode a row.
fn decode_symbol(symbol: Symbol, context: &DecodeContext<'_>) -> Cell {
    if symbol == Symbol::NO_SYMBOL {
        return Cell::Name(String::new());
    }
    if let Some(term) = ryo_provider_fixtures::terms(QuietKit)
        .declared_terms()
        .find(|each| each.symbol == symbol)
    {
        return Cell::Name(<&str>::from(term.text).to_owned());
    }
    for item in context.unknowns {
        if ryo_provider_fixtures::terms(QuietKit).unknown_symbol(item.reason) == symbol {
            return Cell::Unknown(<&str>::from(item.text).to_owned());
        }
    }
    let raw = <&[u8]>::from(TextBytes::from(
        &context.lookup[TextId::from(u32::from(symbol))],
    ));
    Cell::Name(String::from_utf8_lossy(raw).into_owned())
}

/// Decodes one `CellWord` of `kind` using `context`.
fn decode_word(kind: CellKind, word: CellWord, context: &DecodeContext<'_>) -> Cell {
    match ryo_provider_fixtures::cells(QuietKit).decode(kind, word) {
        Value::Node(node_id) => Cell::Node(u32::from(
            ryo_provider_fixtures::cells(QuietKit).node_position(node_id),
        )),
        Value::Symbol(symbol) => decode_symbol(symbol, context),
        Value::Name(_) => Cell::Name(String::new()),
        Value::File(file_id) => {
            if file_id == FileId::NO_FILE {
                Cell::File(String::new())
            } else {
                Cell::File(context.shown.to_owned())
            }
        }
        Value::Span(span_val) => {
            if span_val == ByteSpan::NO_SPAN {
                Cell::Unlocated
            } else {
                Cell::Span(
                    offset_to_point(context.bytes, span_val.start),
                    offset_to_point(context.bytes, span_val.end),
                )
            }
        }
        Value::Number(number_val) => Cell::Number(number_val),
        Value::Flag(flag_val) => Cell::Flag(flag_val == Flag::Raised),
    }
}

/// Decodes columns pushed to `ColumnSink` into sorted rows of `Cell`.
#[must_use = "decodes columnar cells into sorted rows"]
pub(crate) fn decode_columns(
    sink: &ColumnSink,
    kinds: &[CellKind],
    lookup: &Dictionary,
    text: &[u8],
    shown: &str,
    unknowns: &[UnknownName],
) -> Vec<Vec<Cell>> {
    if sink.columns.is_empty() {
        return Vec::new();
    }
    assert_eq!(sink.columns.len(), kinds.len(), "catalog column count");
    let context = DecodeContext {
        lookup,
        bytes: text,
        shown,
        unknowns,
    };
    let row_count = sink.columns.first().map_or(0, Vec::len);
    assert!(
        sink.columns.iter().all(|column| column.len() == row_count),
        "ragged catalog columns"
    );
    let mut rows = Vec::with_capacity(row_count);
    for row_idx in 0..row_count {
        let mut row = Vec::with_capacity(kinds.len());
        for (col_idx, kind) in kinds.iter().enumerate() {
            if let Some(word) = sink.columns.get(col_idx).and_then(|col| col.get(row_idx)) {
                row.push(decode_word(*kind, *word, &context));
            }
        }
        rows.push(row);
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
    seen_spelled: &mut BTreeSet<u16>,
) {
    let total = usize::from(FileSummary::from(tree).elements);
    for raw in 0..total {
        let sym = words.get(raw).copied().unwrap_or(Symbol::NO_SYMBOL);
        if sym == Symbol::NO_SYMBOL {
            continue;
        }
        let pos = Position::from(u32::try_from(raw).unwrap_or(u32::MAX));
        let kind = u16::from(Element::from((tree, pos)).kind);
        assert!(usize::from(kind) < kinds.len(), "kind outside vocabulary");
        let _: bool = seen_spelled.insert(kind);
    }
}

/// Verifies that every spelled kind in `linked.as_ref().walk.as_ref().vocabulary().kinds` is either seen in
/// `seen_spelled` or listed in `unreachable`, and that no entry in `unreachable` is stale or non-spelled.
pub(crate) fn verify_spelled_kind_coverage(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    seen_spelled: &BTreeSet<u16>,
    unreachable: &BTreeMap<String, String>,
) -> Result<(), String> {
    let walk = linked.as_ref().walk.as_ref();
    let vocabulary = walk.vocabulary();
    let mut all_spelled = BTreeSet::new();
    let mut missing = Vec::new();
    for (idx, name_text) in vocabulary.kinds.0.iter().enumerate() {
        let bits = KindBits::from(u16::try_from(idx).unwrap_or(u16::MAX));
        if walk.spells(bits) == TextCarriage::Carries {
            let name = <&str>::from(*name_text);
            let _: bool = all_spelled.insert(name);
            let seen = seen_spelled.contains(&u16::from(bits));
            let exempt = unreachable.contains_key(name);
            if seen && exempt {
                return Err(format!("stale unreachable_kinds.tsv entry: {name}"));
            }
            if !seen && !exempt {
                missing.push(name);
            }
        }
    }
    for kind in unreachable.keys() {
        if !all_spelled.contains(kind.as_str()) {
            return Err(format!(
                "unreachable_kinds.tsv lists `{kind}` which is not a spelled kind in vocabulary()"
            ));
        }
    }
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
            relations: ryo_language::author::concepts::targets::factory::new(observer.clone()),
        });
    ryo_markdown::factory::new(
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
