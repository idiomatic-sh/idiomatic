//! Normalize existing parser-owned payloads; never parse Python source spelling again.
use super::interface::NumericLiteralsServicePort;
use super::types::{NumberFacts, ParsedNumber};
use crate::domain::model::types::TextBuffer;
use crate::domain::model_lexical::types::FoundNode;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{FLOAT_SCALAR, INTEGER_SCALAR};
use crate::domain::syntax::types::Kind;
use num_bigint::BigUint;
use ruff_python_ast::{AnyNodeRef, Int, Number};
use ryo_language::Dictionary;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::NumericLiteralRow;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::author::concepts::decoded::types::FloatBuffer;
use std::fmt::Write as _;

/// Maximum bytes needed to hold any exact float literal's significant digits.
const WRITTEN_DIGITS_CAPACITY: usize = 1026;

/// Validate a parser-normalized integer payload, without imposing a machine-width bound.
fn canonical_integer(value: NameText<'_>) -> Flag {
    let raw = <&str>::from(value);
    let digits = raw.strip_prefix('-').unwrap_or(raw);
    if !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && (digits.len() == 1 || !digits.starts_with('0'))
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Projects numeric literals with the worker's node reader and instruments.
#[derive(Debug)]
pub(super) struct NumericLiteralsService<I, G, Voc, D> {
    /// Interprets significant digits using the worker's decoding policy.
    decoded: D,
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Worker-selected node access.
    nodes: G,
    /// Worker-selected recorder.
    instruments: I,
}

impl<Voc: NameBatchServicePort, I: Instruments, G: NodeServicePort, D: Decoded>
    NumericLiteralsService<I, G, Voc, D>
{
    /// Bind the projection at worker construction.
    pub(super) const fn new(spelling: Voc, nodes: G, decoded: D, instruments: I) -> Self {
        Self {
            decoded,
            spelling,
            nodes,
            instruments,
        }
    }

    /// Whether the digits a float is written with are the value's: the digits before an exponent, without separators or leading
    /// zeros, read back as the same binary64.
    fn exact(&self, spelling: NameText<'_>, bits: FloatBits) -> Flag {
        let mut digits = [0_u8; WRITTEN_DIGITS_CAPACITY];
        let mut length = 0;
        for byte in <&str>::from(spelling)
            .bytes()
            .take_while(|byte| !matches!(byte, b'e' | b'E'))
            .filter(|byte| *byte != b'_')
            .skip_while(|byte| *byte == b'0')
        {
            let Some(slot) = digits.get_mut(length) else {
                return Flag::Lowered;
            };
            *slot = byte;
            length += 1;
        }
        match digits.get(..length).map(std::str::from_utf8) {
            Some(Ok(text)) => self.decoded.exact_digits(NameText::from(text), bits),
            // digits copied from a float's spelling are ASCII; a cut that is not text writes no digits to give back
            Some(Err(_)) | None => Flag::Lowered,
        }
    }

    /// Normalize a parsed integer, including nondecimal literals exceeding u64.
    fn integer_text(integer: &Int, out: &mut TextBuffer) -> Option<()> {
        let out = &mut out.0;
        out.clear();
        match write!(out, "{integer}") {
            Ok(()) => {}
            Err(_) => return None,
        }
        if integer.as_u64().is_some() {
            return Some(());
        }
        out.retain(|ch| ch != '_');
        let radix = match out.as_bytes().get(..2) {
            Some([b'0', b'x' | b'X']) => 16,
            Some([b'0', b'o' | b'O']) => 8,
            Some([b'0', b'b' | b'B']) => 2,
            _ => {
                return (canonical_integer(NameText::from(out.as_str())) == Flag::Raised)
                    .then_some(());
            }
        };
        let rest = out.as_bytes().get(2..)?;
        let value = BigUint::parse_bytes(rest, radix)?;
        out.clear();
        match write!(out, "{value}") {
            Ok(()) => Some(()),
            Err(_) => None,
        }
    }
}

impl<Voc: NameBatchServicePort, I: Instruments, G: NodeServicePort, D: Decoded>
    NumericLiteralsServicePort for NumericLiteralsService<I, G, Voc, D>
{
    fn number(&self, file: &SyntaxFile<'_>, id: Position, value: &mut TextBuffer) -> ParsedNumber {
        let FoundNode::Present(AnyNodeRef::ExprNumberLiteral(literal)) =
            self.nodes.semantic_node(file, id)
        else {
            return ParsedNumber::NotScalarNumber;
        };
        value.0.clear();
        match &literal.value {
            Number::Int(integer) => {
                if Self::integer_text(integer, value).is_none() {
                    return ParsedNumber::NotScalarNumber;
                }
                ParsedNumber::Number(NumberFacts {
                    kind: NameText::from(INTEGER_SCALAR),
                    exact: Flag::Raised,
                })
            }
            Number::Float(float) => {
                let bits = FloatBits::from(float.to_bits());
                let mut buffer = FloatBuffer::default();
                value
                    .0
                    .push_str(<&str>::from(self.decoded.binary64_text(bits, &mut buffer)));
                ParsedNumber::Number(NumberFacts {
                    kind: NameText::from(FLOAT_SCALAR),
                    exact: self.exact(self.nodes.written(file, id), bits),
                })
            }
            Number::Complex { .. } => ParsedNumber::NotScalarNumber,
        }
    }

    fn numeric_literal_rows<'a>(
        &'a self,
        syntax: &'a SyntaxFile<'_>,
        memo: &'a mut FixedWords,
        value: &'a mut TextBuffer,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = NumericLiteralRow> + 'a {
        let point = PointName::from(concat!(
            module_path!(),
            stringify!(::),
            // Retain the published replay point across the service rename.
            stringify!(NumericLiteralWriter.numeric_literal_rows)
        ));
        let rows = self
            .nodes
            .semantic_nodes_of_kind(syntax, Kind::Node(Node::Constant))
            .filter_map(move |Numbered { id, .. }| {
                let ParsedNumber::Number(found) = self.number(syntax, id, value) else {
                    return None;
                };
                Some(NumericLiteralRow {
                    id: self.nodes.node_cell(syntax, id),
                    kind: self.spelling.fixed_word(words, memo, found.kind),
                    value: self.spelling.word(words, NameText::from(value.0.as_ref())),
                    exact_digits: found.exact,
                    file: syntax.file,
                    span: self.nodes.span_at(syntax, id),
                })
            });
        self.instruments.measure_pulls(point, rows)
    }
}
