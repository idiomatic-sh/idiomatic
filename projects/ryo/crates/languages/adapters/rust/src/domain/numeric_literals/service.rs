//! Write stored numbers in syntax order and report unread numbers.

use super::constants::{
    BASES, DECIMAL, F32_SUFFIX, F64_SUFFIX, FLOAT_NUMBER, INTEGER_SUFFIXES, WRITTEN_DIGITS_CAPACITY,
};
use super::interface::NumericLiterals;
use super::types::{
    DecimalEnd, DecodedNumber, DigitsEnd, IntegerValue, LiteralNumber, Notation, NumberValue, Radix,
};
use crate::domain::file_view::interface::ReadFile;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{NUMBER_UNREAD, NUMERIC_KIND, NUMERIC_VALUE};
use crate::domain::syntax::service::{child, end, kind_bits, start};
use crate::domain::syntax::types::{Kind, LexemeText};
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSpan, Missing, NumericLiteralRow, ReportText};
use ryo_language::{DecodedText, Flag, FloatBits, NameText, Position, Tree};
use std::borrow::Cow;

/// Pure decoder shared by the syntax adapter and file reader.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NumericLiteralsService;

/// Stream numeric literals from the selected file reader.
pub(crate) struct NumberWriter<V, I, A, T, C> {
    /// File traversal and cell conversion.
    reader: V,
    /// Worker measuring kit.
    instruments: I,
    /// Numeric literal reader.
    numbers: A,
    /// Symbol table operations.
    symbols: T,
    /// Node identities.
    cells: C,
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    A: super::interface::StoredNumbers,
    T: ryo_language::SymbolTable,
    C: ryo_language::Cells,
> NumberWriter<V, I, A, T, C>
{
    /// Bind the readers selected for this worker.
    #[must_use = "keep the selected worker"]
    pub(crate) const fn new(reader: V, instruments: I, numbers: A, symbols: T, cells: C) -> Self {
        Self {
            reader,
            instruments,
            numbers,
            symbols,
            cells,
        }
    }
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    A: super::interface::StoredNumbers,
    T: ryo_language::SymbolTable,
    C: ryo_language::Cells,
> crate::domain::file_view::interface::WriteNumbers for NumberWriter<V, I, A, T, C>
{
    fn numeric_literal_rows(
        &self,
        file: FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<NumericLiteralRow>,
    ) {
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(NumberWriter.numeric_literal_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let literal_kind = kind_bits(Kind::Node(Node::Literal));
        for at in self
            .reader
            .visited(tree.elements, VisitScope::WithExpansions)
        {
            if self.reader.element_kind(tree.elements, at) != literal_kind {
                continue;
            }
            match self.numbers.stored(&tree, at) {
                LiteralNumber::NotNumeric => {}
                LiteralNumber::Unread => {
                    rows.partial(ReportText::from(NUMBER_UNREAD), Missing::Any);
                }
                LiteralNumber::Known { kind, value, exact } => {
                    let kind_sym = self.symbols.intern_derived(symbols, tree.source, kind);
                    let value_sym = self.symbols.intern_derived(symbols, tree.source, value);
                    rows.write(NumericLiteralRow {
                        id: self.cells.node_id(tree.file, at),
                        kind: self.reader.cell(kind_sym, symbols, tree.source, words),
                        value: self.reader.cell(value_sym, symbols, tree.source, words),
                        exact_digits: exact,
                        file: tree.file,
                        span: ByteSpan {
                            start: start(&tree, at),
                            end: end(&tree, at),
                        },
                    });
                }
            }
        }
        self.instruments.leave(start_point, &[]);
    }
}

/// Read stored numbers using the selected property decoder.
pub(crate) struct StoredNumbersService<L> {
    /// Decoded token text.
    decoded: L,
}
impl<L: ryo_language::Decoded> StoredNumbersService<L> {
    /// Bind the readers selected for this worker.
    #[must_use = "keep the selected worker"]
    pub(crate) const fn new(decoded: L) -> Self {
        Self { decoded }
    }
    /// Checks whether a float's stored binary64 value preserves every written significant digit.
    fn exactness(
        &self,
        tree: &Tree<'_>,
        at: Position,
        kind: NameText<'_>,
        value: NameText<'_>,
    ) -> Flag {
        if <&str>::from(kind) != FLOAT_NUMBER {
            return Flag::Raised;
        }
        let Ok(bits) = <&str>::from(value)
            .parse::<f64>()
            .map(|parsed| FloatBits::from(parsed.to_bits()))
        else {
            return Flag::Lowered;
        };
        let source: &[u8] = tree.source.into();
        let written = source
            .get(
                usize::try_from(u32::from(start(tree, at))).unwrap_or(usize::MAX)
                    ..usize::try_from(u32::from(end(tree, at))).unwrap_or(usize::MAX),
            )
            .unwrap_or_default();
        let mut digits = [0_u8; WRITTEN_DIGITS_CAPACITY];
        let mut length = 0_usize;
        for byte in written
            .iter()
            .take_while(|byte| byte.is_ascii_digit() || matches!(byte, b'_' | b'.'))
            .filter(|byte| **byte != b'_')
            .skip_while(|byte| **byte == b'0')
        {
            let Some(slot) = digits.get_mut(length) else {
                return Flag::Lowered;
            };
            *slot = *byte;
            length += 1;
        }
        match digits.get(..length).map(std::str::from_utf8) {
            Some(Ok(text)) => self.decoded.exact_digits(NameText::from(text), bits),
            Some(Err(_)) | None => Flag::Lowered,
        }
    }
}
impl<L: ryo_language::Decoded> super::interface::StoredNumbers for StoredNumbersService<L> {
    fn stored<'a>(&self, tree: &Tree<'a>, at: Position) -> LiteralNumber<'a> {
        let number = [Token::IntNumber, Token::FloatNumber]
            .into_iter()
            .any(|token| child(tree, at, Kind::Token(token)).is_some());
        if !number {
            return LiteralNumber::NotNumeric;
        }
        match (
            self.decoded.property_at(tree.elements, at, NUMERIC_KIND),
            self.decoded.property_at(tree.elements, at, NUMERIC_VALUE),
        ) {
            (DecodedText::Text(kind), DecodedText::Text(value)) => LiteralNumber::Known {
                kind,
                value,
                exact: self.exactness(tree, at, kind, value),
            },
            (DecodedText::Text(_) | DecodedText::Unrecorded | DecodedText::NotUtf8, _) => {
                LiteralNumber::Unread
            }
        }
    }
}
impl NumericLiterals for NumericLiteralsService {
    fn decoded<'a>(&self, written: LexemeText<'a>) -> Option<DecodedNumber<'a>> {
        let text = written.0;
        let (suffix, value) = if let Some((rest, radix)) = BASES
            .iter()
            .find_map(|(prefix, radix)| Some((text.strip_prefix(prefix)?, Radix(*radix))))
        {
            let end_idx = rest
                .char_indices()
                .find(|(_, character)| *character != '_' && !character.is_digit(radix.0.max(10)))
                .map_or(rest.len(), |(at, _)| at);
            let (digits, suffix) = rest.split_at(end_idx);
            if !suffix.is_empty() && !INTEGER_SUFFIXES.contains(&suffix) {
                return None;
            }
            (
                suffix,
                NumberValue::Integer(integer(LexemeText(digits), radix)?),
            )
        } else {
            let decimal = decimal_end(written);
            let (digits, suffix) = text.split_at(decimal.end.0);
            let value = if decimal.notation == Notation::Integer
                && (suffix.is_empty() || INTEGER_SUFFIXES.contains(&suffix))
            {
                NumberValue::Integer(integer(LexemeText(digits), DECIMAL)?)
            } else {
                NumberValue::Float(float(LexemeText(digits), LexemeText(suffix))?)
            };
            (suffix, value)
        };
        Some(DecodedNumber {
            value,
            suffix: (!suffix.is_empty()).then_some(NameText::from(suffix)),
        })
    }
}

/// Decodes integer digits in `radix`, skipping `_`.
fn integer(digits: LexemeText<'_>, radix: Radix) -> Option<IntegerValue> {
    let mut value: u128 = 0;
    let mut counted = false;
    for character in digits.0.chars().filter(|character| *character != '_') {
        let digit = character.to_digit(radix.0)?;
        value = value
            .checked_mul(u128::from(radix.0))?
            .checked_add(u128::from(digit))?;
        counted = true;
    }
    counted.then_some(IntegerValue(value))
}

/// Decodes decimal floating-point digits with optional `f32`/`f64` suffix into binary64 bits.
fn float(digits: LexemeText<'_>, suffix: LexemeText<'_>) -> Option<FloatBits> {
    let text: Cow<'_, str> = if digits.0.contains('_') {
        Cow::Owned(
            digits
                .0
                .chars()
                .filter(|character| *character != '_')
                .collect(),
        )
    } else {
        Cow::Borrowed(digits.0)
    };
    if suffix.0 == F32_SUFFIX {
        match text.parse::<f32>() {
            Ok(value) => Some(FloatBits::from(f64::from(value).to_bits())),
            Err(_) => None,
        }
    } else if suffix.0.is_empty() || suffix.0 == F64_SUFFIX {
        match text.parse::<f64>() {
            Ok(value) => Some(FloatBits::from(value.to_bits())),
            Err(_) => None,
        }
    } else {
        None
    }
}

/// Finds where the decimal number at the start of `text` ends and whether it has float syntax.
fn decimal_end(text: LexemeText<'_>) -> DecimalEnd {
    let bytes = text.0.as_bytes();
    let digits_from = |from| {
        from + bytes
            .get(from..)
            .unwrap_or_default()
            .iter()
            .take_while(|byte| byte.is_ascii_digit() || **byte == b'_')
            .count()
    };
    let mut end_idx = digits_from(0);
    let mut notation = Notation::Integer;
    if bytes.get(end_idx) == Some(&b'.') {
        end_idx = digits_from(end_idx + 1);
        notation = Notation::Float;
    }
    if matches!(bytes.get(end_idx), Some(b'e' | b'E')) {
        let signed = end_idx + 1 + usize::from(matches!(bytes.get(end_idx + 1), Some(b'+' | b'-')));
        let after = digits_from(signed);
        if bytes
            .get(signed..after)
            .is_some_and(|exponent| exponent.iter().any(u8::is_ascii_digit))
        {
            end_idx = after;
            notation = Notation::Float;
        }
    }
    DecimalEnd {
        end: DigitsEnd(end_idx),
        notation,
    }
}
