//! Place tokens, comments and gaps into the projected syntax tree.
use super::super::arena::service::LeafPlacement;
use super::super::constants::{NO_INDEX, SCRATCH_RETAIN_LIMIT};
use super::super::schemas::token_kind;
use super::super::types::{
    DecodedIndex, FlatArena, NodeIndex, OxcDecoded, OxcWalkScratch, RawLeaf,
};
use super::super::writer::service::{NumberedWriter, ProjectionOutput as _};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::types::SiblingHandle;
use oxc_parser::ParserReturn;
use oxc_span::Span;
use ryo_language::{NameText, Offset};

/// The projection pass bound to the provider's selected instruments and collaborators.
#[derive(Clone, Debug)]
pub(crate) struct ProjectionService<I, A> {
    /// Records this pass on the linked kit.
    instruments: I,
    /// Access to the projected syntax arena.
    arena: A,
}

impl<I, A> ProjectionService<I, A>
where
    I: ryo_language::Instruments,
{
    /// Bind the pass once at the provider root.
    pub(crate) const fn new(instruments: I, arena: A) -> Self {
        Self { instruments, arena }
    }
}

impl<I, A: LeafPlacement> ProjectionService<I, A> {
    /// Preserve unlexed bytes as whitespace only when ECMAScript classifies them that way.
    fn gap(
        &self,
        arena: &mut FlatArena,
        cursors: &mut [SiblingHandle],
        root: NodeIndex,
        text: NameText<'_>,
        start: Offset,
        end: Offset,
    ) {
        let (text, start, end) = (<&str>::from(text), u32::from(start), u32::from(end));
        let Some(source) = text.get(
            usize::try_from(start).unwrap_or(usize::MAX)
                ..usize::try_from(end).unwrap_or(usize::MAX),
        ) else {
            return;
        };
        let mut from = start;
        let mut previous = None;
        for (index, character) in source.char_indices() {
            let kind = if character.is_whitespace() || character == '\u{feff}' {
                Extra::Whitespace
            } else {
                Extra::Error
            };
            let at = start + u32::try_from(index).unwrap_or(u32::MAX);
            if let Some(before) = previous
                && before != kind
            {
                self.arena.insert_leaf(
                    arena,
                    cursors,
                    root,
                    RawLeaf {
                        kind: Kind::Extra(before),
                        span: Span::new(from, at),
                        decoded: DecodedIndex(NO_INDEX),
                    },
                );
                from = at;
            }
            previous = Some(kind);
        }
        if let Some(kind) = previous {
            self.arena.insert_leaf(
                arena,
                cursors,
                root,
                RawLeaf {
                    kind: Kind::Extra(kind),
                    span: Span::new(from, end),
                    decoded: DecodedIndex(NO_INDEX),
                },
            );
        }
    }
}

/// Collects lexed tokens, hashbang, and comments from `parsed` into sorted `RawLeaf` entries.
fn collect_raw_leaves(
    parsed: &ParserReturn<'_>,
    decoded: &[OxcDecoded],
    out: &mut NumberedWriter<'_, '_, '_, impl ryo_language::Instruments>,
    leaves: &mut Vec<RawLeaf>,
) {
    leaves.clear();
    let needed = parsed.tokens.len()
        + parsed.program.comments.len()
        + usize::from(parsed.program.hashbang.is_some());
    if leaves.capacity() < needed {
        leaves.reserve(needed);
    }
    for token in &parsed.tokens {
        if token.start() < token.end() {
            let span = Span::new(token.start(), token.end());
            let mapped = match token_kind(token.kind()) {
                Ok(token) => Kind::Token(token),
                Err(unrecognized) => {
                    let message = format!("unrecognized parser token: {unrecognized:?}");
                    out.diagnose(
                        NameText::from(message.as_str()),
                        Offset::from(span.start),
                        Offset::from(span.end),
                    );
                    Kind::Extra(Extra::Error)
                }
            };
            let mut raw = RawLeaf {
                kind: mapped,
                span,
                decoded: DecodedIndex(NO_INDEX),
            };
            let found = match decoded.binary_search_by_key(&(span.start, span.end), |entry| {
                (entry.span.start, entry.span.end)
            }) {
                Ok(index) => decoded.get(index),
                Err(_) => None,
            };
            if let Some(entry) = found {
                raw.kind = Kind::Token(entry.token_kind);
                raw.decoded = entry.range;
            }
            leaves.push(raw);
        }
    }
    if let Some(hashbang) = &parsed.program.hashbang {
        leaves.push(RawLeaf {
            kind: Kind::Extra(Extra::Hashbang),
            span: hashbang.span,
            decoded: DecodedIndex(NO_INDEX),
        });
    }
    for comment in &parsed.program.comments {
        leaves.push(RawLeaf {
            kind: Kind::Token(if comment.is_line() {
                Token::Line
            } else {
                Token::Block
            }),
            span: comment.span,
            decoded: DecodedIndex(NO_INDEX),
        });
    }
    leaves.sort_unstable_by_key(|leaf| leaf.span.start);
}

/// Attach tokens, comments, hashbang and gaps in source order.
pub(crate) trait LeafProjection {
    /// Attach tokens, comments, hashbang and gaps in source order.
    fn attach_leaves(
        &self,
        parsed: &ParserReturn<'_>,
        source: NameText<'_>,
        length: Offset,
        root: NodeIndex,
        scratch: &mut OxcWalkScratch,
        out: &mut NumberedWriter<'_, '_, '_, impl ryo_language::Instruments>,
    );
}

impl<I: ryo_language::Instruments, A: LeafPlacement> LeafProjection for ProjectionService<I, A> {
    fn attach_leaves(
        &self,
        parsed: &ParserReturn<'_>,
        source: NameText<'_>,
        length: Offset,
        root: NodeIndex,
        scratch: &mut OxcWalkScratch,
        out: &mut NumberedWriter<'_, '_, '_, impl ryo_language::Instruments>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(OxcPasses.attach_leaves)
            )));

        collect_raw_leaves(parsed, &scratch.decoded, out, &mut scratch.raw_leaves);
        let arena = &mut scratch.arena;
        let cursors = out.sibling_scratch();
        cursors.clear();
        cursors.extend(
            arena
                .nodes
                .iter()
                .map(|node| SiblingHandle(node.first_child.0)),
        );
        let needed_leaves = scratch.raw_leaves.len().saturating_mul(2_usize);
        if arena.leaves.capacity() < needed_leaves {
            arena.leaves.reserve(needed_leaves);
        }
        let mut end = 0_u32;
        for &token in &scratch.raw_leaves {
            if token.span.start > end {
                self.gap(
                    arena,
                    cursors,
                    root,
                    source,
                    Offset::from(end),
                    Offset::from(token.span.start),
                );
            }
            end = token.span.end;
            self.arena.insert_leaf(arena, cursors, root, token);
        }
        let readable = u32::try_from(<&str>::from(source).len()).unwrap_or(u32::MAX);
        if end < readable {
            self.gap(
                arena,
                cursors,
                root,
                source,
                Offset::from(end),
                Offset::from(readable),
            );
        }
        let length_bytes = u32::from(length);
        if readable < length_bytes {
            self.arena.insert_leaf(
                arena,
                cursors,
                root,
                RawLeaf {
                    kind: Kind::Extra(Extra::Error),
                    span: Span::new(readable, length_bytes),
                    decoded: DecodedIndex(NO_INDEX),
                },
            );
        }
        if cursors.capacity() > SCRATCH_RETAIN_LIMIT {
            *cursors = Vec::new();
        } else {
            cursors.clear();
        }

        self.instruments.leave(mark, &[]);
    }
}
