//! Grammar vocabulary, tree navigation and interning for a finished Go file.

use super::interface::{ReadSyntax, ReadWords, Syntax};
use super::types::{Kind, Leaf, Rootness, SiblingOrder, Spelled, Text};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, Intern as _, NameText, Offset, Position, Symbol, TextBytes, TreeRead as _,
};
use ryo_language::{KindBits, TextCarriage};

ryo_language::kinds!(pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Token(Token::Illegal));

/// Grammar vocabulary for the linked provider.
#[derive(Debug)]
pub(crate) struct SyntaxService<I> {
    /// Instruments used to build the vocabulary.
    instruments: I,
}

impl<I: ryo_language::Instruments> SyntaxService<I> {
    /// Bind the vocabulary to the provider's kit.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> Syntax for SyntaxService<I> {
    fn names(&self) -> ryo_language::WalkKinds {
        kind_names(&self.instruments)
    }
    fn spells(&self, kind: KindBits) -> TextCarriage {
        if matches!(
            kind_of(kind),
            Kind::Token(_)
                | Kind::Extra(
                    Extra::Whitespace
                        | Extra::Error
                        | Extra::ModWord
                        | Extra::ModLParen
                        | Extra::ModRParen
                        | Extra::ModComment
                )
        ) {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }
}

impl<'f, K: ryo_language::Instruments> ReadSyntax<'f> for WalkedTree<'f, K> {
    fn kind(self, at: Position) -> Kind {
        kind_of(self.table.kind_of(at))
    }
    fn is_token(&self, at: Position) -> Leaf {
        let pos = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
        if pos >= usize::from(self.table.node_count()) {
            Leaf::Token
        } else {
            Leaf::Node
        }
    }
    fn parent(self, at: Position) -> Position {
        self.table.parent_of(at)
    }
    fn is_root(&self, at: Position) -> Rootness {
        if self.parent(at) == at {
            Rootness::Root
        } else {
            Rootness::Inner
        }
    }
    fn children(self, at: Position) -> impl Iterator<Item = Position> + 'f {
        let table = self.table;
        table.children_of(at).iter().copied()
    }
    fn nodes(self, at: Position) -> impl Iterator<Item = Position> + 'f {
        self.children(at)
            .filter(move |each| self.is_token(*each) == Leaf::Node)
    }
    fn ancestors(self, at: Position) -> impl Iterator<Item = Position> + 'f {
        let mut next = (self.is_root(at) == Rootness::Inner).then(|| self.parent(at));
        std::iter::from_fn(move || {
            let current = next?;
            next = (self.is_root(current) == Rootness::Inner).then(|| self.parent(current));
            Some(current)
        })
    }
    fn tokens(self, at: Position) -> impl Iterator<Item = Spelled> + 'f {
        self.children(at)
            .filter_map(move |each| match self.kind(each) {
                Kind::Token(token) => Some(Spelled { at: each, token }),
                Kind::Node(_) | Kind::Extra(_) => None,
            })
    }
    fn token(self, at: Position, wanted: Token) -> Option<Position> {
        self.tokens(at)
            .find(|each| each.token == wanted)
            .map(|each| each.at)
    }
    fn child(self, at: Position, wanted: Kind) -> Option<Position> {
        let wanted = kind_bits(wanted);
        self.children(at)
            .find(|each| self.table.kind_of(*each) == wanted)
    }
    fn written(self, at: Position) -> Text<'f> {
        let span = self.table.span_of(at);
        Text(<&str>::from(self.source.row_text(span.start, span.end)))
    }
    fn start_at(self, at: Position) -> Offset {
        self.table.span_of(at).start
    }
    fn end_at(self, at: Position) -> Offset {
        self.table.span_of(at).end
    }
    fn spanned(
        self,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        words.word(NameText::from(self.written(at).0))
    }
    fn first_token_text(
        self,
        words: &WalkWords<'_, impl ryo_language::Instruments>,
        of: Position,
    ) -> Option<Symbol> {
        self.children(of)
            .find(|each| self.is_token(*each) == Leaf::Token)
            .map(|each| words.word(NameText::from(self.written(each).0)))
    }
    fn span_of(self, at: Position) -> ByteSpan {
        let span = self.table.span_of(at);
        ByteSpan {
            start: span.start,
            end: span.end,
        }
    }
    fn before(self, first: Position, second: Position) -> SiblingOrder {
        if u32::from(self.table.ordinal_of(first)) < u32::from(self.table.ordinal_of(second)) {
            SiblingOrder::Before
        } else {
            SiblingOrder::NotBefore
        }
    }
}

impl<K: ryo_language::Instruments> ReadWords for WalkWords<'_, K> {
    fn word(&self, text: NameText<'_>) -> Symbol {
        let raw: &str = text.into();
        let text_id = self
            .dictionary
            .borrow_mut()
            .intern(TextBytes::from(raw.as_bytes()));
        Symbol::from(u32::from(text_id))
    }
}
