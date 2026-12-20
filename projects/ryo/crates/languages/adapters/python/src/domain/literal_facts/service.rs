//! The `literal_facts` service: value readers and batch writers over the literals of the parser's tree. Every answer comes from the parser's own
//! decoded payload except when inspecting a token envelope or comparing a float with its written digits.
use super::interface::{LiteralFactsServicePort, LiteralProjectionServicePort};
use super::types::{
    BytesHexOutcome, LiteralInputs, LiteralPiece, LiteralPropertiesMatch, Properties,
    RawFormatBodyMatch, StringValue, StringValueMatch,
};
use crate::domain::fact_notes::constants::LOADERS;
use crate::domain::literal_facts::constants::{NULL, STRING};
use crate::domain::model::types::TextBuffer;
use crate::domain::model_lexical::types::FoundNode;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::TokenPositions;
use crate::domain::node::types::{NodePosition, Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;
use crate::domain::raw_format::types::{RawFormatBody, RawFormatToken};
use crate::domain::syntax::constants::{
    BOOLEAN_SCALAR, BYTES_SCALAR, COMPLEX_SCALAR, ELLIPSIS_SCALAR, FLOAT_SCALAR, INTEGER_SCALAR,
};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Interpolation, Kind};
use crate::domain::tokens::types::Token;
use crate::domain::unresolved_names::types::Unresolved;
use ruff_python_ast::{
    AnyNodeRef, ArgOrKeyword, FStringPartRef, InterpolatedStringElement,
    InterpolatedStringElements, Number,
};
use ryo_language::BytesLiteralRow;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::InterpolatedStringLiteralRow;
use ryo_language::LiteralPropertiesRow;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::RowsServicePort as Rows;
use ryo_language::StringLiteralRow;
use ryo_language::author::concepts::decoded::types::FloatBits;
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

/// Decode AST payloads and project them into the caller's selected row destination.
#[derive(Clone)]
pub(super) struct LiteralFactsService<I, Source, Out = ()> {
    /// Observer selected for the walk.
    instruments: I,
    /// Literal inputs or a borrow of the owning reader for a single projection.
    worker: Source,
    /// Destination bound before a projection begins.
    rows: Out,
}
impl<Voc: NameBatchServicePort, I: Instruments, G: NodeServicePort>
    LiteralFactsService<I, LiteralInputs<G, Voc>>
{
    /// Bind one literal reader at worker admission.
    pub(super) const fn new(spelling: Voc, nodes: G, instruments: I) -> Self {
        Self {
            instruments,
            worker: LiteralInputs {
                syntax: nodes,
                vocabulary: spelling,
            },
            rows: (),
        }
    }
}
impl<Voc: NameBatchServicePort, I: Instruments, G: NodeServicePort> LiteralFactsServicePort
    for LiteralFactsService<I, LiteralInputs<G, Voc>>
{
    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Projection<'a, Out>
        = LiteralFactsService<&'a I, &'a Self, &'a mut Out>
    where
        Self: 'a,
        Out: 'a;
    fn properties(&self, node: AnyNodeRef<'_>) -> LiteralPropertiesMatch {
        let (no, yes) = (Flag::Lowered, Flag::Raised);
        if let AnyNodeRef::ExprStringLiteral(literal) = node {
            let empty = literal.value.iter().all(|part| part.value.is_empty());
            LiteralPropertiesMatch::Properties(known(
                NameText::from(STRING),
                no,
                if empty { yes } else { no },
                no,
            ))
        } else if let AnyNodeRef::ExprBytesLiteral(literal) = node {
            let empty = literal.value.iter().all(|part| part.value.is_empty());
            LiteralPropertiesMatch::Properties(known(
                NameText::from(BYTES_SCALAR),
                no,
                if empty { yes } else { no },
                no,
            ))
        } else if let AnyNodeRef::ExprNumberLiteral(literal) = node {
            LiteralPropertiesMatch::Properties(match &literal.value {
                Number::Int(value) => known(
                    NameText::from(INTEGER_SCALAR),
                    if value.as_u64() == Some(0) { yes } else { no },
                    no,
                    no,
                ),
                Number::Float(value) => known(
                    NameText::from(FLOAT_SCALAR),
                    zero(FloatBits::from(value.to_bits())),
                    no,
                    no,
                ),
                Number::Complex { real, imag } => known(
                    NameText::from(COMPLEX_SCALAR),
                    both(
                        zero(FloatBits::from(real.to_bits())),
                        zero(FloatBits::from(imag.to_bits())),
                    ),
                    no,
                    no,
                ),
            })
        } else if let AnyNodeRef::ExprBooleanLiteral(literal) = node {
            LiteralPropertiesMatch::Properties(known(
                NameText::from(BOOLEAN_SCALAR),
                no,
                no,
                if literal.value { yes } else { no },
            ))
        } else if matches!(node, AnyNodeRef::ExprNoneLiteral(_)) {
            LiteralPropertiesMatch::Properties(known(NameText::from(NULL), no, no, no))
        } else if matches!(node, AnyNodeRef::ExprEllipsisLiteral(_)) {
            LiteralPropertiesMatch::Properties(known(NameText::from(ELLIPSIS_SCALAR), no, no, no))
        } else {
            LiteralPropertiesMatch::NotPrimitiveLiteral
        }
    }

    fn string_value<'b>(
        &self,
        node: AnyNodeRef<'b>,
        buffer: &'b mut TextBuffer,
    ) -> StringValueMatch<'b> {
        buffer.0.clear();
        if let AnyNodeRef::ExprStringLiteral(literal) = node {
            if literal.value.is_implicit_concatenated() {
                for part in &literal.value {
                    buffer.0.push_str(&part.value);
                }
                StringValueMatch::Value(StringValue::Known(NameText::from(buffer.0.as_str())))
            } else {
                StringValueMatch::Value(StringValue::Known(NameText::from(literal.value.to_str())))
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
                    return StringValueMatch::Value(StringValue::Interpolated);
                }
            }
            StringValueMatch::Value(StringValue::Known(NameText::from(buffer.0.as_str())))
        } else if let AnyNodeRef::ExprTString(string) = node {
            for part in &string.value {
                if joined(&part.elements, buffer) == Interpolation::Interpolates {
                    return StringValueMatch::Value(StringValue::Interpolated);
                }
            }
            StringValueMatch::Value(StringValue::Known(NameText::from(buffer.0.as_str())))
        } else {
            StringValueMatch::NotString
        }
    }

    fn format_spec_value<'b>(
        &self,
        node: AnyNodeRef<'b>,
        buffer: &'b mut TextBuffer,
    ) -> StringValueMatch<'b> {
        let AnyNodeRef::InterpolatedStringFormatSpec(spec) = node else {
            return StringValueMatch::NotString;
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
        StringValueMatch::Value(match interpolates {
            Interpolation::Interpolates => StringValue::Interpolated,
            Interpolation::Static => StringValue::Known(NameText::from(buffer.0.as_str())),
        })
    }

    fn bytes_hex(&self, node: AnyNodeRef<'_>, hex: &mut TextBuffer) -> BytesHexOutcome {
        let AnyNodeRef::ExprBytesLiteral(literal) = node else {
            return BytesHexOutcome::NotBytesLiteral;
        };
        hex.0.clear();
        for byte in literal.value.bytes() {
            if write!(hex.0, "{byte:02x}").is_err() {
                return BytesHexOutcome::NotBytesLiteral;
            }
        }
        BytesHexOutcome::Written
    }
    fn raw_body<'a>(&self, RawFormatToken(token): RawFormatToken<'a>) -> RawFormatBodyMatch<'a> {
        let bytes = token.as_bytes();
        let prefix = usize::from(matches!(bytes.first(), Some(b'r' | b'R' | b'u' | b'U')));
        let Some(quoted) = token.get(prefix..) else {
            return RawFormatBodyMatch::NotOrdinaryString;
        };
        let Some(&quote) = quoted.as_bytes().first() else {
            return RawFormatBodyMatch::NotOrdinaryString;
        };
        if !matches!(quote, b'\'' | b'"') {
            return RawFormatBodyMatch::NotOrdinaryString;
        }
        let width = if quoted
            .as_bytes()
            .get(..3)
            .is_some_and(|first| first.iter().all(|byte| *byte == quote))
        {
            3
        } else {
            1
        };
        let Some(end) = quoted.len().checked_sub(width) else {
            return RawFormatBodyMatch::NotOrdinaryString;
        };
        if end < width
            || !quoted
                .as_bytes()
                .get(end..)
                .is_some_and(|tail| tail.iter().all(|byte| *byte == quote))
        {
            return RawFormatBodyMatch::NotOrdinaryString;
        }
        RawFormatBodyMatch::from(quoted.get(width..end).map(RawFormatBody))
    }

    fn string_tokens(
        &self,
        file: &SyntaxFile<'_>,
        node: AnyNodeRef<'_>,
        tokens: &mut TokenPositions,
    ) {
        tokens.0.clear();
        let AnyNodeRef::ExprStringLiteral(literal) = node else {
            return;
        };
        for part in &literal.value {
            let NodePosition::Present(part_id) = self.worker.syntax.id_of(part) else {
                continue;
            };
            tokens.0.extend(
                Element::from((
                    file.table,
                    self.worker.syntax.table_id(file.tree.segments, part_id),
                ))
                .children
                .iter()
                .copied()
                .filter(|token| {
                    syntax_types::kind_of(Element::from((file.table, *token)).kind)
                        == Kind::Token(Token::String)
                }),
            );
        }
    }

    fn specifier(&self, file: &SyntaxFile<'_>, id: Position) -> Flag {
        let arguments = Element::from((file.table, id)).parent;
        let FoundNode::Present(AnyNodeRef::Arguments(typed)) =
            self.worker.syntax.semantic_node(file, arguments)
        else {
            return Flag::Lowered;
        };
        let call = Element::from((file.table, arguments)).parent;
        let FoundNode::Present(AnyNodeRef::ExprCall(calling)) =
            self.worker.syntax.semantic_node(file, call)
        else {
            return Flag::Lowered;
        };
        let first = typed
            .iter_source_order()
            .next()
            .and_then(|argument| match argument {
                ArgOrKeyword::Arg(expression) => Option::from(self.worker.syntax.id_of(expression)),
                ArgOrKeyword::Keyword(keyword) => Option::from(self.worker.syntax.id_of(keyword)),
            });
        let loads =
            Option::from(self.worker.syntax.id_of(calling.func.as_ref())).is_some_and(|callee| {
                LOADERS.contains(&<&str>::from(self.worker.syntax.written(
                    file,
                    self.worker.syntax.table_id(file.tree.segments, callee),
                )))
            });
        if first.map(|place| self.worker.syntax.table_id(file.tree.segments, place)) == Some(id)
            && loads
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn fragments<'n>(&self, node: AnyNodeRef<'n>) -> impl Iterator<Item = LiteralPiece<'n>> {
        let parts = if let AnyNodeRef::ExprFString(string) = node {
            Some(&string.value)
        } else {
            None
        };
        parts.into_iter().flatten().flat_map(move |part| {
            let (plain, formatted) = match part {
                FStringPartRef::Literal(literal) => (Some(literal), None),
                FStringPartRef::FString(formatted) => (None, Some(formatted)),
            };
            let plain = plain.into_iter().filter_map(move |literal| {
                Some(LiteralPiece {
                    id: Option::from(self.worker.syntax.id_of(literal))?,
                    value: NameText::from(literal.value.as_ref()),
                })
            });
            plain.chain(
                formatted
                    .into_iter()
                    .flat_map(|value| &value.elements)
                    .filter_map(move |element| {
                        let InterpolatedStringElement::Literal(literal) = element else {
                            return None;
                        };
                        Some(LiteralPiece {
                            id: Option::from(self.worker.syntax.id_of(literal))?,
                            value: NameText::from(literal.value.as_ref()),
                        })
                    }),
            )
        })
    }
}
impl<'a, Out, I: Instruments, Worker: LiteralFactsServicePort<Recorder = I>>
    From<(&'a Worker, &'a mut Out)> for LiteralFactsService<&'a I, &'a Worker, &'a mut Out>
{
    fn from((worker, rows): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            instruments: worker.instruments(),
            worker,
            rows,
        }
    }
}
impl<Voc: NameBatchServicePort, I: Instruments, G: NodeServicePort, Out>
    LiteralProjectionServicePort<Out>
    for LiteralFactsService<&I, &LiteralFactsService<I, LiteralInputs<G, Voc>>, &mut Out>
{
    fn bytes_literal_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        owned: &[Position],
        hex: &mut TextBuffer,
        words: &mut Dictionary,
    ) where
        Out: Rows<BytesLiteralRow>,
    {
        let inputs = &self.worker.worker;
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(LiteralWriter.bytes_literal_rows)
        )));
        for Numbered { id, node } in inputs
            .syntax
            .nodes_of_kind(syntax, Kind::Node(Node::Constant))
        {
            if self.worker.bytes_hex(node, hex) == BytesHexOutcome::Written {
                self.rows.write(BytesLiteralRow {
                    occurrence: inputs.syntax.node_cell(syntax, id),
                    owner: inputs.syntax.node_cell(
                        syntax,
                        match owned.get(usize::from(inputs.syntax.index_of(id))) {
                            Some(scope) => *scope,
                            None => crate::domain::model_lexical::constants::MODULE,
                        },
                    ),
                    hex_value: inputs
                        .vocabulary
                        .word(words, NameText::from(hex.0.as_ref())),
                    file: syntax.file,
                    span: inputs.syntax.span_at(syntax, id),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
    fn string_literal_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        owned: &[Position],
        joined: &mut TextBuffer,
        words: &mut Dictionary,
    ) where
        Out: Rows<StringLiteralRow>,
    {
        let inputs = &self.worker.worker;
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(LiteralWriter.string_literal_rows)
        )));
        let tree = syntax.tree;
        for kind in [Node::Constant, Node::JoinedStr, Node::TemplateStr] {
            for Numbered { id, node } in inputs
                .syntax
                .semantic_nodes_of_kind(syntax, Kind::Node(kind))
            {
                let value = match self.worker.string_value(node, joined) {
                    StringValueMatch::Value(StringValue::Known(text)) => {
                        inputs.vocabulary.word(words, text)
                    }
                    StringValueMatch::Value(StringValue::Interpolated) => {
                        inputs.vocabulary.unknown(Unresolved::InterpolatedString)
                    }
                    StringValueMatch::NotString => continue,
                };
                self.rows.write(StringLiteralRow {
                    occurrence: inputs.syntax.node_cell(syntax, id),
                    owner: inputs.syntax.node_cell(
                        syntax,
                        Option::from(inputs.syntax.place_of_id(tree, id))
                            .and_then(|place| owned.get(usize::from(inputs.syntax.index_of(place))))
                            .map_or(crate::domain::model_lexical::constants::MODULE, |&scope| {
                                inputs.syntax.table_id(tree.segments, scope)
                            }),
                    ),
                    value,
                    file: syntax.file,
                    span: inputs.syntax.span_at(syntax, id),
                    import: self.worker.specifier(syntax, id),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
    fn interpolated_string_literal_rows(&mut self, syntax: &SyntaxFile<'_>, words: &mut Dictionary)
    where
        Out: Rows<InterpolatedStringLiteralRow>,
    {
        let inputs = &self.worker.worker;
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(LiteralWriter.interpolated_string_literal_rows)
        )));
        for Numbered { id, node } in inputs
            .syntax
            .nodes_of_kind(syntax, Kind::Node(Node::JoinedStr))
        {
            for piece in self.worker.fragments(node) {
                self.rows.write(InterpolatedStringLiteralRow {
                    id: inputs.syntax.node_cell(syntax, piece.id),
                    owner: inputs.syntax.node_cell(syntax, id),
                    value: inputs.vocabulary.word(words, piece.value),
                    file: syntax.file,
                    span: inputs.syntax.span_at(syntax, piece.id),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
    fn literal_properties_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        memo: &mut FixedWords,
        words: &mut Dictionary,
    ) where
        Out: Rows<LiteralPropertiesRow>,
    {
        let inputs = &self.worker.worker;
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(LiteralWriter.literal_properties_rows)
        )));
        let tree = syntax.tree;
        let kind = syntax_types::kind_bits(Kind::Node(Node::Constant));
        for &id in &(syntax.table)[kind] {
            let NodePosition::Present(place) = inputs.syntax.place_of_id(tree, id) else {
                continue;
            };
            if let Some(node) = tree.nodes.get(usize::from(inputs.syntax.index_of(place)))
                && let LiteralPropertiesMatch::Properties(found) = self.worker.properties(*node)
            {
                self.rows.write(LiteralPropertiesRow {
                    id: inputs.syntax.node_cell(syntax, id),
                    kind: inputs.vocabulary.fixed_word(words, memo, found.kind),
                    zero: found.zero,
                    empty: found.empty,
                    boolean: found.boolean,
                    file: syntax.file,
                    span: inputs.syntax.span_at(syntax, id),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
}
