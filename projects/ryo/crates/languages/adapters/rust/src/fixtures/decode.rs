//! Cell decoding helpers shared by `crate::fixtures::contract`.

use ryo_language::{
    ByteSlice, CellKind, CellWord, Cells as _, CellsService, Dictionary, Flag, Integer, NO_FILE,
    NO_SYMBOL, Offset, Symbol, SymbolTable as _, SymbolTableService, SymbolText, Symbols,
    Terms as _, TermsService, TextId, UnknownName, Value,
};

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
pub(super) fn decode_word(kind: CellKind, word: CellWord, context: &DecodeContext<'_>) -> Cell {
    match CellsService.decode(kind, word) {
        Value::Node(node_id) => Cell::Node(u32::from(CellsService.node_position(node_id))),
        Value::Symbol(symbol) => decode_symbol(
            symbol,
            context.symbols,
            context.lookup,
            context.bytes,
            context.unknowns,
        ),
        Value::Name(_) => Cell::Name(String::new()),
        Value::File(file_id) => {
            if file_id == NO_FILE {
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
            if span_val == ryo_language::ByteSpan::NO_SPAN {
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
) -> Cell {
    if symbol == NO_SYMBOL {
        return Cell::Name(String::new());
    }
    if let Some(term) = TermsService
        .declared_terms()
        .find(|each| each.symbol == symbol)
    {
        return Cell::Name(<&str>::from(term.text).to_owned());
    }
    for unknown in unknowns {
        if TermsService.unknown_symbol(unknown.reason) == symbol {
            return Cell::Unknown(<&str>::from(unknown.text).to_owned());
        }
    }
    if let Some(table) = lookup {
        let raw = <&[u8]>::from(ryo_language::TextBytes::from(
            &table[TextId::from(u32::from(symbol))],
        ));
        let text = String::from_utf8_lossy(raw).into_owned();
        Cell::Name(text)
    } else if let Some(table) = symbols {
        match SymbolTableService.text_of(table, ByteSlice::from(bytes), symbol) {
            SymbolText::Text(text) => Cell::Name(<&str>::from(text).to_owned()),
            SymbolText::NoBytes | SymbolText::NotUtf8 => Cell::Name(String::new()),
        }
    } else {
        Cell::Name(String::new())
    }
}

/// Token decoder for observing the effect of a substituted syntax reader.
pub(crate) struct RewrittenText<'a>(pub(crate) &'a std::sync::atomic::AtomicUsize);

impl ryo_language::Decoded for RewrittenText<'_> {
    fn decoded_at<'e>(
        &self,
        _: &'e ryo_language::Elements,
        _: ryo_language::Position,
    ) -> ryo_language::DecodedText<'e> {
        let _previous = self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        ryo_language::DecodedText::Text("selected.rs".into())
    }
    fn binary64_text<'b>(
        &self,
        bits: ryo_language::FloatBits,
        buffer: &'b mut ryo_language::FloatBuffer,
    ) -> ryo_language::NameText<'b> {
        ryo_language::DecodedService.binary64_text(bits, buffer)
    }
    fn exact_digits(
        &self,
        written: ryo_language::NameText<'_>,
        bits: ryo_language::FloatBits,
    ) -> Flag {
        ryo_language::DecodedService.exact_digits(written, bits)
    }
    fn property_at<'e>(
        &self,
        elements: &'e ryo_language::Elements,
        at: ryo_language::Position,
        property: ryo_language::PropertyId,
    ) -> ryo_language::DecodedText<'e> {
        ryo_language::DecodedService.property_at(elements, at, property)
    }
}

/// A numeric decoder with a distinctive spelling and conservative exactness.
#[derive(Clone, Default)]
pub(crate) struct RewrittenNumber {
    /// Floats formatted into the syntax tree by this worker.
    pub(crate) writes: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// Exactness checks performed during row extraction.
    pub(crate) checks: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl ryo_language::Decoded for RewrittenNumber {
    fn decoded_at<'e>(
        &self,
        elements: &'e ryo_language::Elements,
        at: ryo_language::Position,
    ) -> ryo_language::DecodedText<'e> {
        match ryo_language::DecodedService.decoded_at(elements, at) {
            ryo_language::DecodedText::Text(_) => {
                ryo_language::DecodedText::Text("selected.rs".into())
            }
            other
            @ (ryo_language::DecodedText::Unrecorded | ryo_language::DecodedText::NotUtf8) => other,
        }
    }

    fn binary64_text<'b>(
        &self,
        bits: ryo_language::FloatBits,
        buffer: &'b mut ryo_language::FloatBuffer,
    ) -> ryo_language::NameText<'b> {
        assert_eq!(
            <&str>::from(ryo_language::DecodedService.binary64_text(bits, buffer)),
            "10.5"
        );
        let _previous = self
            .writes
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        "10.500".into()
    }

    fn exact_digits(
        &self,
        written: ryo_language::NameText<'_>,
        bits: ryo_language::FloatBits,
    ) -> Flag {
        let _previous = self
            .checks
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(<&str>::from(written), "10.5");
        assert_eq!(u64::from(bits), 10.5_f64.to_bits());
        Flag::Lowered
    }

    fn property_at<'e>(
        &self,
        elements: &'e ryo_language::Elements,
        at: ryo_language::Position,
        property: ryo_language::PropertyId,
    ) -> ryo_language::DecodedText<'e> {
        use crate::domain::syntax::constants::{NUMERIC_KIND, NUMERIC_VALUE};
        use crate::domain::syntax::{service::kind_bits, types::Kind};
        use crate::domain::tokens::types::Token;
        use ryo_language::{DecodedText, ElementReads as _, ElementReadsService};
        // Preserve actual parser output. Only scripted floats lack their numeric properties.
        let stored = ryo_language::DecodedService.property_at(elements, at, property);
        if stored != DecodedText::Unrecorded
            || !ElementReadsService.children(elements, at).any(|child| {
                ElementReadsService.kind_at(elements, child)
                    == kind_bits(Kind::Token(Token::FloatNumber))
            })
        {
            return stored;
        }
        if property == NUMERIC_KIND {
            DecodedText::Text("float".into())
        } else if property == NUMERIC_VALUE {
            DecodedText::Text("10.500".into())
        } else {
            stored
        }
    }
}
