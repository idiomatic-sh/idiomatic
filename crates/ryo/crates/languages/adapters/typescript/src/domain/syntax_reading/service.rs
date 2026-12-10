//! Implementation of `SyntaxReading` over `TypeScriptFile` and `WordSink`.

use super::interface::SyntaxReading;
use super::types::{NameMark, WordSink};
use crate::domain::file_view::types::{TokenOrdinal, TypeScriptFile};
use crate::domain::model::types::WordBuffer;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::RECEIVER;
use crate::domain::syntax::service::{kind_name, kind_of};
use crate::domain::syntax::types::{Kind, Leaf};
use ryo_language::{
    ByteSlice, ChildOrdinal, Dictionary, Intern as _, KindBits, Lookup as _, NameText, Offset,
    ParameterKind, Position, PropertyId, PropertyText, Symbol, TextBytes, TextId, TreeRead as _,
    TreeText as _,
};

/// Stateless service implementing `SyntaxReading`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SyntaxReadingService;

impl SyntaxReading for SyntaxReadingService {
    fn word_sink<'w>(&self, words: &'w mut Dictionary, built: &'w mut WordBuffer) -> WordSink<'w> {
        built.0.clear();
        WordSink { words, built }
    }

    fn kind_bits(&self, file: &TypeScriptFile<'_>, at: Position) -> KindBits {
        file.table.kind_of(at)
    }

    fn kind(&self, file: &TypeScriptFile<'_>, at: Position) -> Kind {
        kind_of(file.table.kind_of(at))
    }

    fn is_token(&self, file: &TypeScriptFile<'_>, at: Position) -> Leaf {
        if usize::try_from(u32::from(at))
            .is_ok_and(|index| index >= usize::from(file.table.node_count()))
        {
            Leaf::Token
        } else {
            Leaf::Node
        }
    }

    fn parent(&self, file: &TypeScriptFile<'_>, at: Position) -> Position {
        file.table.parent_of(at)
    }

    fn children<'a>(
        &self,
        file: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        file.table.children_of(at).iter().copied()
    }

    fn start_of(&self, file: &TypeScriptFile<'_>, at: Position) -> Offset {
        file.table.span_of(at).start
    }

    fn end_of(&self, file: &TypeScriptFile<'_>, at: Position) -> Offset {
        file.table.span_of(at).end
    }

    fn decoded_of<'a>(&self, file: &'a TypeScriptFile<'_>, at: Position) -> Option<NameText<'a>> {
        let Ok(index) = usize::try_from(u32::from(at)) else {
            return None;
        };
        let token = index.checked_sub(usize::from(file.table.node_count()))?;
        let Ok(token_u32) = u32::try_from(token) else {
            return None;
        };
        let Ok(found) = file
            .decoded
            .places
            .binary_search_by_key(&TokenOrdinal(token_u32), |place| place.token)
        else {
            return None;
        };
        let entry = *file.decoded.places.get(found)?;
        let Ok(from) = usize::try_from(u32::from(entry.start)) else {
            return None;
        };
        let Ok(to) = usize::try_from(u32::from(entry.end)) else {
            return None;
        };
        file.decoded.texts.0.get(from..to).map(NameText::from)
    }

    fn property_of<'a>(
        &self,
        file: &'a TypeScriptFile<'_>,
        at: Position,
        property: PropertyId,
    ) -> Option<NameText<'a>> {
        match file.table.property_of(at, property) {
            PropertyText::Recorded(value) => Some(value),
            PropertyText::Unrecorded => None,
        }
    }

    fn last(&self, file: &TypeScriptFile<'_>, at: Position) -> Position {
        Position::from(
            u32::from(file.table.subtree_end_of(at))
                .saturating_sub(1)
                .max(u32::from(at)),
        )
    }

    fn ordinal_of(&self, file: &TypeScriptFile<'_>, at: Position) -> ChildOrdinal {
        file.table.ordinal_of(at)
    }

    fn positions<'a>(&self, file: &'a TypeScriptFile<'_>) -> impl Iterator<Item = Position> + 'a {
        (0..usize::from(file.table.element_count()))
            .map(|index| Position::from(u32::try_from(index).unwrap_or(u32::MAX)))
    }

    fn written<'a>(&self, file: &TypeScriptFile<'a>, at: Position) -> NameText<'a> {
        let from = usize::try_from(u32::from(self.start_of(file, at))).unwrap_or(usize::MAX);
        let to = usize::try_from(u32::from(self.end_of(file, at))).unwrap_or(usize::MAX);
        NameText::from(
            <&[u8]>::from(file.source)
                .get(from..to)
                .map_or(Default::default(), |bytes| {
                    std::str::from_utf8(bytes).unwrap_or_default()
                }),
        )
    }

    fn spelling(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol {
        let text = self.written(file, at);
        self.derived(words, text)
    }

    fn kind_symbol(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol {
        let element = self.kind(file, at);
        self.derived(words, kind_name(element))
    }

    fn parameter_kind(&self, file: &TypeScriptFile<'_>, at: Position) -> ParameterKind {
        match self.kind(file, at) {
            Kind::Node(Node::RestElement) => ParameterKind::VariadicPositional,
            Kind::Node(Node::Identifier)
                if <&str>::from(self.written(file, at))
                    .strip_prefix(RECEIVER)
                    .is_some_and(|rest| {
                        rest.chars().next().is_none_or(|character| {
                            !(character == '_' || character == '$' || character.is_alphanumeric())
                        })
                    }) =>
            {
                ParameterKind::Receiver
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) | Kind::Pattern(_) => {
                ParameterKind::Positional
            }
        }
    }

    fn offset(
        &self,
        file: &TypeScriptFile<'_>,
        at: Position,
        property: PropertyId,
    ) -> Option<Offset> {
        let raw = self.property_of(file, at, property)?;
        match <&str>::from(raw).parse::<u32>() {
            Ok(parsed) => Some(Offset::from(parsed)),
            Err(_) => None,
        }
    }

    fn derived(&self, words: &mut WordSink<'_>, text: NameText<'_>) -> Symbol {
        let id = words
            .words
            .intern(TextBytes::from(<&str>::from(text).as_bytes()));
        Symbol::from(u32::from(id))
    }

    fn text_of<'a>(&self, words: &'a WordSink<'_>, symbol: Symbol) -> Option<NameText<'a>> {
        let bytes = words.words.text(TextId::from(u32::from(symbol)));
        Some(NameText::from(
            std::str::from_utf8(<&[u8]>::from(bytes)).unwrap_or_default(),
        ))
    }

    fn begin_name(&self, words: &mut WordSink<'_>) -> NameMark {
        NameMark(words.built.0.len())
    }

    fn push_text(&self, words: &mut WordSink<'_>, text: NameText<'_>) {
        words.built.0.push_str(<&str>::from(text));
    }

    fn push_span(
        &self,
        words: &mut WordSink<'_>,
        source: ByteSlice<'_>,
        start: Offset,
        end: Offset,
    ) {
        let from = usize::try_from(u32::from(start)).unwrap_or(usize::MAX);
        let to = usize::try_from(u32::from(end)).unwrap_or(usize::MAX);
        let text = <&[u8]>::from(source)
            .get(from..to)
            .map_or(Default::default(), |bytes| {
                std::str::from_utf8(bytes).unwrap_or_default()
            });
        words.built.0.push_str(text);
    }

    fn push_name(&self, words: &mut WordSink<'_>, symbol: Symbol) {
        let bytes = words.words.text(TextId::from(u32::from(symbol)));
        words
            .built
            .0
            .push_str(std::str::from_utf8(<&[u8]>::from(bytes)).unwrap_or_default());
    }

    fn end_name(&self, words: &mut WordSink<'_>, from: NameMark) -> Symbol {
        let text = words.built.0.get(from.0..).unwrap_or_default();
        let id = words.words.intern(TextBytes::from(text.as_bytes()));
        words.built.0.truncate(from.0);
        Symbol::from(u32::from(id))
    }
}
