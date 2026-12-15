//! The `syntax` service: free functions named by verb over the domain's types, with no IO and no
//! ports. It maps a kind to the number the element table holds and back, says its name, and classifies comments and numeric literals.

use super::constants::{DOC_OPEN, EMPTY_BLOCK, FLOAT_NUMBER, LEGACY_OCTAL_PREFIX};
use super::types::{kind_name, kinds};
use ryo_language::{Decoded as _, DecodedService, Flag, FloatBits, NameText};

/// Stack buffer capacity matching `ryo_language::WRITTEN_DIGITS_BYTES` for formatting written float digits.
const WRITTEN_DIGITS_CAPACITY: usize = 1026;

ryo_language::kinds!(@names pub);

/// Whether a comment written as `raw` is documentation.
#[must_use = "returns whether the comment is documentation"]
pub(crate) fn documentation_of(raw: NameText<'_>) -> Flag {
    let raw = <&str>::from(raw);
    if raw.starts_with(DOC_OPEN) && raw != EMPTY_BLOCK {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether a numeric literal written as `raw`, of the parser's `kind` and `value`, writes digits its value gives back.
#[must_use = "returns whether the literal digits round-trip exactly"]
pub(crate) fn exactness_of(
    kind: Option<NameText<'_>>,
    value: Option<NameText<'_>>,
    raw: NameText<'_>,
) -> Flag {
    if kind.map(<&str>::from) != Some(FLOAT_NUMBER) {
        return Flag::Raised;
    }
    let Some(raw_value) = value else {
        return Flag::Lowered;
    };
    let Ok(parsed_value) = <&str>::from(raw_value).parse::<f64>() else {
        return Flag::Lowered;
    };
    let raw = <&str>::from(raw).as_bytes();
    let (prefix, rest) = match raw {
        [
            b'0',
            prefix @ (b'x' | b'X' | b'o' | b'O' | b'b' | b'B'),
            rest @ ..,
        ] => (Some([b'0', prefix.to_ascii_lowercase()]), rest),
        [b'0', rest @ ..]
            if !rest.is_empty() && rest.iter().all(|byte| matches!(byte, b'0'..=b'7')) =>
        {
            (Some(LEGACY_OCTAL_PREFIX), rest)
        }
        decimal => (None, decimal),
    };
    let decimal = prefix.is_none();
    let mut digits = [0_u8; WRITTEN_DIGITS_CAPACITY];
    let mut length = 0;
    let significant = rest
        .iter()
        .take_while(|byte| !decimal || !matches!(byte, b'e' | b'E'))
        .filter(|byte| **byte != b'_')
        .skip_while(|byte| **byte == b'0');
    for byte in prefix.iter().flatten().chain(significant) {
        let Some(slot) = digits.get_mut(length) else {
            return Flag::Lowered;
        };
        *slot = *byte;
        length += 1;
    }
    match digits.get(..length).map(std::str::from_utf8) {
        Some(Ok(text)) => DecodedService.exact_digits(
            NameText::from(text),
            FloatBits::from(parsed_value.to_bits()),
        ),
        Some(Err(_)) | None => Flag::Lowered,
    }
}

/// Whether a file is TypeScript, from the text of its `Program`'s syntax flag.
#[must_use = "returns whether the syntax flag is raised"]
pub(crate) fn syntax_flag(flag: NameText<'_>) -> Flag {
    if <&str>::from(flag) == super::constants::RAISED_FLAG {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

use ryo_language::walk::interface::SyntaxServicePort;
use ryo_language::{ByteSlice, FileColumns, FileId, Instruments, NodeId, Position};
/// Builds the ordered names under the registering worker's instruments.
pub(super) struct SyntaxService<I, C, Q, K> {
    /// Encoder selected for this provider.
    cells: C,
    /// Field vocabulary from the selected classifier.
    fields: K,
    /// Resolves the element form in the published file.
    lookup: Q,
    /// Measures collection of the kind names.
    instruments: I,
}

impl<
    K: Fn() -> ryo_language::FieldNames,
    Q: ryo_language::TreeLookup,
    I: Instruments,
    C: ryo_language::Cells,
> SyntaxService<I, C, Q, K>
{
    /// Bind the registering worker.
    pub(super) const fn new(instruments: I, cells: C, lookup: Q, fields: K) -> Self {
        Self {
            cells,
            fields,
            lookup,
            instruments,
        }
    }
}

impl<
    K: Fn() -> ryo_language::FieldNames,
    Q: ryo_language::TreeLookup,
    I: Instruments,
    C: ryo_language::Cells,
> SyntaxServicePort for SyntaxService<I, C, Q, K>
{
    fn node(&self, file: FileId, at: Position) -> NodeId {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxService.node)
            )
            .into(),
            || self.cells.node_id(file, at),
        )
    }

    fn kind(&self, table: &FileColumns, at: Position) -> NameText<'static> {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxService.kind)
            )
            .into(),
            || {
                kind_name(super::types::kind_of(
                    ryo_language::Element::from((table, at)).kind,
                ))
            },
        )
    }

    fn token_text<'a>(
        &self,
        table: &FileColumns,
        source: ByteSlice<'a>,
        at: Position,
    ) -> ByteSlice<'a> {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxService.token_text)
            )
            .into(),
            || {
                if self.lookup.form_of(table, at) != ryo_language::ElementForm::Token {
                    return ByteSlice::default();
                }
                let span = ryo_language::Element::from((table, at)).span;
                let (Ok(from), Ok(to)) = (
                    usize::try_from(u32::from(span.start)),
                    usize::try_from(u32::from(span.end)),
                ) else {
                    return ByteSlice::default();
                };
                let bytes = <&[u8]>::from(source);
                ByteSlice::from(bytes.get(from..to).unwrap_or_default())
            },
        )
    }

    fn vocabulary(&self) -> ryo_language::WalkVocabulary {
        ryo_language::WalkVocabulary {
            kinds: kind_names(&self.instruments),
            fields: (self.fields)(),
            fixed: ryo_language::FixedNames(Vec::new()),
        }
    }
}
