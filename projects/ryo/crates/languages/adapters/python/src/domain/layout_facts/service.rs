//! The `layout_facts` service: implementation of `LayoutFacts` over the tokens of a walked file.

use super::interface::LayoutFacts;
use super::types::{FileLines, IndentationRegion, LinePlace, LinkIndex, TokenAt};
use crate::domain::model_lexical::constants::NO_NODE;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;
use crate::domain::node::types::SyntaxFile;
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use crate::domain::token_links::types::{LinkKind, Opener, Pairing, TokenLink};
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSpan, Count, Integer, Offset, Position, SyntaxCompleteness, TreeRead as _};

/// The closing bracket of an opening one.
const fn closing(open: Token) -> Option<Token> {
    if matches!(open, Token::Lpar) {
        Some(Token::Rpar)
    } else if matches!(open, Token::Lsqb) {
        Some(Token::Rsqb)
    } else if matches!(open, Token::Lbrace) {
        Some(Token::Rbrace)
    } else {
        None
    }
}

/// What the token `id` is linked to in one column of the index; none where it has no such link, and for an id that is no token
/// of the file's own tree.
fn linked(index: &LinkIndex, column: &[Position], id: Position) -> Option<Position> {
    let place = u32::from(id).checked_sub(u32::from(index.first))?;
    column
        .get(usize::from(NodeService.index_of(Position::from(place))))
        .copied()
        .filter(|found| *found != NO_NODE)
}

/// Python token layout and indentation services.
#[derive(Debug)]
pub(crate) struct LayoutFactsService<I> {
    /// Kit selected by the provider.
    instruments: I,
}

impl<I: ryo_language::Instruments> LayoutFactsService<I> {
    /// Binds the measuring kit at link time.
    #[must_use = "returns an indentation scanner"]
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Collects all indentation regions, stopping on a broken token pair.
    fn scan(
        &self,
        file: &SyntaxFile<'_>,
        regions: &mut Vec<IndentationRegion>,
        open: &mut Vec<IndentationRegion>,
    ) -> SyntaxCompleteness {
        regions.clear();
        open.clear();
        if file.completeness.lexical == SyntaxCompleteness::Incomplete {
            return SyntaxCompleteness::Incomplete;
        }
        let Ok(length) = u32::try_from(<&str>::from(file.text).len()) else {
            return SyntaxCompleteness::Incomplete;
        };
        regions.push(IndentationRegion {
            id: Position::from(0_u32),
            parent: Position::from(0_u32),
            span: ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(length),
            },
            indentation_end: Offset::from(0_u32),
        });
        for TokenAt { id, token } in self.tokens(file) {
            let span = file.table.span_of(id);
            if token == Token::Indent {
                if span.start > span.end || u32::from(span.end) > length {
                    return SyntaxCompleteness::Incomplete;
                }
                open.push(IndentationRegion {
                    id,
                    parent: open
                        .last()
                        .map_or(Position::from(0_u32), |region| region.id),
                    span: ByteSpan {
                        start: span.start,
                        end: span.end,
                    },
                    indentation_end: span.end,
                });
            } else if token == Token::Dedent {
                let Some(mut region) = open.pop() else {
                    return SyntaxCompleteness::Incomplete;
                };
                if span.end < region.indentation_end || u32::from(span.end) > length {
                    return SyntaxCompleteness::Incomplete;
                }
                region.span.end = span.end;
                regions.push(region);
            } else if token == Token::Errortoken
                && (span.start != span.end || u32::from(span.end) != length)
            {
                return SyntaxCompleteness::Incomplete;
            } else {
                // Any other token opens and closes no region.
            }
        }
        if !open.is_empty() {
            return SyntaxCompleteness::Incomplete;
        }
        regions.sort_unstable_by_key(|region| region.id);
        SyntaxCompleteness::Complete
    }
}

impl<I: ryo_language::Instruments> LayoutFacts for LayoutFactsService<I> {
    fn tokens<'f>(&self, file: &SyntaxFile<'f>) -> impl Iterator<Item = TokenAt> + use<'f, I> {
        let table = file.table;
        let from = u32::try_from(usize::from(table.node_count())).unwrap_or(u32::MAX);
        let to = u32::from(NodeService.own_end(file));
        (from..to).filter_map(move |id| {
            let pos = Position::from(id);
            match kind_of(table.kind_of(pos)) {
                Kind::Token(token) => Some(TokenAt { id: pos, token }),
                Kind::Node(_) | Kind::Extra(_) => None,
            }
        })
    }

    fn token_links<F>(
        &self,
        file: &SyntaxFile<'_>,
        stack: &mut Vec<Opener>,
        each: &mut F,
    ) -> Pairing
    where
        F: FnMut(TokenLink),
    {
        stack.clear();
        let mut pairing = Pairing::Whole;
        let mut previous: Option<Position> = None;
        for TokenAt { id, token } in self.tokens(file) {
            if token == Token::Errortoken {
                pairing = Pairing::Lost;
                previous = None;
                stack.clear();
                continue;
            }
            let mut paired = None;
            let mut enclosing = stack.last().map(|opener| opener.at);
            if closing(token).is_some() {
                stack.push(Opener { token, at: id });
            } else if matches!(token, Token::Rpar | Token::Rsqb | Token::Rbrace) {
                match stack.pop() {
                    Some(opener) if closing(opener.token) == Some(token) => {
                        paired = Some(opener.at);
                        enclosing = stack.last().map(|around| around.at);
                    }
                    Some(_) | None => {
                        pairing = Pairing::Lost;
                        stack.clear();
                        enclosing = None;
                    }
                }
            } else {
                // Any other token opens and closes nothing.
            }
            if let Some(source) = previous.replace(id) {
                each(TokenLink {
                    source,
                    target: id,
                    kind: LinkKind::Next,
                });
            }
            if let Some(source) = paired {
                each(TokenLink {
                    source,
                    target: id,
                    kind: LinkKind::Matching,
                });
            }
            if let Some(target) = enclosing {
                each(TokenLink {
                    source: id,
                    target,
                    kind: LinkKind::Enclosing,
                });
            }
        }
        if !stack.is_empty() {
            pairing = Pairing::Lost;
            stack.clear();
        }
        pairing
    }

    fn link_index(&self, file: &SyntaxFile<'_>, stack: &mut Vec<Opener>, index: &mut LinkIndex) {
        let first = u32::try_from(usize::from(file.table.node_count())).unwrap_or(u32::MAX);
        let places = usize::from(NodeService.index_of(Position::from(
            u32::from(NodeService.own_end(file)).saturating_sub(first),
        )));
        index.first = Position::from(first);
        for column in [
            &mut index.next,
            &mut index.previous,
            &mut index.pair,
            &mut index.around,
        ] {
            column.clear();
            column.resize(places, NO_NODE);
        }
        let put = |column: &mut Vec<Position>, at: Position, linked_to: Position| {
            if let Some(slot) = column.get_mut(usize::from(
                NodeService.index_of(Position::from(u32::from(at).saturating_sub(first))),
            )) {
                *slot = linked_to;
            }
        };
        let (next, previous, pair, around) = (
            &mut index.next,
            &mut index.previous,
            &mut index.pair,
            &mut index.around,
        );
        index.pairing = self.token_links(file, stack, &mut |link| match link.kind {
            LinkKind::Next => {
                put(next, link.source, link.target);
                put(previous, link.target, link.source);
            }
            LinkKind::Matching => {
                put(pair, link.source, link.target);
                put(pair, link.target, link.source);
            }
            LinkKind::Enclosing => put(around, link.source, link.target),
        });
    }

    fn links_from<F>(&self, index: &LinkIndex, id: Position, each: &mut F)
    where
        F: FnMut(TokenLink),
    {
        if let Some(target) = linked(index, &index.around, id) {
            each(TokenLink {
                source: id,
                target,
                kind: LinkKind::Enclosing,
            });
        }
        if let Some(target) = linked(index, &index.next, id) {
            each(TokenLink {
                source: id,
                target,
                kind: LinkKind::Next,
            });
        }
        if let Some(target) = linked(index, &index.pair, id).filter(|closer| *closer > id) {
            each(TokenLink {
                source: id,
                target,
                kind: LinkKind::Matching,
            });
        }
    }

    fn links_to<F>(&self, index: &LinkIndex, id: Position, each: &mut F)
    where
        F: FnMut(TokenLink),
    {
        if let Some(source) = linked(index, &index.previous, id) {
            each(TokenLink {
                source,
                target: id,
                kind: LinkKind::Next,
            });
        }
        if let Some(source) = linked(index, &index.pair, id).filter(|opener| *opener < id) {
            each(TokenLink {
                source,
                target: id,
                kind: LinkKind::Matching,
            });
        }
        let mut inside = linked(index, &index.next, id);
        while let Some(source) = inside {
            if linked(index, &index.around, source) != Some(id) {
                break;
            }
            each(TokenLink {
                source,
                target: id,
                kind: LinkKind::Enclosing,
            });
            let closer = linked(index, &index.pair, source).filter(|closer| *closer > source);
            if let Some(closer) = closer
                && linked(index, &index.around, closer) == Some(id)
            {
                each(TokenLink {
                    source: closer,
                    target: id,
                    kind: LinkKind::Enclosing,
                });
            }
            inside = linked(index, &index.next, closer.unwrap_or(source));
        }
    }

    fn line_starts(&self, file: &SyntaxFile<'_>, lines: &mut FileLines) {
        lines.0.clear();
        lines.0.push(Offset::from(0_u32));
        let bytes = <&str>::from(file.text).as_bytes();
        lines
            .0
            .extend(bytes.iter().enumerate().filter_map(|(at, &byte)| {
                let next = at.saturating_add(1_usize);
                let newline = byte == b'\n' || (byte == b'\r' && bytes.get(next) != Some(&b'\n'));
                newline.then(|| Offset::from(u32::try_from(next).unwrap_or(u32::MAX)))
            }));
    }

    fn line_place_near(&self, lines: &FileLines, offset: Offset, near: Count) -> LinePlace {
        let starts = &lines.0;
        let from = usize::from(near)
            .saturating_sub(1_usize)
            .min(starts.len().saturating_sub(1_usize));
        let line = if starts.get(from).is_some_and(|start| *start <= offset) {
            let mut low = from;
            let mut step = 1_usize;
            while starts
                .get(low.saturating_add(step))
                .is_some_and(|start| *start <= offset)
            {
                low = low.saturating_add(step);
                step = step.saturating_mul(2_usize);
            }
            let high = low.saturating_add(step).min(starts.len());
            let tail = starts
                .get(low.saturating_add(1_usize)..high)
                .unwrap_or_default();
            low.saturating_add(1_usize)
                .saturating_add(tail.partition_point(|start| *start <= offset))
        } else {
            starts.partition_point(|start| *start <= offset)
        }
        .max(1_usize);
        let start = starts
            .get(line.saturating_sub(1_usize))
            .copied()
            .unwrap_or(Offset::from(0_u32));
        LinePlace {
            line: Integer::from(i64::try_from(line).unwrap_or(i64::MAX)),
            column: Integer::from(i64::from(
                u32::from(offset).saturating_sub(u32::from(start)),
            )),
        }
    }

    #[cfg(test)]
    fn line_place(&self, lines: &FileLines, offset: Offset) -> LinePlace {
        let line = lines
            .0
            .partition_point(|start| *start <= offset)
            .max(1_usize);
        let start = lines
            .0
            .get(line.saturating_sub(1_usize))
            .copied()
            .unwrap_or(Offset::from(0_u32));
        LinePlace {
            line: Integer::from(i64::try_from(line).unwrap_or(i64::MAX)),
            column: Integer::from(i64::from(
                u32::from(offset).saturating_sub(u32::from(start)),
            )),
        }
    }

    fn indent_regions(
        &self,
        file: &SyntaxFile<'_>,
        regions: &mut Vec<IndentationRegion>,
        open: &mut Vec<IndentationRegion>,
    ) -> SyntaxCompleteness {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LayoutFactsService.indent_regions)
            )));
        let status = self.scan(file, regions, open);
        self.instruments.leave(mark, &[]);
        status
    }
}
