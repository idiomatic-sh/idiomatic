//! The `literal_facts` service: value readers and batch writers over the literals of the parser's tree. Every answer comes from the parser's own
//! decoded payload (a number's value, a string's parts), never from reading the source spelling again; only the exactness of a
//! float compares the digits written with the value.

use super::interface::LiteralFacts;
use super::types::LiteralWriter;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::node::types::Numbered;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::service::UnresolvedNamesService;
use crate::domain::unresolved_names::types::Unresolved;

use super::types::{LiteralPiece, NumberFacts, StringValue};
use crate::domain::fact_notes::constants::LOADERS;
use crate::domain::literal_facts::constants::{NULL, STRING};
use crate::domain::literal_facts::types::Properties;
use crate::domain::model::types::TextBuffer;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;
use crate::domain::numeric_literals::interface::NumericLiterals as _;
use crate::domain::numeric_literals::service::NumericLiteralsService;
use ryo_language::TreeRead as _;

use crate::domain::node::types::SyntaxFile;
use crate::domain::syntax::constants::{
    BOOLEAN_SCALAR, BYTES_SCALAR, COMPLEX_SCALAR, ELLIPSIS_SCALAR, FLOAT_SCALAR, INTEGER_SCALAR,
};
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::{Interpolation, Kind};
use crate::domain::tokens::types::Token;
use ruff_python_ast::{
    AnyNodeRef, ArgOrKeyword, FStringPartRef, InterpolatedStringElement,
    InterpolatedStringElements, Number,
};
use ryo_language::{Flag, FloatBits, FloatBuffer, NameText, Position};
use std::fmt::Write as _;

/// The properties of a primitive literal of the kind named.
const fn known(kind: NameText<'static>, zero: Flag, empty: Flag, boolean: Flag) -> Properties {
    Properties {
        kind,
        zero,
        empty,
        boolean,
    }
}

/// Whether a float is zero, of either sign.
fn zero(bits: FloatBits) -> Flag {
    if u64::from(bits) << 1 == 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Raised when both flags are.
const fn both(first: Flag, second: Flag) -> Flag {
    match (first, second) {
        (Flag::Raised, Flag::Raised) => Flag::Raised,
        (Flag::Raised | Flag::Lowered, Flag::Raised | Flag::Lowered) => Flag::Lowered,
    }
}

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

/// Joins the literal elements of an f-string's or a t-string's part into `joined`; says whether one of them interpolates.
fn joined(elements: &InterpolatedStringElements, joined: &mut TextBuffer) -> Interpolation {
    for element in elements {
        match element {
            InterpolatedStringElement::Literal(literal) => joined.0.push_str(&literal.value),
            InterpolatedStringElement::Interpolation(_) => return Interpolation::Interpolates,
        }
    }
    Interpolation::Static
}

/// The `literal_facts` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LiteralFactsService;

impl LiteralFacts for LiteralFactsService {
    type Writer<'i, I: ryo_language::Instruments + 'i> = LiteralWriter<'i, I>;
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments,
    {
        LiteralWriter { instruments }
    }

    fn properties(&self, node: AnyNodeRef<'_>) -> Option<Properties> {
        let (no, yes) = (Flag::Lowered, Flag::Raised);
        if let AnyNodeRef::ExprStringLiteral(literal) = node {
            let empty = literal.value.iter().all(|part| part.value.is_empty());
            Some(known(
                NameText::from(STRING),
                no,
                if empty { yes } else { no },
                no,
            ))
        } else if let AnyNodeRef::ExprBytesLiteral(literal) = node {
            let empty = literal.value.iter().all(|part| part.value.is_empty());
            Some(known(
                NameText::from(BYTES_SCALAR),
                no,
                if empty { yes } else { no },
                no,
            ))
        } else if let AnyNodeRef::ExprNumberLiteral(literal) = node {
            match &literal.value {
                Number::Int(value) => Some(known(
                    NameText::from(INTEGER_SCALAR),
                    if value.as_u64() == Some(0) { yes } else { no },
                    no,
                    no,
                )),
                Number::Float(value) => Some(known(
                    NameText::from(FLOAT_SCALAR),
                    zero(FloatBits::from(value.to_bits())),
                    no,
                    no,
                )),
                Number::Complex { real, imag } => Some(known(
                    NameText::from(COMPLEX_SCALAR),
                    both(
                        zero(FloatBits::from(real.to_bits())),
                        zero(FloatBits::from(imag.to_bits())),
                    ),
                    no,
                    no,
                )),
            }
        } else if let AnyNodeRef::ExprBooleanLiteral(literal) = node {
            Some(known(
                NameText::from(BOOLEAN_SCALAR),
                no,
                no,
                if literal.value { yes } else { no },
            ))
        } else if matches!(node, AnyNodeRef::ExprNoneLiteral(_)) {
            Some(known(NameText::from(NULL), no, no, no))
        } else if matches!(node, AnyNodeRef::ExprEllipsisLiteral(_)) {
            Some(known(NameText::from(ELLIPSIS_SCALAR), no, no, no))
        } else {
            None
        }
    }

    fn number(
        &self,
        file: &SyntaxFile<'_>,
        id: Position,
        value: &mut TextBuffer,
    ) -> Option<NumberFacts> {
        let AnyNodeRef::ExprNumberLiteral(literal) = NodeService.semantic_node(file, id)? else {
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
                value
                    .0
                    .push_str(<&str>::from(ryo_language::Decoded::binary64_text(
                        &ryo_language::DecodedService,
                        bits,
                        &mut buffer,
                    )));
                Some(NumberFacts {
                    kind: NameText::from(FLOAT_SCALAR),
                    exact: exact(NodeService.written(file, id), bits),
                })
            }
            Number::Complex { .. } => None,
        }
    }

    fn string_value<'b>(
        &self,
        node: AnyNodeRef<'b>,
        buffer: &'b mut TextBuffer,
    ) -> Option<StringValue<'b>> {
        buffer.0.clear();
        if let AnyNodeRef::ExprStringLiteral(literal) = node {
            if literal.value.is_implicit_concatenated() {
                for part in &literal.value {
                    buffer.0.push_str(&part.value);
                }
                Some(StringValue::Known(NameText::from(buffer.0.as_str())))
            } else {
                Some(StringValue::Known(NameText::from(literal.value.to_str())))
            }
        } else if let AnyNodeRef::ExprFString(string) = node {
            for part in &string.value {
                let part_is = match part {
                    FStringPartRef::Literal(literal) => {
                        buffer.0.push_str(&literal.value);
                        Interpolation::Static
                    }
                    FStringPartRef::FString(formatted) => joined(&formatted.elements, buffer),
                };
                if part_is == Interpolation::Interpolates {
                    return Some(StringValue::Interpolated);
                }
            }
            Some(StringValue::Known(NameText::from(buffer.0.as_str())))
        } else if let AnyNodeRef::ExprTString(string) = node {
            for part in &string.value {
                if joined(&part.elements, buffer) == Interpolation::Interpolates {
                    return Some(StringValue::Interpolated);
                }
            }
            Some(StringValue::Known(NameText::from(buffer.0.as_str())))
        } else {
            None
        }
    }

    fn format_spec_value<'b>(
        &self,
        node: AnyNodeRef<'b>,
        buffer: &'b mut TextBuffer,
    ) -> Option<StringValue<'b>> {
        let AnyNodeRef::InterpolatedStringFormatSpec(spec) = node else {
            return None;
        };
        buffer.0.clear();
        // Every literal piece is read before the answer: a spec that interpolates anywhere holds no text a file states.
        let mut interpolates = Interpolation::Static;
        for element in &spec.elements {
            match element {
                InterpolatedStringElement::Literal(literal) => buffer.0.push_str(&literal.value),
                InterpolatedStringElement::Interpolation(_) => {
                    interpolates = Interpolation::Interpolates;
                }
            }
        }
        Some(match interpolates {
            Interpolation::Interpolates => StringValue::Interpolated,
            Interpolation::Static => StringValue::Known(NameText::from(buffer.0.as_str())),
        })
    }

    fn string_tokens(
        &self,
        file: &SyntaxFile<'_>,
        node: AnyNodeRef<'_>,
        tokens: &mut Vec<Position>,
    ) {
        tokens.clear();
        let AnyNodeRef::ExprStringLiteral(literal) = node else {
            return;
        };
        for part in &literal.value {
            let Some(part_id) = NodeService.id_of(part) else {
                continue;
            };
            tokens.extend(
                file.table
                    .children_of(NodeService.table_id(file.tree.segments, part_id))
                    .iter()
                    .copied()
                    .filter(|token| {
                        kind_of((file.table).kind_of(*token)) == Kind::Token(Token::String)
                    }),
            );
        }
    }

    fn specifier(&self, file: &SyntaxFile<'_>, id: Position) -> Flag {
        let arguments = (file.table).parent_of(id);
        let Some(AnyNodeRef::Arguments(typed)) = NodeService.semantic_node(file, arguments) else {
            return Flag::Lowered;
        };
        let call = (file.table).parent_of(arguments);
        let Some(AnyNodeRef::ExprCall(calling)) = NodeService.semantic_node(file, call) else {
            return Flag::Lowered;
        };
        let first = typed
            .iter_source_order()
            .next()
            .and_then(|argument| match argument {
                ArgOrKeyword::Arg(expression) => NodeService.id_of(expression),
                ArgOrKeyword::Keyword(keyword) => NodeService.id_of(keyword),
            });
        let loads = NodeService
            .id_of(calling.func.as_ref())
            .is_some_and(|callee| {
                LOADERS.contains(&<&str>::from(
                    NodeService.written(file, NodeService.table_id(file.tree.segments, callee)),
                ))
            });
        if first.map(|place| NodeService.table_id(file.tree.segments, place)) == Some(id) && loads {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn bytes_hex(&self, node: AnyNodeRef<'_>, hex: &mut TextBuffer) -> Option<()> {
        let AnyNodeRef::ExprBytesLiteral(literal) = node else {
            return None;
        };
        hex.0.clear();
        for byte in literal.value.bytes() {
            if write!(hex.0, "{byte:02x}").is_err() {
                return None;
            }
        }
        Some(())
    }

    fn fragments<'n>(&self, node: AnyNodeRef<'n>, mut on_piece: impl FnMut(LiteralPiece<'n>)) {
        let AnyNodeRef::ExprFString(string) = node else {
            return;
        };
        for part in &string.value {
            match part {
                FStringPartRef::Literal(literal) => {
                    if let Some(id) = NodeService.id_of(literal) {
                        on_piece(LiteralPiece {
                            id,
                            value: NameText::from(literal.value.as_ref()),
                        });
                    }
                }
                FStringPartRef::FString(formatted) => {
                    for element in &formatted.elements {
                        if let InterpolatedStringElement::Literal(literal) = element
                            && let Some(id) = NodeService.id_of(literal)
                        {
                            on_piece(LiteralPiece {
                                id,
                                value: NameText::from(literal.value.as_ref()),
                            });
                        }
                    }
                }
            }
        }
    }
}

impl<I: ryo_language::Instruments> super::interface::WriteLiteralFacts for LiteralWriter<'_, I> {
    fn bytes_literal_rows(
        &self,
        syntax: &SyntaxFile<'_>,
        owned: &[Position],
        hex: &mut TextBuffer,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::BytesLiteralRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LiteralWriter.bytes_literal_rows)
            )));
        for Numbered { id, node } in NodeService.nodes_of_kind(syntax, Kind::Node(Node::Constant)) {
            if LiteralFactsService.bytes_hex(node, hex).is_some() {
                rows.write(ryo_language::BytesLiteralRow {
                    occurrence: NodeService.node_cell(syntax, id),
                    owner: NodeService.node_cell(
                        syntax,
                        match owned.get(usize::from(NodeService.index_of(id))) {
                            Some(scope) => *scope,
                            None => crate::domain::model_lexical::constants::MODULE,
                        },
                    ),
                    hex_value: NodeService.word(words, NameText::from(hex.0.as_ref())),
                    file: syntax.file,
                    span: NodeService.span_at(syntax, id),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
    fn string_literal_rows(
        &self,
        syntax: &SyntaxFile<'_>,
        owned: &[Position],
        joined: &mut TextBuffer,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::StringLiteralRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LiteralWriter.string_literal_rows)
            )));
        let tree = syntax.tree;
        for kind in [Node::Constant, Node::JoinedStr, Node::TemplateStr] {
            for Numbered { id, node } in
                NodeService.semantic_nodes_of_kind(syntax, Kind::Node(kind))
            {
                let value = match LiteralFactsService.string_value(node, joined) {
                    Some(StringValue::Known(text)) => NodeService.word(words, text),
                    Some(StringValue::Interpolated) => {
                        UnresolvedNamesService.unknown(Unresolved::InterpolatedString)
                    }
                    None => continue,
                };
                rows.write(ryo_language::StringLiteralRow {
                    occurrence: NodeService.node_cell(syntax, id),
                    owner: NodeService.node_cell(
                        syntax,
                        NodeService
                            .place_of_id(tree, id)
                            .and_then(|place| owned.get(usize::from(NodeService.index_of(place))))
                            .map_or(crate::domain::model_lexical::constants::MODULE, |&scope| {
                                NodeService.table_id(tree.segments, scope)
                            }),
                    ),
                    value,
                    file: syntax.file,
                    span: NodeService.span_at(syntax, id),
                    import: LiteralFactsService.specifier(syntax, id),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
    fn interpolated_string_literal_rows(
        &self,
        syntax: &SyntaxFile<'_>,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::InterpolatedStringLiteralRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LiteralWriter.interpolated_string_literal_rows)
            )));
        for Numbered { id, node } in NodeService.nodes_of_kind(syntax, Kind::Node(Node::JoinedStr))
        {
            LiteralFactsService.fragments(node, |piece| {
                rows.write(ryo_language::InterpolatedStringLiteralRow {
                    id: NodeService.node_cell(syntax, piece.id),
                    owner: NodeService.node_cell(syntax, id),
                    value: NodeService.word(words, piece.value),
                    file: syntax.file,
                    span: NodeService.span_at(syntax, piece.id),
                });
            });
        }
        self.instruments.leave(start, &[]);
    }
    fn literal_properties_rows(
        &self,
        syntax: &SyntaxFile<'_>,
        memo: &mut crate::domain::model_names::types::FixedWords,
        words: &mut ryo_language::Dictionary,
        rows: &mut impl ryo_language::Rows<ryo_language::LiteralPropertiesRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LiteralWriter.literal_properties_rows)
            )));
        let tree = syntax.tree;
        let kind = kind_bits(Kind::Node(Node::Constant));
        for &id in (syntax.table).ids_of_kind(kind) {
            let Some(place) = NodeService.place_of_id(tree, id) else {
                continue;
            };
            if let Some(node) = tree.nodes.get(usize::from(NodeService.index_of(place)))
                && let Some(found) = LiteralFactsService.properties(*node)
            {
                rows.write(ryo_language::LiteralPropertiesRow {
                    id: NodeService.node_cell(syntax, id),
                    kind: ModelNamesService.fixed_word(words, memo, found.kind),
                    zero: found.zero,
                    empty: found.empty,
                    boolean: found.boolean,
                    file: syntax.file,
                    span: NodeService.span_at(syntax, id),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
}
