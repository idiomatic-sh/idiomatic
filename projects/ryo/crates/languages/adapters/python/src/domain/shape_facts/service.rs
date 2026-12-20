//! Two nodes of a walked file have one shape when they are written
//! with the same structure: the same kind, the same payload (a name's spelling, a literal's decoded value, an interpolation's
//! conversion), the same operators and keywords, and children of the same shapes in the same fields; parentheses, delimiters and
//! trivia are no structure. A shape is a key of the engine's shape words, interned exactly; a class is named by its last member
//! in the file, and a node that holds a node with no shape has none.
use super::interface::ShapeFactsServicePort;
use super::types::{Pending, ShapeBuild, ShapeReading};
use crate::domain::expression_shapes::types::{ShapeToken, ShapeTokenMatch};
use crate::domain::extras::types::Extra;
use crate::domain::labels::types::Field;
use crate::domain::model::interface::ModelServicePort;
use ryo_language::TableOrdinal;

use crate::domain::model::types::KeyTableState;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{NodePosition, SyntaxFile};
use crate::domain::syntax::constants::{
    BOOLEAN_SCALAR, BYTES_SCALAR, COMPLEX_SCALAR, ELLIPSIS_SCALAR, FLOAT_SCALAR, INTEGER_SCALAR,
    INTERPOLATION_CONVERSION, INTERPOLATION_DEBUG, NONE_SCALAR, SCALAR_IMAGINARY, SCALAR_KIND,
    SCALAR_VALUE,
};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ruff_python_ast::{
    AnyNodeRef, FStringPartRef, InterpolatedStringElement, InterpolatedStringElements, Number,
};
use ryo_language::Count;
use ryo_language::Element;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::PropertyId;
use ryo_language::TokenText;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::author::concepts::keys::interface::KeysServicePort;
use ryo_language::author::concepts::keys::types::InternedKey;
use ryo_language::author::concepts::keys::types::ShapeWord;
use std::fmt::{Display, Result as FmtResult, Write as _};

/// The `shape_facts` concept's implementation.
#[derive(Debug)]
pub(super) struct ShapeFactsService<I, G, Voc, Q, K, M> {
    /// Resolves syntax properties on the current file.
    lookup: Q,
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Syntax node access selected by the provider.
    nodes: G,
    /// Worker-selected key index operations.
    keys: K,
    /// Selected table growth and refusal policy.
    model: M,
    /// Kit selected by the provider.
    instruments: I,
}
impl<
    K: KeysServicePort,
    M: ModelServicePort,
    Q: TreeLookup,
    Voc: NameBatchServicePort,
    I: Instruments,
    G: NodeServicePort,
> ShapeFactsService<I, G, Voc, Q, K, M>
{
    /// Bind one file pass at provider construction.
    #[must_use = "returns the bound expression pass"]
    pub(super) const fn new(
        lookup: Q,
        spelling: Voc,
        nodes: G,
        keys: K,
        model: M,
        instruments: I,
    ) -> Self {
        Self {
            lookup,
            spelling,
            nodes,
            keys,
            model,
            instruments,
        }
    }

    /// The class a node was found to have.
    fn class_of(&self, build: &ShapeBuild<'_>, id: Position) -> Option<Position> {
        build
            .index
            .classes
            .get(usize::from(self.nodes.index_of(id)))
            .copied()
            .flatten()
    }

    /// Appends a property of the node whose value is one of the language's fixed words.
    fn property(&self, build: &mut ShapeBuild<'_>, named: PropertyId, value: NameText<'_>) {
        let text = self.spelling.word(build.words, value);
        let _room = self.keys.push_key_word(
            &mut build.index.index,
            ShapeWord::Property {
                property: named,
                text,
            },
        );
    }

    /// Appends a property whose value is written out: a number's value, an interpolation's conversion.
    fn written_property(&self, build: &mut ShapeBuild<'_>, named: PropertyId, value: impl Display) {
        build.text.0.clear();
        // Writing into a `String` does not fail.
        let _written: FmtResult = write!(build.text.0, "{value}");
        let text = self
            .spelling
            .word(build.words, NameText::from(build.text.0.as_str()));
        let _room = self.keys.push_key_word(
            &mut build.index.index,
            ShapeWord::Property {
                property: named,
                text,
            },
        );
        build.text.0.clear();
    }

    /// Appends the payload the parser holds for a node: the kind and the value of a scalar, the debug text and the conversion of an
    /// interpolation. A node of any other kind holds none.
    fn payload(&self, build: &mut ShapeBuild<'_>, node: AnyNodeRef<'_>) {
        if let AnyNodeRef::ExprNumberLiteral(number) = node {
            match &number.value {
                Number::Int(integer) => {
                    self.property(build, SCALAR_KIND, NameText::from(INTEGER_SCALAR));
                    self.written_property(build, SCALAR_VALUE, integer);
                }
                Number::Float(float) => {
                    self.property(build, SCALAR_KIND, NameText::from(FLOAT_SCALAR));
                    self.written_property(build, SCALAR_VALUE, float.to_bits());
                }
                Number::Complex { real, imag } => {
                    self.property(build, SCALAR_KIND, NameText::from(COMPLEX_SCALAR));
                    self.written_property(build, SCALAR_VALUE, real.to_bits());
                    self.written_property(build, SCALAR_IMAGINARY, imag.to_bits());
                }
            }
        } else if let AnyNodeRef::ExprBooleanLiteral(boolean) = node {
            self.property(build, SCALAR_KIND, NameText::from(BOOLEAN_SCALAR));
            self.written_property(build, SCALAR_VALUE, boolean.value);
        } else if matches!(node, AnyNodeRef::ExprNoneLiteral(_)) {
            self.property(build, SCALAR_KIND, NameText::from(NONE_SCALAR));
        } else if matches!(node, AnyNodeRef::ExprEllipsisLiteral(_)) {
            self.property(build, SCALAR_KIND, NameText::from(ELLIPSIS_SCALAR));
        } else if let AnyNodeRef::ExprBytesLiteral(bytes) = node {
            self.property(build, SCALAR_KIND, NameText::from(BYTES_SCALAR));
            build.text.0.clear();
            for byte in bytes.value.bytes() {
                let _written: FmtResult = write!(build.text.0, "{byte:02x}");
            }
            let text = self
                .spelling
                .word(build.words, NameText::from(build.text.0.as_str()));
            let _room = self.keys.push_key_word(
                &mut build.index.index,
                ShapeWord::Property {
                    property: SCALAR_VALUE,
                    text,
                },
            );
            build.text.0.clear();
        } else if let AnyNodeRef::InterpolatedElement(interpolation) = node {
            if let Some(debug) = &interpolation.debug_text {
                let mut spelled = debug.as_str().chars().peekable();
                build.text.0.clear();
                while let Some(character) = spelled.next() {
                    if character == '\r' {
                        let _line_feed = spelled.next_if_eq(&'\n');
                        build.text.0.push('\n');
                    } else {
                        build.text.0.push(character);
                    }
                }
                let text = self
                    .spelling
                    .word(build.words, NameText::from(build.text.0.as_str()));
                let _room = self.keys.push_key_word(
                    &mut build.index.index,
                    ShapeWord::Property {
                        property: INTERPOLATION_DEBUG,
                        text,
                    },
                );
                build.text.0.clear();
            }
            if let Some(conversion) = interpolation.conversion.to_char() {
                self.written_property(build, INTERPOLATION_CONVERSION, conversion);
            }
        } else {
            // Other node kinds carry no scalar or interpolation payload.
        }
    }

    /// Appends the literal text that waits in the buffer, if any, as one piece.
    fn flush(&self, build: &mut ShapeBuild<'_>, pending: &mut Pending) {
        if *pending == Pending::Text {
            let text = self
                .spelling
                .word(build.words, NameText::from(build.text.0.as_str()));
            let _room = self
                .keys
                .push_key_word(&mut build.index.index, ShapeWord::Literal(text));
            build.text.0.clear();
            *pending = Pending::Nothing;
        }
    }

    /// Appends the literal pieces and the interpolations of an f-string, a t-string or a format spec: adjacent literal pieces are one
    /// piece, and an interpolation is a child of the string whatever part of it holds it.
    fn segments(
        &self,
        build: &mut ShapeBuild<'_>,
        elements: &InterpolatedStringElements,
        pending: &mut Pending,
    ) {
        for element in elements {
            match element {
                InterpolatedStringElement::Literal(literal) => {
                    build.text.0.push_str(&literal.value);
                    *pending = Pending::Text;
                }
                InterpolatedStringElement::Interpolation(_) => {
                    self.flush(build, pending);
                    if let NodePosition::Present(id) = self.nodes.id_of(element)
                        && let Some(class) = self.class_of(build, id)
                    {
                        let _room = self.keys.push_key_word(
                            &mut build.index.index,
                            ShapeWord::Child {
                                field: self.nodes.field_code(Field::Values),
                                child: class,
                            },
                        );
                    }
                }
            }
        }
    }

    /// Appends what a name or a string is by its value, not by its children: a name's spelling as the language reads it, a string's
    /// decoded text; a scalar is its payload alone. Answers how `node` is read.
    fn valued(&self, build: &mut ShapeBuild<'_>, node: AnyNodeRef<'_>) -> ShapeReading {
        let mut pending = Pending::Nothing;
        build.text.0.clear();
        let name = if let AnyNodeRef::ExprName(name) = node {
            Some(name.id.as_str())
        } else if let AnyNodeRef::Identifier(identifier) = node {
            Some(identifier.id.as_str())
        } else if let AnyNodeRef::ExprStringLiteral(string) = node {
            for part in &string.value {
                build.text.0.push_str(&part.value);
            }
            pending = Pending::Text;
            None
        } else if let AnyNodeRef::InterpolatedStringLiteralElement(literal) = node {
            build.text.0.push_str(&literal.value);
            pending = Pending::Text;
            None
        } else if let AnyNodeRef::ExprFString(string) = node {
            for part in &string.value {
                match part {
                    FStringPartRef::Literal(literal) => {
                        build.text.0.push_str(&literal.value);
                        pending = Pending::Text;
                    }
                    FStringPartRef::FString(formatted) => {
                        self.segments(build, &formatted.elements, &mut pending);
                    }
                }
            }
            None
        } else if let AnyNodeRef::ExprTString(string) = node {
            for part in &string.value {
                self.segments(build, &part.elements, &mut pending);
            }
            None
        } else if let AnyNodeRef::InterpolatedStringFormatSpec(spec) = node {
            self.segments(build, &spec.elements, &mut pending);
            None
        } else if matches!(
            node,
            AnyNodeRef::ExprBytesLiteral(_)
                | AnyNodeRef::ExprNumberLiteral(_)
                | AnyNodeRef::ExprBooleanLiteral(_)
                | AnyNodeRef::ExprNoneLiteral(_)
                | AnyNodeRef::ExprEllipsisLiteral(_)
        ) {
            None
        } else {
            return ShapeReading::ByChildren;
        };
        if let Some(spelling) = name {
            let text = self.spelling.word(build.words, NameText::from(spelling));
            let _room = self
                .keys
                .push_key_word(&mut build.index.index, ShapeWord::Identifier(text));
        }
        self.flush(build, &mut pending);
        ShapeReading::ByValue
    }

    /// Appends the children of a node in the order they are written: a node child by its field and its class, an operator or a
    /// keyword by its kind and its text. The arguments of a call are read positional first, then by keyword.
    fn children(
        &self,
        file: &SyntaxFile<'_>,
        build: &mut ShapeBuild<'_>,
        id: Position,
        kind: Kind,
    ) {
        let listed = Element::from((file.table, id)).children;
        if kind == Kind::Extra(Extra::CallArguments) {
            for wanted in [Field::Args, Field::Keywords] {
                for child in listed {
                    if let NodePosition::Present(place) = self.nodes.place_of_id(file.tree, *child)
                        && Element::from((file.table, *child)).field
                            == self.nodes.field_code(wanted)
                        && let Some(class) = self.class_of(build, place)
                    {
                        let _room = self.keys.push_key_word(
                            &mut build.index.index,
                            ShapeWord::Child {
                                field: self.nodes.field_code(wanted),
                                child: class,
                            },
                        );
                    }
                }
            }
            return;
        }
        for child in listed {
            let bits = Element::from((file.table, *child)).kind;
            if let NodePosition::Present(place) = self.nodes.place_of_id(file.tree, *child) {
                if let Some(class) = self.class_of(build, place) {
                    let field = Element::from((file.table, *child)).field;
                    let _room = self.keys.push_key_word(
                        &mut build.index.index,
                        ShapeWord::Child {
                            field,
                            child: class,
                        },
                    );
                }
            } else if let Kind::Token(token) = syntax_types::kind_of(bits)
                && matches!(self.shape_token(token), ShapeTokenMatch::Token(_))
            {
                let spelling = match self.lookup.decoded_of(file.table, *child) {
                    TokenText::Decoded(decoded) => decoded,
                    TokenText::AsWritten => self.nodes.written(file, *child),
                };
                let text = self.spelling.word(build.words, spelling);
                let _room = self.keys.push_key_word(
                    &mut build.index.index,
                    ShapeWord::Token { kind: bits, text },
                );
            } else {
                // A delimiter or trivia: no structure.
            }
        }
    }
}

impl<
    K: KeysServicePort,
    M: ModelServicePort,
    Q: TreeLookup,
    Voc: NameBatchServicePort,
    I: Instruments,
    G: NodeServicePort,
> ShapeFactsServicePort for ShapeFactsService<I, G, Voc, Q, K, M>
{
    /// Operators are meaningful; separators, redundant parentheses and lexical trivia are not.
    fn shape_token(&self, token: Token) -> ShapeTokenMatch {
        ShapeTokenMatch::from(
            matches!(
                token,
                Token::Name
                    | Token::Plus
                    | Token::Minus
                    | Token::Star
                    | Token::Slash
                    | Token::Vbar
                    | Token::Amper
                    | Token::Less
                    | Token::Greater
                    | Token::Percent
                    | Token::Eqequal
                    | Token::Notequal
                    | Token::Lessequal
                    | Token::Greaterequal
                    | Token::Tilde
                    | Token::Circumflex
                    | Token::Leftshift
                    | Token::Rightshift
                    | Token::Doublestar
                    | Token::Doubleslash
                    | Token::At
                    | Token::Ellipsis
            )
            .then_some(ShapeToken(token)),
        )
    }

    fn shapes(&self, file: &SyntaxFile<'_>, build: &mut ShapeBuild<'_>) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ShapeFactsService.shapes)
        )));
        self.keys.clear_keys(&mut build.index.index);
        if self
            .model
            .prepare_key_table(build.index, Count::from(file.tree.nodes.len()))
            == KeyTableState::Partial
        {
            self.instruments.leave(mark, &[]);
            return;
        }
        for (id, node) in file.tree.nodes.iter().enumerate().rev() {
            let at = self.nodes.table_id(
                file.tree.segments,
                Position::from(TableOrdinal::from_index(id).0),
            );
            let bits = Element::from((file.table, at)).kind;
            let kind = syntax_types::kind_of(bits);
            let whole = kind != Kind::Extra(Extra::IpyEscapeCommand)
                && Element::from((file.table, at))
                    .children
                    .iter()
                    .all(|child| {
                        Option::from(self.nodes.place_of_id(file.tree, *child))
                            .is_none_or(|place| self.class_of(build, place).is_some())
                    });
            if !whole {
                continue;
            }
            let _room = self
                .keys
                .push_key_word(&mut build.index.index, ShapeWord::Kind(bits));
            self.payload(build, *node);
            if self.valued(build, *node) == ShapeReading::ByChildren {
                self.children(file, build, at, kind);
            }
            let InternedKey::Representative(class) =
                self.keys.intern_key(&mut build.index.index, at)
            else {
                self.model.refuse_key_table(build.index);
                break;
            };
            if let Some(slot) = build.index.classes.get_mut(id) {
                *slot = Some(class);
            }
        }
        self.instruments.leave(mark, &[]);
    }
}
