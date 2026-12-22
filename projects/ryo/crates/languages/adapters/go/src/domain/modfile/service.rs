//! Implementation of `ModfileServicePort`: reads `go.mod` into the Go syntax tree line by line.

use super::constants::{COMMENT_OPEN, UNCLOSED};
use super::interface::ModfileServicePort;
use super::interface::ModuleReadServicePort;
use super::types::{DirectiveParent, OpenedDirective, Piece, PieceKind};
use crate::domain::extras::types::Extra;
use crate::domain::grammar::types::ByteIndex;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::types::ByteSlice;
use ryo_language::{ByteSpan, ChildOrdinal, Position, TokenDemand, TokenProjection, TokenText};
/// Reads a module file with one measurement covering the complete syntax output.
#[derive(Debug)]
pub(super) struct ModfileService<I, O = ()> {
    /// Destination once one module is admitted.
    output: O,
    /// Measuring kit selected at provider construction.
    instruments: I,
}

impl<I: Instruments> ModfileService<I> {
    /// Binds the provider's measuring kit.
    #[must_use = "returns a module reader"]
    pub(super) const fn new(instruments: I) -> Self {
        Self {
            instruments,
            output: (),
        }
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
            parent: Position::from(0_u32),
            ordinal: ChildOrdinal::from(0),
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

impl<I: Instruments> ModfileServicePort for ModfileService<I> {
    type Recorder = I;
    fn instruments(&self) -> &Self::Recorder {
        &self.instruments
    }
    type Reader<'a, Out: TreeRead + 'a>
        = ModfileService<&'a I, &'a mut Out>
    where
        Self: 'a;
}

impl<'a, I: Instruments, M: ModfileServicePort<Recorder = I>, O> From<(&'a M, &'a mut O)>
    for ModfileService<&'a I, &'a mut O>
{
    fn from((service, output): (&'a M, &'a mut O)) -> Self {
        Self {
            instruments: service.instruments(),
            output,
        }
    }
}
impl<I: Instruments, O: TreeRead> ModuleReadServicePort for ModfileService<&I, &mut O> {
    fn read(&mut self, text: ByteSlice<'_>) {
        let instruments = self.instruments;
        let measurement = instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ModfileService.read)
        )));
        let bytes = <&[u8]>::from(text);
        let end = offset(byte_index(Count::from(bytes.len())));
        let demand = self.output.token_demand();
        self.output.defer_tokens();
        let field = FieldCode::from(0_u16);
        self.output.enter_node(
            syntax_types::kind_bits(extra(Extra::ModFile)),
            field,
            Offset::from(0_u32),
        );
        let mut parents = vec![DirectiveParent {
            id: Position::from(0_u32),
            next: ChildOrdinal::from(0),
        }];
        let mut opened = OpenedDirective::Closed;
        let mut start = 0;
        let mut line_pieces = Vec::new();
        while start < bytes.len() {
            let stop = bytes
                .get(start..)
                .and_then(|rest| rest.iter().position(|byte| *byte == b'\n'))
                .map_or(bytes.len(), |at| start + at + 1);
            if demand == TokenDemand::NodesOnly {
                line_pieces.clear();
            }
            let begin = line_pieces.len();
            collect_pieces(
                ByteSlice::from(bytes.get(start..stop).unwrap_or_default()),
                offset(byte_index(Count::from(start))),
                &mut line_pieces,
            );
            let line = line_pieces.get_mut(begin..).unwrap_or_default();
            self.line(line, &mut opened, &mut parents);
            start = stop;
        }
        if let OpenedDirective::Open(opened_at) = opened {
            self.output.leave_node(end);
            self.output
                .diagnose(opened_at, end, NameText::from(UNCLOSED));
        }
        self.output.leave_node(end);
        if demand == TokenDemand::WithTokens {
            let tokens = line_pieces.into_iter().map(|piece| {
                let kind = match piece.kind {
                    PieceKind::Space => Extra::Whitespace,
                    PieceKind::Word => Extra::ModWord,
                    PieceKind::Open => Extra::ModLParen,
                    PieceKind::Close => Extra::ModRParen,
                    PieceKind::Comment => Extra::ModComment,
                };
                TokenProjection {
                    parent: piece.parent,
                    ordinal: piece.ordinal,
                    kind: syntax_types::kind_bits(extra(kind)),
                    field,
                    span: ByteSpan {
                        start: piece.start,
                        end: piece.end,
                    },
                    text: TokenText::AsWritten,
                }
            });
            let _mixed = self.output.materialize_tokens(tokens);
        }
        instruments.leave(measurement, &[]);
    }
}

impl<I: Instruments, O: TreeRead> ModfileService<&I, &mut O> {
    /// Keep leading and trailing trivia outside a directive, including block closers.
    fn line(
        &mut self,
        line: &mut [Piece],
        opened: &mut OpenedDirective,
        parents: &mut Vec<DirectiveParent>,
    ) {
        let demand = self.output.token_demand();
        let field = FieldCode::from(0_u16);
        let content = |piece: &Piece| {
            matches!(
                piece.kind,
                PieceKind::Word | PieceKind::Open | PieceKind::Close
            )
        };
        let first = line.iter().position(content);
        let last = line.iter().rposition(content);
        let opening = *opened == OpenedDirective::Closed
            && last
                .and_then(|n| line.get(n))
                .is_some_and(|piece| piece.kind == PieceKind::Open);
        let closing = matches!(opened, OpenedDirective::Open(_))
            && first == last
            && first
                .and_then(|n| line.get(n))
                .is_some_and(|piece| piece.kind == PieceKind::Close);
        for (index, piece) in line.iter_mut().enumerate() {
            if first == Some(index) && !closing {
                let kind = if opening {
                    *opened = OpenedDirective::Open(piece.start);
                    Extra::ModLineBlock
                } else {
                    Extra::ModLine
                };
                self.output
                    .enter_node(syntax_types::kind_bits(extra(kind)), field, piece.start);
                if demand == TokenDemand::WithTokens {
                    if let Some(parent) = parents.last_mut() {
                        parent.next = ChildOrdinal::from(u32::from(parent.next).saturating_add(1));
                    }
                    parents.push(DirectiveParent {
                        id: Position::from(
                            u32::try_from(self.output.kind_codes().len().saturating_sub(1))
                                .unwrap_or(u32::MAX),
                        ),
                        next: ChildOrdinal::from(0),
                    });
                }
            }
            if demand == TokenDemand::WithTokens
                && let Some(parent) = parents.last_mut()
            {
                piece.parent = parent.id;
                piece.ordinal = parent.next;
                parent.next = ChildOrdinal::from(u32::from(parent.next).saturating_add(1));
            }
            if last == Some(index) && !opening {
                self.output.leave_node(piece.end);
                if demand == TokenDemand::WithTokens {
                    let _closed = parents.pop();
                }
                if closing {
                    *opened = OpenedDirective::Closed;
                }
            }
        }
    }
}
