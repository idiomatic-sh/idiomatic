//! Stateless service implementing `WalkedValues` over a walked JSON syntax tree.

use super::interface::{BuildPlaces, WalkedValues};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{
    ElementText, FileViews, JsonFile, JsonSyntax, Modelled, ModelledFile,
};
use crate::domain::model::types::{Counted, JsonModel};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{
    BLOCK_COMMENT_CLOSE, BLOCK_COMMENT_OPEN, DECIMAL, LINE_COMMENT_OPEN,
};
use crate::domain::syntax::service::is_value;
use crate::domain::syntax::types::{Keyness, Kind, Valueness};
use crate::domain::tokens::types::Token;
use ryo_language::{
    Decoded as _, DecodedService, Dictionary, Flag, FloatBits, FloatBuffer, Integer, MappingKind,
    NO_SYMBOL, Position, Symbol, TreeRead as _, ValueKind,
};

/// Stateless service computing JSON relation cell values and container ordinals.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WalkedValuesService;

/// The first child of `at` of `wanted` kind.
fn child_of_kind(
    syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
    at: Position,
    wanted: Kind,
) -> Option<Position> {
    FileViewService
        .children(syntax, at)
        .iter()
        .copied()
        .find(|child| FileViewService.kind(syntax, *child) == wanted)
}

impl WalkedValues for WalkedValuesService {
    fn modelled<'a, V, K>(&self, file: &'a mut JsonFile<'_, V, K>) -> ModelledFile<'a, K>
    where
        K: ryo_language::Instruments,
        V: BuildPlaces,
    {
        let syntax = file.syntax;
        if file.modelled == Modelled::Waiting {
            file.views.places(&syntax, file.model);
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
        match FileViewService.kind(syntax, at) {
            Kind::Token(Token::String) => Some(ValueKind::String),
            Kind::Token(Token::Number) => Some(
                if FileViewService
                    .written(syntax, at)
                    .0
                    .contains(['.', 'e', 'E'])
                {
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
        let member = FileViewService.parent(syntax, at);
        if FileViewService.kind(syntax, member) == Kind::Node(Node::Member)
            && child_of_kind(syntax, member, Kind::Token(Token::String)) == Some(at)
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
        FileViewService
            .children(syntax, member)
            .iter()
            .copied()
            .rfind(|child| is_value(FileViewService.kind(syntax, *child)) == Valueness::Value)
    }

    fn holder(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        container: Position,
    ) -> Position {
        let above = FileViewService.parent(syntax, container);
        match FileViewService.kind(syntax, above) {
            Kind::Node(Node::JsonText) => above,
            Kind::Node(Node::Member) => {
                child_of_kind(syntax, above, Kind::Token(Token::String)).unwrap_or(container)
            }
            Kind::Node(Node::Object | Node::Array) | Kind::Token(_) | Kind::Extra(_) => container,
        }
    }

    fn mapping_id(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        object: Position,
    ) -> Position {
        let above = FileViewService.parent(syntax, object);
        if FileViewService.kind(syntax, above) == Kind::Node(Node::JsonText) {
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
        match FileViewService.kind(syntax, FileViewService.parent(syntax, object)) {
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
        FileViewService.word(words, FileViewService.written(syntax, at))
    }

    fn decoded_name(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        match FileViewService.decoded(syntax, at) {
            Some(text) => FileViewService.word(words, ElementText(text.0)),
            None => self.spanned(syntax, words, at),
        }
    }

    fn said(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        if FileViewService.kind(syntax, at) == Kind::Token(Token::String) {
            FileViewService
                .decoded(syntax, at)
                .map_or(NO_SYMBOL, |text| {
                    FileViewService.word(words, ElementText(text.0))
                })
        } else {
            NO_SYMBOL
        }
    }

    fn boolean(
        &self,
        syntax: &JsonSyntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Flag {
        if FileViewService.kind(syntax, at) == Kind::Token(Token::True) {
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
            && let Ok(value) = FileViewService.written(syntax, at).0.parse::<i64>()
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
        let Ok(number) = FileViewService.written(syntax, at).0.parse::<f64>() else {
            return NO_SYMBOL;
        };
        let bits = FloatBits::from_le_bytes(number.to_bits().to_le_bytes());
        let mut buffer = FloatBuffer::default();
        let shown = DecodedService.binary64_text(bits, &mut buffer);
        FileViewService.word(words, ElementText(<&str>::from(shown)))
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
        let text = FileViewService.written(syntax, at).0;
        let inside = match FileViewService.kind(syntax, at) {
            Kind::Extra(Extra::BlockComment) => text
                .strip_prefix(BLOCK_COMMENT_OPEN)
                .map(|rest| rest.strip_suffix(BLOCK_COMMENT_CLOSE).unwrap_or(rest)),
            Kind::Extra(Extra::LineComment) => text.strip_prefix(LINE_COMMENT_OPEN),
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(Extra::Error) => None,
        };
        FileViewService.word(words, inside.map_or_else(ElementText::default, ElementText))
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
        if FileViewService.kind(syntax, FileViewService.parent(syntax, object))
            == Kind::Node(Node::Array)
        {
            self.place(model, object)
        } else {
            Integer::from(0_i64)
        }
    }
}

impl<I: ryo_language::Instruments> BuildPlaces for FileViews<I> {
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
            let counting = match FileViewService.kind(syntax, container) {
                Kind::Node(Node::Object) => Counted::Members,
                Kind::Node(Node::Array) => Counted::Values,
                Kind::Node(Node::JsonText | Node::Member) | Kind::Token(_) | Kind::Extra(_) => {
                    continue;
                }
            };
            let mut next = 0_i64;
            for &child in FileViewService.children(syntax, container) {
                let counts = match counting {
                    Counted::Members => {
                        FileViewService.kind(syntax, child) == Kind::Node(Node::Member)
                    }
                    Counted::Values => {
                        is_value(FileViewService.kind(syntax, child)) == Valueness::Value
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
