//! Implementation of `FileView`: reading a walked TOML file's syntax and decoded tokens.

use super::interface::{FileView, OpenFile, RecordDecoded};
use super::types::{
    DecodedSlice, Decodings, Modelled, TextSlice, TomlFile, TomlScratch, TomlSyntax, WrittenSlice,
};
use crate::domain::key_slots::types::KeyText;
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{
    ByteSpan, Cells, Count, Dictionary, Instruments, Intern as _, NameText, NodeId, Offset,
    Position, Symbol, TextBytes, TreeRead as _,
};

/// Opens and reads files with the provider's cells and measuring kit.
#[derive(Clone, Debug)]
pub(crate) struct FileViewService<I, C> {
    /// Kit used when committing each file.
    instruments: I,
    /// Node identifiers in the selected row format.
    cells: C,
}

impl<I: Instruments, C: Cells> FileViewService<I, C> {
    /// Bind the kit and cell encoder once per provider.
    pub(crate) const fn new(instruments: I, cells: C) -> Self {
        Self { instruments, cells }
    }
}

impl<I: Instruments, C: Cells> FileView for FileViewService<I, C> {
    fn kind(&self, syntax: &TomlSyntax<'_, impl Instruments>, at: Position) -> Kind {
        kind_of(syntax.table.kind_of(at))
    }

    fn children<'f, K>(
        &self,
        syntax: &TomlSyntax<'f, K>,
        at: Position,
    ) -> impl Iterator<Item = Position> + use<'f, K, I, C>
    where
        K: Instruments,
    {
        let table = syntax.table;
        table.children_of(at).iter().copied()
    }

    fn parent(&self, syntax: &TomlSyntax<'_, impl Instruments>, at: Position) -> Position {
        syntax.table.parent_of(at)
    }

    fn between<'f>(
        &self,
        syntax: &TomlSyntax<'f, impl Instruments>,
        start: Offset,
        end: Offset,
    ) -> WrittenSlice<'f> {
        WrittenSlice(<&str>::from(syntax.text.row_text(start, end)))
    }

    fn written<'f>(
        &self,
        syntax: &TomlSyntax<'f, impl Instruments>,
        at: Position,
    ) -> WrittenSlice<'f> {
        let span = syntax.table.span_of(at);
        self.between(syntax, span.start, span.end)
    }

    fn decoded<'f>(
        &self,
        syntax: &TomlSyntax<'f, impl Instruments>,
        at: Position,
    ) -> Option<DecodedSlice<'f>> {
        let span = syntax.table.span_of(at);
        let slice = *syntax.decodings.places.get(&span)?;
        syntax
            .decodings
            .text
            .0
            .get(usize::from(slice.start)..usize::from(slice.end))
            .map(DecodedSlice)
    }

    fn span_at(&self, syntax: &TomlSyntax<'_, impl Instruments>, at: Position) -> ByteSpan {
        syntax.table.span_of(at)
    }

    fn node_cell(&self, syntax: &TomlSyntax<'_, impl Instruments>, at: Position) -> NodeId {
        self.cells.node_id(syntax.file, at)
    }

    fn word(&self, words: &mut Dictionary<impl Instruments>, text: NameText<'_>) -> Symbol {
        let raw: &str = text.into();
        let id = words.intern(TextBytes::from(raw.as_bytes()));
        Symbol::from(u32::from(id))
    }

    fn key_text<'a>(&self, tree: &TomlSyntax<'a, impl Instruments>, at: Position) -> KeyText<'a> {
        KeyText(if self.kind(tree, at) == Kind::Token(Token::UnquotedKey) {
            self.written(tree, at).0
        } else {
            self.decoded(tree, at)
                .map_or_else(|| self.written(tree, at).0, |slice| slice.0)
        })
    }
}

impl<I: Instruments, C: Cells> RecordDecoded for FileViewService<I, C> {
    fn record(
        &self,
        decodings: &mut Decodings,
        start: Offset,
        end: Offset,
        text: DecodedSlice<'_>,
    ) {
        let from = Count::from(decodings.text.0.len());
        decodings.text.0.push_str(text.0);
        let to = Count::from(decodings.text.0.len());
        let _: Option<TextSlice> = decodings.places.insert(
            ByteSpan { start, end },
            TextSlice {
                start: from,
                end: to,
            },
        );
    }
}

impl<I: Instruments, C: Cells> OpenFile<I> for FileViewService<I, C> {
    fn open<'f>(
        &self,
        writer: &'f mut ryo_language::FileTreeWriter<'_, I>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut TomlScratch,
    ) -> TomlFile<'f, I> {
        let start = self.instruments.enter(ryo_language::PointName::from(
            crate::types::TomlPoint::WalkFinished,
        ));
        let finished_tree = ryo_language::finished(writer);
        let view = TomlFile {
            syntax: TomlSyntax {
                table: finished_tree,
                text: request.source,
                file: request.file,
                decodings: &scratch.decodings,
            },
            model: &mut scratch.model,
            line_starts: &mut scratch.line_starts,
            modelled: Modelled::Waiting,
        };
        self.instruments.leave(start, &[]);
        view
    }
}
