//! Implementation of `SyntaxReadingServicePort` over `TypeScriptFile` and `WordSink`.

use super::interface::SyntaxReadingServicePort;
use super::types::{NameMark, WordSink};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{TokenOrdinal, TypeScriptFile};
use crate::domain::model::types::WordBuffer;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::RECEIVER;
use crate::domain::syntax::constants::REQUIRE;
use crate::domain::syntax::constants::{NUMERIC_KIND, NUMERIC_VALUE};
use crate::domain::syntax::service::exactness_of;
use crate::domain::syntax::service::{kind_name, kind_of};
use crate::domain::syntax::types::{Kind, Leaf};
use ryo_language::{
    ByteSlice, Dictionary, Flag, Intern as _, KindBits, Lookup as _, NameText, Offset,
    ParameterKind, Position, PropertyId, PropertyText, Symbol, TextBytes, TextId, TreeRead as _,
    TreeText as _,
};

/// Reads syntax reading with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct SyntaxReadingService<I, V> {
    /// Recorder selected when constructing the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
}

impl<I, V> SyntaxReadingService<I, V>
where
    I: ryo_language::Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(instruments: I, views: V) -> Self {
        Self { instruments, views }
    }
}

impl<I, V> SyntaxReadingServicePort for SyntaxReadingService<I, V>
where
    I: ryo_language::Instruments,
    V: FileViewServicePort<Instruments = I>,
{
    type Instruments = I;

    fn word_sink<'w, K>(
        &self,
        words: &'w mut Dictionary<K>,
        built: &'w mut WordBuffer,
    ) -> WordSink<'w, K>
    where
        K: ryo_language::Instruments,
    {
        built.0.clear();
        WordSink { words, built }
    }

    fn kind_bits(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> KindBits {
        file.table.kind_of(at)
    }

    fn kind(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Kind {
        kind_of(file.table.kind_of(at))
    }

    fn is_token(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Leaf {
        if usize::try_from(u32::from(at))
            .is_ok_and(|index| index >= usize::from(file.table.node_count()))
        {
            Leaf::Token
        } else {
            Leaf::Node
        }
    }

    fn parent(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position {
        file.table.parent_of(at)
    }

    fn children<'a>(
        &'a self,
        file: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        file.table.children_of(at).iter().copied()
    }

    fn nodes<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        self.children(tree, at)
            .filter(|child| matches!(self.kind(tree, *child), Kind::Node(_)))
    }

    fn specifier(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Flag {
        let enclosing = self.parent(tree, at);
        let enclosing_kind = self.kind(tree, enclosing);
        let imports = if matches!(
            enclosing_kind,
            Kind::Node(
                Node::ImportDeclaration
                    | Node::ExportAllDeclaration
                    | Node::ExportNamedDeclaration
                    | Node::ImportExpression
                    | Node::TSExternalModuleReference
                    | Node::TSImportType
            )
        ) {
            true
        } else if enclosing_kind == Kind::Node(Node::TSLiteralType) {
            self.kind(tree, self.parent(tree, enclosing)) == Kind::Node(Node::TSImportType)
        } else if enclosing_kind == Kind::Node(Node::CallExpression) {
            let mut parts = self.nodes(tree, enclosing);
            parts.next().is_some_and(|callee| {
                self.kind(tree, callee) == Kind::Node(Node::Identifier)
                    && <&str>::from(self.written(tree, callee)) == REQUIRE
            }) && parts.next() == Some(at)
        } else {
            false
        };
        if imports { Flag::Raised } else { Flag::Lowered }
    }

    fn start_of(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Offset {
        file.table.span_of(at).start
    }

    fn end_of(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Offset {
        file.table.span_of(at).end
    }

    fn decoded_of<'a>(
        &self,
        file: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<NameText<'a>> {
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
        file: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
        property: PropertyId,
    ) -> Option<NameText<'a>> {
        match file.table.property_of(at, property) {
            PropertyText::Recorded(value) => Some(value),
            PropertyText::Unrecorded => None,
        }
    }

    fn last(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position {
        Position::from(
            u32::from(file.table.subtree_end_of(at))
                .saturating_sub(1)
                .max(u32::from(at)),
        )
    }

    fn positions<'a>(
        &'a self,
        file: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = Position> + 'a {
        (0..usize::from(file.table.element_count()))
            .map(|index| Position::from(u32::try_from(index).unwrap_or(u32::MAX)))
    }

    fn written<'a>(
        &self,
        file: &TypeScriptFile<'a, impl ryo_language::Instruments>,
        at: Position,
    ) -> NameText<'a> {
        file.source
            .row_text(self.start_of(file, at), self.end_of(file, at))
    }

    fn spelling(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        let text = self.written(file, at);
        self.derived(words, text)
    }

    fn kind_symbol(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        let element = self.kind(file, at);
        self.derived(words, kind_name(element))
    }

    fn parameter_kind(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ParameterKind {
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

    fn derived(
        &self,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        text: NameText<'_>,
    ) -> Symbol {
        let id = words
            .words
            .intern(TextBytes::from(<&str>::from(text).as_bytes()));
        Symbol::from(u32::from(id))
    }

    fn text_of<'a>(
        &self,
        words: &'a WordSink<'_, impl ryo_language::Instruments>,
        symbol: Symbol,
    ) -> Option<NameText<'a>> {
        let bytes = words.words.text(TextId::from(u32::from(symbol)));
        match std::str::from_utf8(<&[u8]>::from(bytes)) {
            Ok(spelling) => Some(NameText::from(spelling)),
            Err(_invalid_utf8) => None,
        }
    }

    fn begin_name(&self, words: &mut WordSink<'_, impl ryo_language::Instruments>) -> NameMark {
        NameMark(words.built.0.len())
    }

    fn push_text(
        &self,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        text: NameText<'_>,
    ) {
        words.built.0.push_str(<&str>::from(text));
    }

    fn push_span(
        &self,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        source: ByteSlice<'_>,
        start: Offset,
        end: Offset,
    ) {
        self.push_text(words, source.row_text(start, end));
    }

    fn push_name(&self, words: &mut WordSink<'_, impl ryo_language::Instruments>, symbol: Symbol) {
        let bytes = words.words.text(TextId::from(u32::from(symbol)));
        if let Ok(spelling) = std::str::from_utf8(<&[u8]>::from(bytes)) {
            words.built.0.push_str(spelling);
        }
    }

    fn end_name(
        &self,
        words: &mut WordSink<'_, impl ryo_language::Instruments>,
        from: NameMark,
    ) -> Symbol {
        let text = words.built.0.get(from.0..).unwrap_or_default();
        let id = words.words.intern(TextBytes::from(text.as_bytes()));
        words.built.0.truncate(from.0);
        Symbol::from(u32::from(id))
    }
    fn numeric_literal_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::NumericLiteralRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(NumericWriter.numeric_literal_rows)
            )));
        for at in self.views.of_kinds(file, &[Kind::Node(Node::Literal)]) {
            let (PropertyText::Recorded(kind), PropertyText::Recorded(value)) = (
                file.table.property_of(at, NUMERIC_KIND),
                file.table.property_of(at, NUMERIC_VALUE),
            ) else {
                continue;
            };
            rows.write(ryo_language::NumericLiteralRow {
                id: self.views.node_cell(file, at),
                kind: self.views.word(words, kind),
                value: self.views.word(words, value),
                exact_digits: exactness_of(Some(kind), Some(value), self.views.written(file, at)),
                file: file.file,
                span: self.views.span_at(file, at),
            });
        }

        self.instruments.leave(start, &[]);
    }
}
