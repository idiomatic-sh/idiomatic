//! Implementation of `FileView` over a walked CSS file's `FileTree` and `Decodings`.

use super::interface::FileView;
use super::types::{CssFile, CssScratch, Decodings, Syntax, TextIndex, TextRange};
use crate::domain::nodes::{interface::NodeReads, types::Node};
use crate::domain::syntax::service::{kind_bits, kind_of};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::{interface::TokenReads, types::Token};
use ryo_language::{
    ByteSpan, Cells, Dictionary, Intern as _, NameText, NodeId, Offset, Position, Symbol,
    TextBytes, TreeRead as _,
};

/// Opens files and reads syntax with the provider's cell encoding.
#[derive(Clone, Debug)]
pub(crate) struct FileViewService<C, I> {
    /// Node identifier encoding.
    cells: C,
    /// Measures file completion.
    instruments: I,
}

impl<C: Cells, I: ryo_language::Instruments> FileViewService<C, I> {
    /// Bind the provider's cells and kit before the first walk.
    pub(crate) const fn new(cells: C, instruments: I) -> Self {
        Self { cells, instruments }
    }
}

impl<C: Cells, I: ryo_language::Instruments> FileView for FileViewService<C, I> {
    type Instruments = I;
    fn kind(&self, syntax: &Syntax<'_, impl ryo_language::Instruments>, at: Position) -> Kind {
        kind_of(syntax.table.kind_of(at))
    }

    fn children<'f, K>(
        &self,
        syntax: &Syntax<'f, K>,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'f, K, C, I>
    where
        K: ryo_language::Instruments,
    {
        syntax.table.children_of(at).iter().copied()
    }

    fn parent(
        &self,
        syntax: &Syntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Position {
        syntax.table.parent_of(at)
    }

    fn between<'f>(
        &self,
        syntax: &Syntax<'f, impl ryo_language::Instruments>,
        start: Offset,
        end: Offset,
    ) -> NameText<'f> {
        syntax.text.row_text(start, end)
    }

    fn written<'f>(
        &self,
        syntax: &Syntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> NameText<'f> {
        let span = syntax.table.span_of(at);
        self.between(syntax, span.start, span.end)
    }

    fn decoded<'f>(
        &self,
        syntax: &Syntax<'f, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<NameText<'f>> {
        let span = syntax.table.span_of(at);
        let range = *syntax.decodings.places.get(&span)?;
        syntax
            .decodings
            .text
            .0
            .get(range.start.0..range.end.0)
            .map(NameText::from)
    }

    fn span_at(
        &self,
        syntax: &Syntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> ByteSpan {
        syntax.table.span_of(at)
    }

    fn node_cell(
        &self,
        syntax: &Syntax<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId {
        self.cells.node_id(syntax.file, at)
    }

    fn word(
        &self,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        text: NameText<'_>,
    ) -> Symbol {
        let raw: &str = text.into();
        Symbol::from(u32::from(words.intern(TextBytes::from(raw.as_bytes()))))
    }

    fn record(&self, decodings: &mut Decodings, start: Offset, end: Offset, text: NameText<'_>) {
        let from = TextIndex(decodings.text.0.len());
        decodings.text.0.push_str(<&str>::from(text));
        let to = TextIndex(decodings.text.0.len());
        let _: Option<TextRange> = decodings.places.insert(
            ByteSpan { start, end },
            TextRange {
                start: from,
                end: to,
            },
        );
    }

    fn open<'f>(
        &self,
        writer: &'f mut ryo_language::FileTreeWriter<'_, I>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut CssScratch,
    ) -> CssFile<'f, I> {
        let start = self.instruments.enter(ryo_language::PointName::from(
            crate::types::CssPoint::WalkFinished,
        ));
        let finished_tree = ryo_language::finished(writer);
        let view = CssFile {
            syntax: Syntax {
                table: finished_tree,
                text: request.source,
                file: request.file,
                decodings: &scratch.decodings,
            },
            line_starts: &mut scratch.line_starts,
        };
        self.instruments.leave(start, &[]);
        view
    }
}

impl<'a, K: ryo_language::Instruments + 'a, V: FileView> NodeReads<'a, Syntax<'a, K>> for V {
    fn string_positions(&self, syntax: &Syntax<'a, K>) -> &'a [Position] {
        syntax
            .table
            .ids_of_kind(kind_bits(Kind::Token(Token::String)))
    }

    fn parent_of(&self, syntax: &Syntax<'a, K>, at: Position) -> Position {
        self.parent(syntax, at)
    }

    fn node_at(&self, syntax: &Syntax<'a, K>, at: Position) -> Option<Node> {
        if let Kind::Node(node) = self.kind(syntax, at) {
            Some(node)
        } else {
            None
        }
    }

    fn decoded_string(&self, syntax: &Syntax<'a, K>, at: Position) -> Option<NameText<'a>> {
        self.decoded(syntax, at)
    }
}

impl<'a, K: ryo_language::Instruments + 'a, V: FileView> TokenReads<'a, Syntax<'a, K>> for V {
    fn url_positions(&self, syntax: &Syntax<'a, K>) -> &'a [Position] {
        syntax.table.ids_of_kind(kind_bits(Kind::Token(Token::Url)))
    }

    fn function_positions(&self, syntax: &Syntax<'a, K>) -> &'a [Position] {
        syntax
            .table
            .ids_of_kind(kind_bits(Kind::Node(Node::Function)))
    }

    fn function_token(&self, syntax: &Syntax<'a, K>, at: Position) -> Option<Position> {
        self.children(syntax, at)
            .find(|child| self.kind(syntax, *child) == Kind::Token(Token::Function))
    }

    fn decoded_url(&self, syntax: &Syntax<'a, K>, at: Position) -> Option<NameText<'a>> {
        self.decoded(syntax, at)
    }
}
