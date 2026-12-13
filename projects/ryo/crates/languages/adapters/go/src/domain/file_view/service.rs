//! Implementation of `FileView`.

use super::interface::{FileView, Output};
use super::types::GoTreeWriter;
use super::types::SourceCoordinate;
use super::types::{GoFile, GoFillScratch, WalkWords, WalkedTree};
use crate::domain::language::types::GoFileKind;
use crate::domain::syntax::{
    interface::{ReadSyntax, ReadWords},
    service::{kind_bits, kind_of},
    types::{Kind, Leaf, Rootness, SiblingOrder, Spelled, Text},
};
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSpan, Intern as _, NameText, Symbol, TextBytes, TreeText as _};
use ryo_language::{FieldCode, TreeWrite as _};

use ryo_language::{
    ByteSlice, Dictionary, Integer, Offset, Position, SourceLocationRow, TreeRead as _,
};
use std::cell::RefCell;

/// Operations on the current file view.
#[derive(Clone, Debug)]
pub(crate) struct FileViewService<I, C> {
    /// Selected instruments for this provider.
    instruments: I,
    /// Selected cells for this provider.
    cells: C,
}

impl<I: ryo_language::Instruments, C: ryo_language::Cells + Sync> FileViewService<I, C> {
    /// Bind this provider's instruments and readers.
    pub(crate) const fn new(instruments: I, cells: C) -> Self {
        Self { instruments, cells }
    }
}

impl<I: ryo_language::Instruments, C: ryo_language::Cells + Sync> FileView
    for FileViewService<I, C>
{
    type Kit = I;
    fn writer<'b, 'w>(&self, builder: &'b mut ryo_language::FileTreeWriter<'w, I>) -> impl Output
    where
        'w: 'b,
    {
        GoTreeWriter { builder }
    }
    fn node_id(&self, file: ryo_language::FileId, at: Position) -> ryo_language::NodeId {
        self.cells.node_id(file, at)
    }
    fn words<'w, K>(
        &self,
        dictionary: &'w mut Dictionary<K>,
        scratch: &'w mut GoFillScratch,
    ) -> WalkWords<'w, K>
    where
        K: ryo_language::Instruments,
    {
        WalkWords {
            dictionary: RefCell::new(dictionary),
            dotted: RefCell::new(&mut scratch.dotted),
        }
    }

    fn open<'f>(
        &'f self,
        writer: &'f mut ryo_language::FileTreeWriter<'_, I>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut GoFillScratch,
        file_kind: GoFileKind,
    ) -> GoFile<'f, I> {
        let start = self.instruments.enter(ryo_language::PointName::from(
            crate::types::GoPoint::WalkFinished,
        ));
        let finished_tree = ryo_language::finished(writer);
        let view = GoFile {
            tree: WalkedTree {
                table: finished_tree,
                source: request.source,
                file: request.file,
            },
            file_kind,
            scratch,
        };
        self.instruments.leave(start, &[]);
        view
    }

    fn source_location_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        starts: &mut Vec<Offset>,
        rows: &mut impl ryo_language::Rows<SourceLocationRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LocationWriter.source_location_rows)
            )));
        fill_line_starts(tree.source, starts);
        let count = u32::try_from(usize::from(tree.table.element_count())).unwrap_or(u32::MAX);
        for id in (0..count).map(Position::from) {
            let boundaries = tree.table.span_of(id);
            let span = ByteSpan {
                start: boundaries.start,
                end: boundaries.end,
            };
            let start_place = place(starts, span.start);
            let end_place = place(starts, span.end);
            rows.write(SourceLocationRow {
                id: self.node_id(tree.file, id),
                file: tree.file,
                span,
                start_line: start_place.line,
                end_line: end_place.line,
                start_byte: Integer::from(i64::from(u32::from(span.start))),
                end_byte: Integer::from(i64::from(u32::from(span.end))),
                start_column: start_place.column,
                end_column: end_place.column,
            });
        }
        self.instruments.leave(start, &[]);
    }
}

/// Fills `starts` with where each line of the file starts: the first at zero, every other after a line feed or a lone carriage return.
fn fill_line_starts(text: ByteSlice<'_>, starts: &mut Vec<Offset>) {
    let raw: &[u8] = text.into();
    starts.clear();
    starts.push(Offset::from(0_u32));
    for (at, &byte) in raw.iter().enumerate() {
        let next = at + 1;
        let newline = byte == b'\n' || (byte == b'\r' && raw.get(next) != Some(&b'\n'));
        if newline {
            starts.push(Offset::from(u32::try_from(next).unwrap_or(u32::MAX)));
        }
    }
}

/// The line, from one, and the column, in bytes from the start of the line, of an offset of the file.
fn place(starts: &[Offset], offset: Offset) -> SourceCoordinate {
    let line = starts.partition_point(|start| *start <= offset).max(1);
    let start = starts.get(line - 1).copied().unwrap_or(Offset::from(0_u32));
    SourceCoordinate {
        line: Integer::from(i64::try_from(line).unwrap_or(i64::MAX)),
        column: Integer::from(i64::from(
            u32::from(offset).saturating_sub(u32::from(start)),
        )),
    }
}

impl<'f, K: ryo_language::Instruments> ReadSyntax<'f> for WalkedTree<'f, K> {
    fn errors(self) -> ryo_language::Count {
        self.table.syntax_error_count()
    }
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
    fn spanned(self, words: &impl ReadWords, at: Position) -> Symbol {
        words.word(NameText::from(self.written(at).0))
    }
    fn first_token_text(self, words: &impl ReadWords, of: Position) -> Option<Symbol> {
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

impl<I: ryo_language::Instruments> Output for GoTreeWriter<'_, '_, I> {
    fn enter(&mut self, kind: Kind, start: Offset) {
        self.builder
            .enter_node(kind_bits(kind), FieldCode::from(0_u16), start);
    }

    fn token(&mut self, kind: Kind, start: Offset, end: Offset, decoded: Option<NameText<'_>>) {
        let field = FieldCode::from(0_u16);
        match decoded {
            Some(text) => self
                .builder
                .decoded_token(kind_bits(kind), field, start, end, text),
            None => self.builder.token(kind_bits(kind), field, start, end),
        }
    }

    fn leave(&mut self, end: Offset) {
        self.builder.leave_node(end);
    }

    fn diagnose(&mut self, message: NameText<'_>, start: Offset, end: Offset) {
        self.builder.diagnose(start, end, message);
    }
}
