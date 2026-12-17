//! Shared integration-test support for `idiomatic-sh-ryo-toml`: typed row expectations,
//! in-memory `TableFill` decoding helpers, spelled kind coverage, and quiet measuring kit.
use super::tables_fake::ColumnSink;
use super::wiring;
use ryo_language::ByteSpan;
use ryo_language::CatalogServicePort as _;
use ryo_language::CellKind;
use ryo_language::CellWord;
use ryo_language::CellsServicePort;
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
use ryo_language::Relation;
use ryo_language::Symbol;
use ryo_language::TermsServicePort;
use ryo_language::TextBytes;
use ryo_language::TextCarriage;
use ryo_language::TextId;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::UnknownName;
use ryo_language::Value;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use std::collections::BTreeSet;

/// Measuring kit that records nothing, for tests that do not inspect instrumentation points.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: PointName) {}

    fn leave(&self, (): Self::Start, _counts: &[MeasurementCount]) {}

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
    EntryExpectedRow("entry", Entry, COMPLETE) {
        decoded: Symbol, key: Symbol, kind: Symbol, occurrence: Node, ordinal: Number, owner: Node,
        file: File, span: Span, text: Symbol, boolean: Flag, integer: Number, float: Symbol,
        datetime: Symbol, radix: Number
    }
    MappingExpectedRow("mapping", Mapping, COMPLETE) { id: Node, kind: Symbol, ordinal: Number, owner: Node, file: File }
    SemanticChildExpectedRow("semantic_child", SemanticChild, None) { parent: Node, child: Node, ordinal: Number, field: Symbol, file: File }
    SemanticSyntaxExpectedRow("semantic_syntax", SemanticSyntax, None) { id: Node, kind: Symbol, text: Symbol, file: File, span: Span }
    SequenceElementExpectedRow("sequence_element", SequenceElement, COMPLETE) {
        decoded: Symbol, kind: Symbol, occurrence: Node, ordinal: Number, owner: Node, file: File,
        span: Span, text: Symbol, boolean: Flag, integer: Number, float: Symbol, datetime: Symbol,
        radix: Number
    }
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

/// Borrowed context for decoding encoded `CellWord` values.
struct DecodeContext<'a, C, T> {
    /// Quiet decoder so oracle work is kept outside the provider's measurements.
    cells: C,
    /// Terms for resolving reserved symbols in the expected vocabulary.
    terms: T,
    /// Frozen dictionary snapshot for per-file symbols.
    lookup: &'a Dictionary,
    /// Source bytes for span decoding.
    bytes: &'a [u8],
    /// Display path for single-file reads.
    shown: &'a str,
    /// Declared unknown reasons.
    unknowns: &'a [UnknownName],
}

/// Decodes one `CellWord` of `kind` using `context`.
fn decode_word(
    kind: CellKind,
    word: CellWord,
    context: &DecodeContext<'_, impl CellsServicePort, impl TermsServicePort>,
) -> Cell {
    match context.cells.decode(kind, word) {
        Value::Node(node_id) => Cell::Node(u32::from(context.cells.node_position(node_id))),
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

/// Decodes a `Symbol` into `Cell::Name` or `Cell::Unknown`.
fn decode_symbol(
    symbol: Symbol,
    context: &DecodeContext<'_, impl CellsServicePort, impl TermsServicePort>,
) -> Cell {
    if symbol == Symbol::NO_SYMBOL {
        return Cell::Name(String::new());
    }
    if let Some(term) = context
        .terms
        .declared_terms()
        .find(|each| each.symbol == symbol)
    {
        return Cell::Name(<&str>::from(term.text).to_owned());
    }
    for unknown in context.unknowns {
        if context.terms.unknown_symbol(unknown.reason) == symbol {
            return Cell::Unknown(<&str>::from(unknown.text).to_owned());
        }
    }
    let raw = <&[u8]>::from(TextBytes::from(
        &context.lookup[TextId::from(u32::from(symbol))],
    ));
    Cell::Name(String::from_utf8_lossy(raw).into_owned())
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
    let context = DecodeContext {
        cells: ryo_provider_fixtures::cells(QuietKit),
        terms: ryo_provider_fixtures::terms(QuietKit),
        lookup,
        bytes: text,
        shown,
        unknowns,
    };
    let row_count = sink.columns.first().map_or(0, Vec::len);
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

/// Verifies that every spelled kind in `linked.as_ref().walk.as_ref().vocabulary().kinds` was seen in `seen_spelled`.
pub(crate) fn verify_spelled_kind_coverage(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    seen_spelled: &BTreeSet<String>,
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
    let missing: Vec<&str> = all_spelled
        .iter()
        .filter(|kind| !seen_spelled.contains(*kind))
        .map(String::as_str)
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "spelled kinds missing from fixture walks: {missing:?}"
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
            relations: (),
        });
    ryo_toml::factory::new(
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

/// Plan every supported non-tree fill before measuring parser or writer work.
pub(super) fn full_demands(
    linked: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
) -> Vec<(Relation, Demand)> {
    let walk = linked.as_ref().walk.as_ref();
    let catalog = ryo_provider_fixtures::catalog(QuietKit);
    let reads: Vec<_> = catalog
        .all()
        .iter()
        .copied()
        .filter(|rel| {
            walk.coverage(*rel) == Coverage::Answers
                && !matches!(
                    rel,
                    Relation::SyntaxTree
                        | Relation::SyntaxChild
                        | Relation::SemanticSyntax
                        | Relation::SemanticChild
                )
        })
        .map(|rel| (rel, all_columns(catalog.kinds(rel).len())))
        .collect();
    assert_eq!(
        reads.len(),
        7,
        "the generated lockfile exercises seven provider relations"
    );
    reads
}
