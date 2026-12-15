//! Implementation of `ModfileServicePort`: reads `go.mod` into the Go syntax tree line by line.
use super::constants::{COMMENT_OPEN, UNCLOSED};
use super::interface::ModfileServicePort;
use super::types::{GoTreeWriter, Opened, Piece, PieceKind};
use crate::domain::extras::types::Extra;
use crate::domain::grammar::types::ByteIndex;
use crate::domain::syntax::interface::Output;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSlice, Count, FieldCode, Instruments, NameText, Offset, PointName, TreeRead,
};

impl<Tree: TreeRead> Output for GoTreeWriter<'_, Tree> {
    fn enter(&mut self, kind: Kind, start: Offset) {
        self.builder
            .enter_node(syntax_types::kind_bits(kind), FieldCode::from(0_u16), start);
    }

    fn token(&mut self, kind: Kind, start: Offset, end: Offset, decoded: Option<NameText<'_>>) {
        let field = FieldCode::from(0_u16);
        match decoded {
            Some(text) => {
                self.builder
                    .decoded_token(syntax_types::kind_bits(kind), field, start, end, text);
            }
            None => self
                .builder
                .token(syntax_types::kind_bits(kind), field, start, end),
        }
    }

    fn leave(&mut self, end: Offset) {
        self.builder.leave_node(end);
    }

    fn diagnose(&mut self, message: NameText<'_>, start: Offset, end: Offset) {
        self.builder.diagnose(start, end, message);
    }
}

/// Reads a module file with one measurement covering the complete syntax output.
#[derive(Debug)]
pub(super) struct ModfileService<I> {
    /// Measuring kit selected at provider construction.
    instruments: I,
}

impl<I: Instruments> ModfileService<I> {
    /// Binds the provider's measuring kit.
    #[must_use = "returns a module reader"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// The kind of an extra.
const fn extra(kind: Extra) -> Kind {
    Kind::Extra(kind)
}

/// A byte's place in the file, as an offset of the table.
fn offset(at: ByteIndex) -> Offset {
    Offset::from(at.0)
}

/// Converts a `Count` byte position to a `ByteIndex`.
fn byte_index(at: Count) -> ByteIndex {
    ByteIndex(u32::try_from(usize::from(at)).unwrap_or(u32::MAX))
}

/// The pieces of one line of the file, its end included, which starts at `base`.
fn collect_pieces(text: ByteSlice<'_>, base: Offset, found: &mut Vec<Piece>) {
    found.clear();
    let line = <&[u8]>::from(text);
    let mut at = 0;
    let stop = line.len();
    let byte = |index| line.get(index).copied().unwrap_or(b'\n');
    let comment_at = |index| {
        line.get(index..)
            .is_some_and(|rest| rest.starts_with(COMMENT_OPEN))
    };
    let base_u32 = u32::from(base);
    while at < stop {
        let first = byte(at);
        let (kind, end) = if matches!(first, b' ' | b'\t' | b'\r' | b'\n') {
            let mut end = at + 1;
            while end < stop && matches!(byte(end), b' ' | b'\t' | b'\r' | b'\n') {
                end += 1;
            }
            (PieceKind::Space, end)
        } else if comment_at(at) {
            let mut end = at;
            while end < stop && byte(end) != b'\n' {
                end += 1;
            }
            (PieceKind::Comment, end)
        } else if first == b'(' {
            (PieceKind::Open, at + 1)
        } else if first == b')' {
            (PieceKind::Close, at + 1)
        } else if first == b'"' || first == b'`' {
            let mut end = at + 1;
            while end < stop && byte(end) != first && byte(end) != b'\n' {
                end += if first == b'"' && byte(end) == b'\\' {
                    2
                } else {
                    1
                };
            }
            (PieceKind::Word, (end + 1).min(stop))
        } else {
            let mut end = at + 1;
            while end < stop
                && !matches!(byte(end), b' ' | b'\t' | b'\r' | b'\n' | b'(' | b')')
                && !comment_at(end)
            {
                end += 1;
            }
            (PieceKind::Word, end)
        };
        let end = end.min(stop);
        found.push(Piece {
            kind,
            start: Offset::from(
                base_u32.saturating_add(u32::from(offset(byte_index(Count::from(at))))),
            ),
            end: Offset::from(
                base_u32.saturating_add(u32::from(offset(byte_index(Count::from(end))))),
            ),
        });
        at = end.max(at + 1);
    }
}

/// Writes one line's pieces into the table, opening or closing a block where the line does.
fn line(out: &mut impl Output, pieces: &[Piece], opened: Opened) -> Opened {
    let content = |piece: &&Piece| {
        matches!(
            piece.kind,
            PieceKind::Word | PieceKind::Open | PieceKind::Close
        )
    };
    let (Some(first), Some(last)) = (
        pieces.iter().position(|piece| content(&piece)),
        pieces.iter().rposition(|piece| content(&piece)),
    ) else {
        tokens(out, pieces);
        return opened;
    };
    let (before, rest) = pieces.split_at(first);
    let (within, after) = rest.split_at(last - first + 1);
    let opening = within.last().map(|piece| piece.kind) == Some(PieceKind::Open);
    let closing =
        within.len() == 1 && within.first().map(|piece| piece.kind) == Some(PieceKind::Close);
    let from = within
        .first()
        .map_or(Offset::from(0_u32), |piece| piece.start);
    let to = within.last().map_or(Offset::from(0_u32), |piece| piece.end);
    tokens(out, before);
    match (opened, closing, opening) {
        (Opened::Open(_), true, _) => {
            tokens(out, within);
            out.leave(to);
            tokens(out, after);
            Opened::Closed
        }
        (Opened::Closed, _, true) => {
            out.enter(extra(Extra::ModLineBlock), from);
            tokens(out, within);
            tokens(out, after);
            Opened::Open(from)
        }
        (Opened::Open(_) | Opened::Closed, _, _) => {
            out.enter(extra(Extra::ModLine), from);
            tokens(out, within);
            out.leave(to);
            tokens(out, after);
            opened
        }
    }
}

/// Writes each piece as a token of its kind.
fn tokens(out: &mut impl Output, pieces: &[Piece]) {
    for piece in pieces {
        let kind = match piece.kind {
            PieceKind::Space => Extra::Whitespace,
            PieceKind::Word => Extra::ModWord,
            PieceKind::Open => Extra::ModLParen,
            PieceKind::Close => Extra::ModRParen,
            PieceKind::Comment => Extra::ModComment,
        };
        out.token(extra(kind), piece.start, piece.end, None);
    }
}

impl<I: Instruments> ModfileServicePort for ModfileService<I> {
    fn read(&self, text: ByteSlice<'_>, out: &mut impl Output) {
        let measurement = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ModfileService.read)
        )));
        let bytes = <&[u8]>::from(text);
        let end = offset(byte_index(Count::from(bytes.len())));
        out.enter(extra(Extra::ModFile), Offset::from(0_u32));
        let mut opened = Opened::Closed;
        let mut start = 0;
        let mut line_pieces = Vec::new();
        while start < bytes.len() {
            let stop = bytes
                .get(start..)
                .and_then(|rest| rest.iter().position(|byte| *byte == b'\n'))
                .map_or(bytes.len(), |at| start + at + 1);
            collect_pieces(
                ByteSlice::from(bytes.get(start..stop).unwrap_or_default()),
                offset(byte_index(Count::from(start))),
                &mut line_pieces,
            );
            opened = line(out, &line_pieces, opened);
            start = stop;
        }
        if let Opened::Open(opened_at) = opened {
            out.leave(end);
            out.diagnose(NameText::from(UNCLOSED), opened_at, end);
        }
        out.leave(end);
        self.instruments.leave(measurement, &[]);
    }
}
