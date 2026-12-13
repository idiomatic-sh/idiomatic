//! The `literal_facts` service: value readers and batch writers over the literals of the parser's tree. Every answer comes from the parser's own
//! decoded payload (a number's value, a string's parts), never from reading the source spelling again; only the exactness of a
//! float compares the digits written with the value.
//! Writer point names stay stable for replay across changes to service ownership.

use super::interface::{LiteralFacts, LiteralValues, PrimitiveProperties};

use crate::domain::node_projection::types::Numbered;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::unresolved_names::types::Unresolved;

use super::types::{LiteralPiece, StringValue};
use crate::domain::fact_notes::constants::LOADERS;
use crate::domain::literal_facts::constants::{NULL, STRING};
use crate::domain::literal_facts::types::Properties;
use crate::domain::model::types::TextBuffer;
use ryo_language::TreeRead as _;

use crate::domain::node_projection::types::SyntaxFile;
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
use ryo_language::{Flag, FloatBits, NameText, Position};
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

impl<I, N, W, U> PrimitiveProperties for LiteralFactsService<I, N, W, U> {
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
}

impl<I, N, W, U> LiteralValues for LiteralFactsService<I, N, W, U> {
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
}

/// The `literal_facts` implementation.
#[derive(Debug)]
pub(crate) struct LiteralFactsService<I, N, W, U> {
    /// Syntax positions and projections.
    nodes: N,
    /// Fixed relation words.
    names: W,
    /// Unknown literal values.
    unresolved: U,

    /// Provider's kit.
    instruments: I,
}

impl<I: ryo_language::Instruments, N, W, U> LiteralFactsService<I, N, W, U> {
    /// Bind the literal readers for this worker.
    pub(crate) const fn new(nodes: N, names: W, unresolved: U, instruments: I) -> Self {
        Self {
            nodes,
            names,
            unresolved,
            instruments,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    N: crate::domain::node_projection::interface::IndexNodes
        + crate::domain::node_projection::interface::NodePositions
        + crate::domain::node_projection::interface::NodeWords
        + crate::domain::node_projection::interface::NodeRows
        + crate::domain::node_projection::interface::NodeIdentity
        + crate::domain::node_projection::interface::SemanticNodes,
    W: crate::domain::model_names::interface::ModelNames,
    U: crate::domain::unresolved_names::interface::UnresolvedNames,
> LiteralFacts for LiteralFactsService<I, N, W, U>
{
    fn string_tokens(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        node: AnyNodeRef<'_>,
        tokens: &mut Vec<Position>,
    ) {
        tokens.clear();
        let AnyNodeRef::ExprStringLiteral(literal) = node else {
            return;
        };
        for part in &literal.value {
            let Some(part_id) = self.nodes.id_of(part) else {
                continue;
            };
            tokens.extend(
                file.table
                    .children_of(self.nodes.table_id(file.tree.segments, part_id))
                    .iter()
                    .copied()
                    .filter(|token| {
                        kind_of((file.table).kind_of(*token)) == Kind::Token(Token::String)
                    }),
            );
        }
    }

    fn specifier(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: Position,
    ) -> Flag {
        let arguments = (file.table).parent_of(id);
        let Some(AnyNodeRef::Arguments(typed)) = self.nodes.semantic_node(file, arguments) else {
            return Flag::Lowered;
        };
        let call = (file.table).parent_of(arguments);
        let Some(AnyNodeRef::ExprCall(calling)) = self.nodes.semantic_node(file, call) else {
            return Flag::Lowered;
        };
        let first = typed
            .iter_source_order()
            .next()
            .and_then(|argument| match argument {
                ArgOrKeyword::Arg(expression) => self.nodes.id_of(expression),
                ArgOrKeyword::Keyword(keyword) => self.nodes.id_of(keyword),
            });
        let loads = self
            .nodes
            .id_of(calling.func.as_ref())
            .is_some_and(|callee| {
                LOADERS.contains(&<&str>::from(
                    self.nodes
                        .written(file, self.nodes.table_id(file.tree.segments, callee)),
                ))
            });
        if first.map(|place| self.nodes.table_id(file.tree.segments, place)) == Some(id) && loads {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn fragments<'n>(&self, node: AnyNodeRef<'n>, mut on_piece: impl FnMut(LiteralPiece<'n>)) {
        let AnyNodeRef::ExprFString(string) = node else {
            return;
        };
        for part in &string.value {
            match part {
                FStringPartRef::Literal(literal) => {
                    if let Some(id) = self.nodes.id_of(literal) {
                        on_piece(LiteralPiece {
                            id,
                            value: NameText::from(literal.value.as_ref()),
                        });
                    }
                }
                FStringPartRef::FString(formatted) => {
                    for element in &formatted.elements {
                        if let InterpolatedStringElement::Literal(literal) = element
                            && let Some(id) = self.nodes.id_of(literal)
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

impl<
    I: ryo_language::Instruments,
    N: crate::domain::node_projection::interface::IndexNodes
        + crate::domain::node_projection::interface::NodePositions
        + crate::domain::node_projection::interface::NodeWords
        + crate::domain::node_projection::interface::NodeRows
        + crate::domain::node_projection::interface::NodeIdentity
        + crate::domain::node_projection::interface::SemanticNodes,
    W: crate::domain::model_names::interface::ModelNames,
    U: crate::domain::unresolved_names::interface::UnresolvedNames,
> super::interface::WriteLiteralFacts for LiteralFactsService<I, N, W, U>
{
    fn bytes_literal_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        owned: &[Position],
        hex: &mut TextBuffer,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::BytesLiteralRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LiteralWriter.bytes_literal_rows)
            )));
        for Numbered { id, node } in self.nodes.nodes_of_kind(syntax, Kind::Node(Node::Constant)) {
            if self.bytes_hex(node, hex).is_some() {
                rows.write(ryo_language::BytesLiteralRow {
                    occurrence: self.nodes.node_cell(syntax, id),
                    owner: self.nodes.node_cell(
                        syntax,
                        match owned.get(usize::from(self.nodes.index_of(id))) {
                            Some(scope) => *scope,
                            None => crate::domain::model_lexical::constants::MODULE,
                        },
                    ),
                    hex_value: self.nodes.word(words, NameText::from(hex.0.as_ref())),
                    file: syntax.file,
                    span: self.nodes.span_at(syntax, id),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
    fn string_literal_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        owned: &[Position],
        joined: &mut TextBuffer,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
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
            for Numbered { id, node } in self.nodes.semantic_nodes_of_kind(syntax, Kind::Node(kind))
            {
                let value = match self.string_value(node, joined) {
                    Some(StringValue::Known(text)) => self.nodes.word(words, text),
                    Some(StringValue::Interpolated) => {
                        self.unresolved.unknown(Unresolved::InterpolatedString)
                    }
                    None => continue,
                };
                rows.write(ryo_language::StringLiteralRow {
                    occurrence: self.nodes.node_cell(syntax, id),
                    owner: self.nodes.node_cell(
                        syntax,
                        self.nodes
                            .place_of_id(tree, id)
                            .and_then(|place| owned.get(usize::from(self.nodes.index_of(place))))
                            .map_or(crate::domain::model_lexical::constants::MODULE, |&scope| {
                                self.nodes.table_id(tree.segments, scope)
                            }),
                    ),
                    value,
                    file: syntax.file,
                    span: self.nodes.span_at(syntax, id),
                    import: self.specifier(syntax, id),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
    fn interpolated_string_literal_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::InterpolatedStringLiteralRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LiteralWriter.interpolated_string_literal_rows)
            )));
        for Numbered { id, node } in self
            .nodes
            .nodes_of_kind(syntax, Kind::Node(Node::JoinedStr))
        {
            self.fragments(node, |piece| {
                rows.write(ryo_language::InterpolatedStringLiteralRow {
                    id: self.nodes.node_cell(syntax, piece.id),
                    owner: self.nodes.node_cell(syntax, id),
                    value: self.nodes.word(words, piece.value),
                    file: syntax.file,
                    span: self.nodes.span_at(syntax, piece.id),
                });
            });
        }
        self.instruments.leave(start, &[]);
    }
    fn literal_properties_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        memo: &mut crate::domain::model_names::types::FixedWords,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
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
            let Some(place) = self.nodes.place_of_id(tree, id) else {
                continue;
            };
            if let Some(node) = tree.nodes.get(usize::from(self.nodes.index_of(place)))
                && let Some(found) = self.properties(*node)
            {
                rows.write(ryo_language::LiteralPropertiesRow {
                    id: self.nodes.node_cell(syntax, id),
                    kind: self.names.fixed_word(words, memo, found.kind),
                    zero: found.zero,
                    empty: found.empty,
                    boolean: found.boolean,
                    file: syntax.file,
                    span: self.nodes.span_at(syntax, id),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }
}
