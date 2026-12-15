//! Normalize existing parser-owned payloads; never parse Python source spelling again.

use super::interface::NumericLiterals;
use super::types::NumberFacts;
use crate::domain::model::types::TextBuffer;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;

use crate::domain::node::types::Numbered;
use crate::domain::node::types::SyntaxFile;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{FLOAT_SCALAR, INTEGER_SCALAR};
use crate::domain::syntax::types::Kind;
use ruff_python_ast::{AnyNodeRef, Number};
use ryo_language::Position;
use ryo_language::{Flag, FloatBits, FloatBuffer, NameText};

/// Maximum bytes needed to hold any exact float literal's significant digits.
const WRITTEN_DIGITS_CAPACITY: usize = 1026;

/// Whether the digits a float is written with are the value's: the digits before an exponent, without separators or leading
/// zeros, read back as the same binary64.
fn exact(spelling: NameText<'_>, bits: FloatBits) -> Flag {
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
        Some(Ok(text)) => ryo_language::Decoded::exact_digits(
            &ryo_language::DecodedService,
            NameText::from(text),
            bits,
        ),
        // digits copied from a float's spelling are ASCII; a cut that is not text writes no digits to give back
        Some(Err(_)) | None => Flag::Lowered,
    }
}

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

/// The `numeric_literals` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NumericLiteralsService;

impl NumericLiterals for NumericLiteralsService {
    fn integer_text(&self, integer: &ruff_python_ast::Int, out: &mut TextBuffer) -> Option<()> {
        use std::fmt::Write as _;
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
        let value = num_bigint::BigUint::parse_bytes(rest, radix)?;
        out.clear();
        match write!(out, "{value}") {
            Ok(()) => Some(()),
            Err(_) => None,
        }
    }
}

/// Projects numeric literals with the worker's node reader and instruments.
#[derive(Debug)]
pub(crate) struct NumericLiteralWriter<I, G, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Worker-selected node access.
    nodes: G,
    /// Worker-selected recorder.
    instruments: I,
}

impl<Voc: crate::domain::model_names::interface::NameBatchServicePort, I, G>
    NumericLiteralWriter<I, G, Voc>
{
    /// Bind the projection at worker construction.
    pub(crate) const fn new(spelling: Voc, nodes: G, instruments: I) -> Self {
        Self {
            spelling,
            nodes,
            instruments,
        }
    }
}

impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    G: NodeServicePort,
> super::interface::WriteNumericLiterals for NumericLiteralWriter<I, G, Voc>
{
    fn number(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: Position,
        value: &mut TextBuffer,
    ) -> Option<NumberFacts> {
        let AnyNodeRef::ExprNumberLiteral(literal) = self.nodes.semantic_node(file, id)? else {
            return None;
        };
        value.0.clear();
        match &literal.value {
            Number::Int(integer) => {
                NumericLiteralsService.integer_text(integer, value)?;
                Some(NumberFacts {
                    kind: NameText::from(INTEGER_SCALAR),
                    exact: Flag::Raised,
                })
            }
            Number::Float(float) => {
                let bits = FloatBits::from(float.to_bits());
                let mut buffer = FloatBuffer::default();
                value.0.push_str(<&str>::from(
                    ryo_language::author::concepts::decoded::service::Binary64Writer::new(
                        &self.instruments,
                    )
                    .binary64_text(bits, &mut buffer),
                ));
                Some(NumberFacts {
                    kind: NameText::from(FLOAT_SCALAR),
                    exact: exact(self.nodes.written(file, id), bits),
                })
            }
            Number::Complex { .. } => None,
        }
    }

    fn numeric_literal_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        value: &mut TextBuffer,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::NumericLiteralRow>,
    ) {
        /// One row of the relation.
        type Row = <ryo_language::NumericLiteral as ryo_language::RelationsItem>::Row;
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(NumericLiteralWriter.numeric_literal_rows)
            )));
        for Numbered { id, .. } in self
            .nodes
            .semantic_nodes_of_kind(syntax, Kind::Node(Node::Constant))
        {
            if let Some(found) = self.number(syntax, id, value) {
                rows.write(Row {
                    id: self.nodes.node_cell(syntax, id),
                    kind: self.spelling.fixed_word(words, memo, found.kind),
                    value: self.spelling.word(words, NameText::from(value.0.as_ref())),
                    exact_digits: found.exact,
                    file: syntax.file,
                    span: self.nodes.span_at(syntax, id),
                });
            }
        }

        self.instruments.leave(mark, &[]);
    }
}
