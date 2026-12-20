//! Worker service implementing `WalkedValuesServicePort` over a walked JSON syntax tree.
use super::interface::WalkedValuesServicePort;
use super::types::{ElementValueKind, MemberValue};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{
    DecodedToken, ElementText, JsonFile, JsonSyntax, Modelled, ModelledFile,
};
use crate::domain::model::types::{Counted, JsonModel};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{
    BLOCK_COMMENT_CLOSE, BLOCK_COMMENT_OPEN, DECIMAL, LINE_COMMENT_OPEN,
};
use crate::domain::syntax::types::{Keyness, Kind, Valueness};
use crate::domain::tokens::types::Token;
use ryo_language::Dictionary;
use ryo_language::FileSummary;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::MappingKind;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::TableOrdinal;
use ryo_language::ValueKind;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::author::concepts::decoded::types::FloatBuffer;

/// Interprets JSON values and builds container ordinals on demand.
#[derive(Clone, Debug)]
pub(super) struct WalkedValuesService<I, V, D> {
    /// Measurements for the worker.
    instruments: I,
    /// Syntax lookups and interning.
    view: V,
    /// Canonical binary64 spelling.
    decoded: D,
}

impl<I: Instruments, V, D> WalkedValuesService<I, V, D> {
    /// Bind the collaborators selected by the provider.
    pub(super) const fn new(instruments: I, view: V, decoded: D) -> Self {
        Self {
            instruments,
            view,
            decoded,
        }
    }
}

impl<I, V, D> WalkedValuesServicePort<I> for WalkedValuesService<I, V, D>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    D: Decoded + Clone + Send + Sync + 'static,
{
    fn modelled<'a>(&self, file: &'a mut JsonFile<'_>) -> ModelledFile<'a> {
        let syntax = file.syntax;
        if file.modelled == Modelled::Waiting {
            self.places(&syntax, file.model);
            file.modelled = Modelled::Done;
        }
        ModelledFile {
            model: &*file.model,
            syntax,
        }
    }

    fn value_kind(&self, syntax: &JsonSyntax<'_>, at: Position) -> ElementValueKind {
        match self.view.kind(syntax, at) {
            Kind::Token(Token::String) => ElementValueKind::Value(ValueKind::String),
            Kind::Token(Token::Number) => ElementValueKind::Value(
                if self.view.written(syntax, at).0.contains(['.', 'e', 'E']) {
                    ValueKind::Float
                } else {
                    ValueKind::Integer
                },
            ),
            Kind::Token(Token::True | Token::False) => ElementValueKind::Value(ValueKind::Boolean),
            Kind::Token(Token::Null) => ElementValueKind::Value(ValueKind::Null),
            Kind::Node(Node::Array) => ElementValueKind::Value(ValueKind::Sequence),
            Kind::Node(Node::Object) => ElementValueKind::Value(ValueKind::InlineMapping),
            Kind::Node(Node::JsonText | Node::Member)
            | Kind::Token(
                Token::BeginArray
                | Token::BeginObject
                | Token::EndArray
                | Token::EndObject
                | Token::NameSeparator
                | Token::ValueSeparator
                | Token::Ws,
            )
            | Kind::Extra(Extra::Error | Extra::LineComment | Extra::BlockComment) => {
                ElementValueKind::NotValue
            }
        }
    }

    fn keyness(&self, syntax: &JsonSyntax<'_>, at: Position) -> Keyness {
        let member = self.view.parent(syntax, at);
        if self.view.kind(syntax, member) == Kind::Node(Node::Member)
            && self.child_of_kind(syntax, member, Kind::Token(Token::String)) == Some(at)
        {
            Keyness::Key
        } else {
            Keyness::Other
        }
    }

    fn value_of(&self, syntax: &JsonSyntax<'_>, member: Position) -> MemberValue {
        self.view
            .children(syntax, member)
            .iter()
            .copied()
            .rfind(|child| Valueness::from(self.view.kind(syntax, *child)) == Valueness::Value)
            .map_or(MemberValue::Absent, MemberValue::Present)
    }

    fn holder(&self, syntax: &JsonSyntax<'_>, container: Position) -> Position {
        let above = self.view.parent(syntax, container);
        match self.view.kind(syntax, above) {
            Kind::Node(Node::JsonText) => above,
            Kind::Node(Node::Member) => self
                .child_of_kind(syntax, above, Kind::Token(Token::String))
                .unwrap_or(container),
            Kind::Node(Node::Object | Node::Array) | Kind::Token(_) | Kind::Extra(_) => container,
        }
    }

    fn mapping_id(&self, syntax: &JsonSyntax<'_>, object: Position) -> Position {
        let above = self.view.parent(syntax, object);
        if self.view.kind(syntax, above) == Kind::Node(Node::JsonText) {
            above
        } else {
            object
        }
    }

    fn mapping_kind(&self, syntax: &JsonSyntax<'_>, object: Position) -> MappingKind {
        match self.view.kind(syntax, self.view.parent(syntax, object)) {
            Kind::Node(Node::JsonText) => MappingKind::Standard,
            Kind::Node(Node::Array) => MappingKind::SequenceMember,
            Kind::Node(Node::Object | Node::Member) | Kind::Token(_) | Kind::Extra(_) => {
                MappingKind::Inline
            }
        }
    }

    fn spanned(&self, syntax: &JsonSyntax<'_>, words: &mut Dictionary, at: Position) -> Symbol {
        self.view.word(words, self.view.written(syntax, at))
    }

    fn decoded_name(
        &self,
        syntax: &JsonSyntax<'_>,
        words: &mut Dictionary,
        at: Position,
    ) -> Symbol {
        match self.view.decoded(syntax, at) {
            DecodedToken::Recorded(text) => self.view.word(words, ElementText(text.0)),
            DecodedToken::Unrecorded => self.spanned(syntax, words, at),
        }
    }

    fn said(&self, syntax: &JsonSyntax<'_>, words: &mut Dictionary, at: Position) -> Symbol {
        if self.view.kind(syntax, at) == Kind::Token(Token::String) {
            match self.view.decoded(syntax, at) {
                DecodedToken::Recorded(text) => self.view.word(words, ElementText(text.0)),
                DecodedToken::Unrecorded => Symbol::NO_SYMBOL,
            }
        } else {
            Symbol::NO_SYMBOL
        }
    }

    fn boolean(&self, syntax: &JsonSyntax<'_>, at: Position) -> Flag {
        if self.view.kind(syntax, at) == Kind::Token(Token::True) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn integer(&self, syntax: &JsonSyntax<'_>, at: Position) -> Integer {
        // The integer column is zero for non-integers and for magnitudes
        // outside the column's signed range. The raw number remains available.
        if self.value_kind(syntax, at) == ElementValueKind::Value(ValueKind::Integer)
            && let Ok(value) = self.view.written(syntax, at).0.parse::<i64>()
        {
            return Integer::from(value);
        }
        Integer::from(0_i64)
    }

    fn float(&self, syntax: &JsonSyntax<'_>, words: &mut Dictionary, at: Position) -> Symbol {
        if self.value_kind(syntax, at) != ElementValueKind::Value(ValueKind::Float) {
            return Symbol::NO_SYMBOL;
        }
        let Ok(number) = self.view.written(syntax, at).0.parse::<f64>() else {
            return Symbol::NO_SYMBOL;
        };
        let bits = FloatBits::from_le_bytes(number.to_bits().to_le_bytes());
        let mut buffer = FloatBuffer::default();
        let shown = self.decoded.binary64_text(bits, &mut buffer);
        self.view.word(words, ElementText(<&str>::from(shown)))
    }

    fn radix(&self, syntax: &JsonSyntax<'_>, at: Position) -> Integer {
        Integer::from(
            if self.value_kind(syntax, at) == ElementValueKind::Value(ValueKind::Integer) {
                DECIMAL
            } else {
                0_i64
            },
        )
    }

    fn comment_text(
        &self,
        syntax: &JsonSyntax<'_>,
        words: &mut Dictionary,
        at: Position,
    ) -> Symbol {
        let text = self.view.written(syntax, at).0;
        let inside = match self.view.kind(syntax, at) {
            Kind::Extra(Extra::BlockComment) => text
                .strip_prefix(BLOCK_COMMENT_OPEN)
                .map(|rest| rest.strip_suffix(BLOCK_COMMENT_CLOSE).unwrap_or(rest)),
            Kind::Extra(Extra::LineComment) => text.strip_prefix(LINE_COMMENT_OPEN),
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(Extra::Error) => None,
        };
        self.view
            .word(words, inside.map_or_else(ElementText::default, ElementText))
    }

    fn place(&self, model: &JsonModel, at: Position) -> Integer {
        model
            .places
            .get(usize::try_from(u32::from(at)).unwrap_or(usize::MAX))
            .copied()
            .unwrap_or_else(|| Integer::from(0_i64))
    }

    fn mapping_ordinal(
        &self,
        syntax: &JsonSyntax<'_>,
        model: &JsonModel,
        object: Position,
    ) -> Integer {
        if self.view.kind(syntax, self.view.parent(syntax, object)) == Kind::Node(Node::Array) {
            self.place(model, object)
        } else {
            Integer::from(0_i64)
        }
    }
}

impl<I, V, D> WalkedValuesService<I, V, D>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
{
    /// The first child of `at` of `wanted` kind.
    fn child_of_kind(
        &self,
        syntax: &JsonSyntax<'_>,
        at: Position,
        wanted: Kind,
    ) -> Option<Position> {
        self.view
            .children(syntax, at)
            .iter()
            .copied()
            .find(|child| self.view.kind(syntax, *child) == wanted)
    }

    /// Populate container ordinals on first demand.
    fn places(&self, syntax: &JsonSyntax<'_>, model: &mut JsonModel) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FileViews.places)
        )));
        let count = usize::from(FileSummary::from(syntax.table).elements);
        model.places.clear();
        model.places.resize(count, Integer::from(0_i64));
        for id in 0..TableOrdinal::from_index(count).0 {
            let container = Position::from(id);
            let counting = match self.view.kind(syntax, container) {
                Kind::Node(Node::Object) => Counted::Members,
                Kind::Node(Node::Array) => Counted::Values,
                Kind::Node(Node::JsonText | Node::Member) | Kind::Token(_) | Kind::Extra(_) => {
                    continue;
                }
            };
            let mut next = 0_i64;
            for &child in self.view.children(syntax, container) {
                let counts = match counting {
                    Counted::Members => self.view.kind(syntax, child) == Kind::Node(Node::Member),
                    Counted::Values => {
                        Valueness::from(self.view.kind(syntax, child)) == Valueness::Value
                    }
                };
                if counts
                    && let Some(slot) = model
                        .places
                        .get_mut(usize::try_from(u32::from(child)).unwrap_or(usize::MAX))
                {
                    *slot = Integer::from(next);
                    next += 1_i64;
                }
            }
        }
        self.instruments.leave(mark, &[]);
    }
}
