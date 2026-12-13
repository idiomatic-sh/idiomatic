//! Service implementing `WalkedValues` over a walked JSON syntax tree.

use super::interface::WalkedValues;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::{ElementText, JsonFile, JsonSyntax, Modelled, ModelledFile};
use crate::domain::model::types::{Counted, JsonModel};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{
    BLOCK_COMMENT_CLOSE, BLOCK_COMMENT_OPEN, DECIMAL, LINE_COMMENT_OPEN,
};
use crate::domain::syntax::interface::Syntax;
use crate::domain::syntax::types::{Keyness, Kind, Valueness};
use crate::domain::tokens::types::Token;
use ryo_language::{
    Decoded, Dictionary, Flag, FloatBits, FloatBuffer, Integer, MappingKind, NO_SYMBOL, Position,
    Symbol, TreeRead as _, ValueKind,
};

/// Computes relation cells and lazy container ordinals for the linked walk.
#[derive(Debug)]
pub(crate) struct WalkedValuesService<V, D, I, G> {
    /// File operations chosen by the walk.
    view: V,
    /// Number formatting.
    decode: D,
    /// Same grammar that assigns value fields when writing.
    grammar: G,
    /// Measures the first request for container ordinals.
    instruments: I,
}

impl<V: FileView, D: Decoded, I: ryo_language::Instruments, G: Syntax>
    WalkedValuesService<V, D, I, G>
{
    /// Bind the selected readers before any files are opened.
    pub(crate) const fn new(view: V, decode: D, instruments: I, grammar: G) -> Self {
        Self {
            view,
            decode,
            grammar,
            instruments,
        }
    }

    /// The first child of `at` of `wanted` kind.
    fn child_of_kind(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
        wanted: Kind,
    ) -> Option<Position> {
        self.view
            .children(syntax, at)
            .iter()
            .copied()
            .find(|child| self.view.kind(syntax, *child) == wanted)
    }
}

impl<V: FileView, D: Decoded, I: ryo_language::Instruments, G: Syntax> WalkedValues
    for WalkedValuesService<V, D, I, G>
{
    fn modelled<'a, K>(&self, file: &'a mut JsonFile<'_, K>) -> ModelledFile<'a, K>
    where
        K: ryo_language::Instruments,
    {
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

    fn value_kind(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<ValueKind> {
        match self.view.kind(syntax, at) {
            Kind::Token(Token::String) => Some(ValueKind::String),
            Kind::Token(Token::Number) => Some(
                if self.view.written(syntax, at).0.contains(['.', 'e', 'E']) {
                    ValueKind::Float
                } else {
                    ValueKind::Integer
                },
            ),
            Kind::Token(Token::True | Token::False) => Some(ValueKind::Boolean),
            Kind::Token(Token::Null) => Some(ValueKind::Null),
            Kind::Node(Node::Array) => Some(ValueKind::Sequence),
            Kind::Node(Node::Object) => Some(ValueKind::InlineMapping),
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
            | Kind::Extra(Extra::Error | Extra::LineComment | Extra::BlockComment) => None,
        }
    }

    fn keyness(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Keyness {
        let member = self.view.parent(syntax, at);
        if self.view.kind(syntax, member) == Kind::Node(Node::Member)
            && self.child_of_kind(syntax, member, Kind::Token(Token::String)) == Some(at)
        {
            Keyness::Key
        } else {
            Keyness::Other
        }
    }

    fn value_of(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        member: Position,
    ) -> Option<Position> {
        self.view
            .children(syntax, member)
            .iter()
            .copied()
            .rfind(|child| {
                self.grammar.is_value(self.view.kind(syntax, *child)) == Valueness::Value
            })
    }

    fn holder(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        container: Position,
    ) -> Position {
        let above = self.view.parent(syntax, container);
        match self.view.kind(syntax, above) {
            Kind::Node(Node::JsonText) => above,
            Kind::Node(Node::Member) => self
                .child_of_kind(syntax, above, Kind::Token(Token::String))
                .unwrap_or(container),
            Kind::Node(Node::Object | Node::Array) | Kind::Token(_) | Kind::Extra(_) => container,
        }
    }

    fn mapping_id(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        object: Position,
    ) -> Position {
        let above = self.view.parent(syntax, object);
        if self.view.kind(syntax, above) == Kind::Node(Node::JsonText) {
            above
        } else {
            object
        }
    }

    fn mapping_kind(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        object: Position,
    ) -> MappingKind {
        match self.view.kind(syntax, self.view.parent(syntax, object)) {
            Kind::Node(Node::JsonText) => MappingKind::Standard,
            Kind::Node(Node::Array) => MappingKind::SequenceMember,
            Kind::Node(Node::Object | Node::Member) | Kind::Token(_) | Kind::Extra(_) => {
                MappingKind::Inline
            }
        }
    }

    fn spanned(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        self.view.word(words, self.view.written(syntax, at))
    }

    fn decoded_name(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        match self.view.decoded(syntax, at) {
            Some(text) => self.view.word(words, ElementText(text.0)),
            None => self.spanned(syntax, words, at),
        }
    }

    fn said(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        if self.view.kind(syntax, at) == Kind::Token(Token::String) {
            self.view
                .decoded(syntax, at)
                .map_or(NO_SYMBOL, |text| self.view.word(words, ElementText(text.0)))
        } else {
            NO_SYMBOL
        }
    }

    fn boolean(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Flag {
        if self.view.kind(syntax, at) == Kind::Token(Token::True) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn integer(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Integer {
        // The integer column is zero for non-integers and for magnitudes
        // outside the column's signed range. The raw number remains available.
        if self.value_kind(syntax, at) == Some(ValueKind::Integer)
            && let Ok(value) = self.view.written(syntax, at).0.parse::<i64>()
        {
            return Integer::from(value);
        }
        Integer::from(0_i64)
    }

    fn float(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        if self.value_kind(syntax, at) != Some(ValueKind::Float) {
            return NO_SYMBOL;
        }
        let Ok(number) = self.view.written(syntax, at).0.parse::<f64>() else {
            return NO_SYMBOL;
        };
        let bits = FloatBits::from_le_bytes(number.to_bits().to_le_bytes());
        let mut buffer = FloatBuffer::default();
        let shown = self.decode.binary64_text(bits, &mut buffer);
        self.view.word(words, ElementText(<&str>::from(shown)))
    }

    fn radix(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Integer {
        Integer::from(if self.value_kind(syntax, at) == Some(ValueKind::Integer) {
            DECIMAL
        } else {
            0_i64
        })
    }

    fn comment_text(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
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
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        model: &JsonModel,
        object: Position,
    ) -> Integer {
        if self.view.kind(syntax, self.view.parent(syntax, object)) == Kind::Node(Node::Array) {
            self.place(model, object)
        } else {
            Integer::from(0_i64)
        }
    }

    fn places(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        model: &mut JsonModel,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FileViews.places)
            )));
        let count = usize::from(syntax.table.element_count());
        model.places.clear();
        model.places.resize(count, Integer::from(0_i64));
        for id in 0..u32::try_from(count).unwrap_or(u32::MAX) {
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
                        self.grammar.is_value(self.view.kind(syntax, child)) == Valueness::Value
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
