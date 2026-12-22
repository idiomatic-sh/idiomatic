//! Cell decoding helpers shared by `crate::fixtures::contract`.
use crate::domain::rust_columns::interface::RustColumnsServicePort;
use crate::domain::spelling::types::RustSpelling;
use crate::domain::syntax::constants::{NUMERIC_KIND, NUMERIC_VALUE};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::DecodedLiteral;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::LiteralBuffer;
use crate::domain::syntax::types::LiteralValue;
use crate::domain::tokens::types::Token;
use ryo_language::ByteSpan;
use ryo_language::CellKind;
use ryo_language::CellWord;
use ryo_language::CellsServicePort as _;
use ryo_language::Dictionary;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::PropertyId;
use ryo_language::Symbol;
use ryo_language::TermsServicePort as _;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::UnknownName;
use ryo_language::Value;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::decoded::types::DecodedText;
use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::author::concepts::decoded::types::FloatBuffer;
use ryo_language::author::concepts::element_reads::types::Elements;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::{ElementForm, FileColumns, KindBits, PropertyText};
use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// One-based line and column coordinate in source text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Point {
    /// One-based line number.
    pub(crate) line: u32,
    /// One-based byte column number.
    pub(crate) column: u32,
}

/// One decoded cell of a row.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Cell {
    /// Absent source span (`ryo_language::ByteSpan::NO_SPAN`).
    Unlocated,
    /// Node position in its file's element table.
    Node(u32),
    /// Resolved symbol or closed-word text.
    Name(String),
    /// Unresolved value with its declared unknown reason name.
    Unknown(String),
    /// File path string.
    File(String),
    /// Source span as start and end `(line, column)` coordinates.
    Span(Point, Point),
    /// Signed 64-bit integer.
    Number(Integer),
    /// Boolean flag.
    Flag(bool),
}

/// Borrowed context for decoding encoded `CellWord` values.
pub(super) struct DecodeContext<'a> {
    /// Optional per-file symbol arena.
    pub(super) symbols: Option<&'a Symbols>,
    /// Optional frozen dictionary snapshot.
    pub(super) lookup: Option<&'a Dictionary>,
    /// Source bytes for span-to-point conversion and source symbol decoding.
    pub(super) bytes: &'a [u8],
    /// File path table for multi-file project reads.
    pub(super) files: &'a [&'a str],
    /// Single-file display path when `files` is empty.
    pub(super) shown: &'a str,
    /// Declared unknown reasons for symbol decoding.
    pub(super) unknowns: &'a [UnknownName],
}

/// Converts a byte offset in `bytes` to one-based `(line, column)`.
pub(super) fn offset_to_point(bytes: &[u8], offset: Offset) -> Point {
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

/// Decodes one `CellWord` of `kind` using `context`.
pub(super) fn decode_word(
    kind: CellKind,
    word: CellWord,
    context: &DecodeContext<'_>,
    kit: impl Instruments,
) -> Cell {
    match ryo_provider_fixtures::cells(kit.clone()).decode(kind, word) {
        Value::Node(node_id) => Cell::Node(u32::from(
            ryo_provider_fixtures::cells(kit.clone()).node_position(node_id),
        )),
        Value::Symbol(symbol) => decode_symbol(
            symbol,
            context.symbols,
            context.lookup,
            context.bytes,
            context.unknowns,
            kit,
        ),
        Value::Name(_) => Cell::Name(String::new()),
        Value::File(file_id) => {
            if file_id == FileId::NO_FILE {
                Cell::File(String::new())
            } else if context.files.is_empty() {
                Cell::File(context.shown.to_owned())
            } else {
                let idx = usize::try_from(u32::from(file_id)).unwrap_or(usize::MAX);
                Cell::File(
                    context
                        .files
                        .get(idx)
                        .copied()
                        .unwrap_or_default()
                        .to_owned(),
                )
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
    symbols: Option<&Symbols>,
    lookup: Option<&Dictionary>,
    bytes: &[u8],
    unknowns: &[UnknownName],
    kit: impl Instruments,
) -> Cell {
    if symbol == Symbol::NO_SYMBOL {
        return Cell::Name(String::new());
    }
    if let Some(term) = ryo_provider_fixtures::terms(kit.clone())
        .declared_terms()
        .find(|each| each.symbol == symbol)
    {
        return Cell::Name(<&str>::from(term.text).to_owned());
    }
    for unknown in unknowns {
        if ryo_provider_fixtures::terms(kit.clone()).unknown_symbol(unknown.reason) == symbol {
            return Cell::Unknown(<&str>::from(unknown.text).to_owned());
        }
    }
    if let Some(table) = lookup {
        let raw = <&[u8]>::from(TextBytes::from(&table[TextId::from(u32::from(symbol))]));
        let text = String::from_utf8_lossy(raw).into_owned();
        Cell::Name(text)
    } else if let Some(table) = symbols {
        match ryo_language::author::concepts::symbol_table::factory::new(
            ryo_provider_fixtures::terms(kit.clone()),
            kit,
        )
        .text_of(table, ByteSlice::from(bytes), symbol)
        {
            SymbolText::Text(text) => Cell::Name(<&str>::from(text).to_owned()),
            SymbolText::NoBytes | SymbolText::NotUtf8 => Cell::Name(String::new()),
        }
    } else {
        Cell::Name(String::new())
    }
}

/// One observable substitution on the file's columns.
#[derive(Clone)]
pub(crate) enum Change {
    Detached,
    Text(Arc<AtomicUsize>),
    Number,
}

#[derive(Clone)]
pub(crate) struct Selected<C>(pub(crate) C, pub(crate) Change);
impl<C: RustColumnsServicePort> RustColumnsServicePort for Selected<C> {
    fn children<'a>(
        &self,
        file: &'a FileColumns,
        parent: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        self.0.children(file, parent)
    }
    fn own_end(&self, file: &FileColumns) -> Position {
        self.0.own_end(file)
    }
    fn positions(&self, file: &FileColumns) -> impl Iterator<Item = Position> + use<C> {
        self.0.positions(file)
    }
    fn kind_at(&self, file: &FileColumns, at: Position) -> KindBits {
        self.0.kind_at(file, at)
    }
    fn parent_at(&self, file: &FileColumns, at: Position) -> Position {
        if matches!(self.1, Change::Detached) {
            at
        } else {
            self.0.parent_at(file, at)
        }
    }
    fn start_at(&self, file: &FileColumns, at: Position) -> Offset {
        self.0.start_at(file, at)
    }
    fn end_at(&self, file: &FileColumns, at: Position) -> Offset {
        self.0.end_at(file, at)
    }
    fn form(&self, file: &FileColumns, at: Position) -> ElementForm {
        self.0.form(file, at)
    }
    fn first_token(&self, file: &FileColumns, at: Position) -> RustSpelling {
        self.0.first_token(file, at)
    }
    fn decoded<'a>(
        &self,
        file: &FileColumns,
        source: ByteSlice<'a>,
        at: Position,
        buffer: &'a mut LiteralBuffer,
    ) -> DecodedLiteral<'a> {
        if let Change::Text(count) = &self.1 {
            let _previous = count.fetch_add(1, Ordering::Relaxed);
            return DecodedLiteral::Value(LiteralValue(Cow::Borrowed("selected.rs")));
        }
        self.0.decoded(file, source, at, buffer)
    }
    fn property<'a>(
        &self,
        file: &'a FileColumns,
        at: Position,
        id: PropertyId,
    ) -> PropertyText<'a> {
        if matches!(self.1, Change::Number)
            && self.children(file, at).any(|child| {
                self.kind_at(file, child)
                    == syntax_types::kind_bits(Kind::Token(Token::FloatNumber))
            })
        {
            if id == NUMERIC_KIND {
                return PropertyText::Recorded("float".into());
            }
            if id == NUMERIC_VALUE {
                return PropertyText::Recorded("10.500".into());
            }
        }
        self.0.property(file, at, id)
    }
}

/// A numeric decoder with a distinctive spelling and conservative exactness.
#[derive(Clone)]
pub(crate) struct RewrittenNumber<D> {
    /// Preserve the actual parser values from this decoder.
    pub(crate) decoder: D,
    /// Floats formatted into the syntax tree by this worker.
    pub(crate) writes: Arc<AtomicUsize>,
    /// Exactness checks performed during row extraction.
    pub(crate) checks: Arc<AtomicUsize>,
}

impl<D: Decoded> Decoded for RewrittenNumber<D> {
    fn decoded_at<'e>(&self, elements: &'e Elements, at: Position) -> DecodedText<'e> {
        self.decoder.decoded_at(elements, at)
    }
    fn binary64_text<'b>(&self, bits: FloatBits, buffer: &'b mut FloatBuffer) -> NameText<'b> {
        assert_eq!(
            <&str>::from(self.decoder.binary64_text(bits, buffer)),
            "10.5"
        );
        let _previous = self.writes.fetch_add(1, Ordering::Relaxed);
        "10.500".into()
    }

    fn exact_digits(&self, written: NameText<'_>, bits: FloatBits) -> Flag {
        let _previous = self.checks.fetch_add(1, Ordering::Relaxed);
        assert_eq!(<&str>::from(written), "10.5");
        assert_eq!(u64::from(bits), 10.5_f64.to_bits());
        Flag::Lowered
    }

    fn property_at<'e>(
        &self,
        elements: &'e Elements,
        at: Position,
        property: PropertyId,
    ) -> DecodedText<'e> {
        self.decoder.property_at(elements, at, property)
    }
}
