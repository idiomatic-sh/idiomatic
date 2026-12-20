//! The `layout_facts` service: implementation of `LayoutFactsServicePort` over the tokens of a walked file.
use super::interface::LayoutFactsServicePort;
use super::interface::LayoutScanServicePort;
use super::types::LayoutFactsInputs;
use super::types::{FileLines, IndentationRegion, IndentationRegions, LinePlace, LinkIndex};
use crate::domain::model_lexical::constants::NO_NODE;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::token_links::interface::TokenLinksServicePort;
use crate::domain::token_links::interface::TokenScanServicePort as _;
use crate::domain::token_links::types::{LinkKind, OpenerStack, Pairing, TokenAt, TokenLink};
use crate::domain::tokens::types::Token;
use ryo_language::ByteSpan;
use ryo_language::Count;
use ryo_language::Element;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::SignedCellCount;
use ryo_language::TableOrdinal;
use ryo_language::author::types::SyntaxCompleteness;

/// Python token layout and indentation services.
#[derive(Debug)]
pub(super) struct LayoutFactsService<I, Source, Out = ()> {
    /// Worker inputs or a borrow of the selected worker.
    source: Source,
    /// Kit selected by the provider.
    instruments: I,
    /// Destination borrowed by a bound projection.
    emit: Out,
}

impl<I: Instruments, G: NodeServicePort, L: TokenLinksServicePort>
    LayoutFactsService<I, LayoutFactsInputs<G, L>>
{
    /// Binds the measuring kit at link time.
    #[must_use = "returns an indentation scanner"]
    pub(super) const fn new(nodes: G, links: L, instruments: I) -> Self {
        Self {
            source: LayoutFactsInputs { nodes, links },
            instruments,
            emit: (),
        }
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
            let span = Element::from((file.table, id)).span;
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

    /// What the token `id` is linked to in one column of the index; none where it has no such link, and for an id that is no token
    /// of the file's own tree.
    fn linked(&self, index: &LinkIndex, column: &[Position], id: Position) -> Option<Position> {
        let place = u32::from(id).checked_sub(u32::from(index.first))?;
        column
            .get(usize::from(
                self.source.nodes.index_of(Position::from(place)),
            ))
            .copied()
            .filter(|found| *found != NO_NODE)
    }
}

impl<I: Instruments, G: NodeServicePort, L: TokenLinksServicePort> LayoutFactsServicePort
    for LayoutFactsService<I, LayoutFactsInputs<G, L>>
{
    fn tokens<'f>(
        &self,
        file: &SyntaxFile<'f>,
    ) -> impl Iterator<Item = TokenAt> + use<'f, I, G, L> {
        let table = file.table;
        let from = TableOrdinal::from_index(usize::from(FileSummary::from(table).nodes)).0;
        let to = u32::from(self.source.nodes.own_end(file));
        (from..to).filter_map(move |id| {
            let pos = Position::from(id);
            match syntax_types::kind_of(Element::from((table, pos)).kind) {
                Kind::Token(token) => Some(TokenAt { id: pos, token }),
                Kind::Node(_) | Kind::Extra(_) => None,
            }
        })
    }

    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Scan<'a, Out: FnMut(TokenLink) + 'a>
        = LayoutFactsService<&'a I, &'a Self, &'a mut Out>
    where
        Self: 'a;
    fn link_index(&self, file: &SyntaxFile<'_>, stack: &mut OpenerStack, index: &mut LinkIndex) {
        let first = TableOrdinal::from_index(usize::from(FileSummary::from(file.table).nodes)).0;
        let places = usize::from(self.source.nodes.index_of(Position::from(
            u32::from(self.source.nodes.own_end(file)).saturating_sub(first),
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
                self.source
                    .nodes
                    .index_of(Position::from(u32::from(at).saturating_sub(first))),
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
        index.pairing = Self::Scan::from((self, &mut |link: TokenLink| match link.kind {
            LinkKind::Next => {
                put(next, link.source, link.target);
                put(previous, link.target, link.source);
            }
            LinkKind::Matching => {
                put(pair, link.source, link.target);
                put(pair, link.target, link.source);
            }
            LinkKind::Enclosing => put(around, link.source, link.target),
        }))
        .token_links(file, stack);
    }

    fn links_from(&self, index: &LinkIndex, id: Position) -> impl Iterator<Item = TokenLink> {
        let edge = move |target, kind| TokenLink {
            source: id,
            target,
            kind,
        };
        [
            self.linked(index, &index.around, id)
                .map(|at| edge(at, LinkKind::Enclosing)),
            self.linked(index, &index.next, id)
                .map(|at| edge(at, LinkKind::Next)),
            self.linked(index, &index.pair, id)
                .filter(|closer| *closer > id)
                .map(|at| edge(at, LinkKind::Matching)),
        ]
        .into_iter()
        .flatten()
    }

    fn links_to(&self, index: &LinkIndex, id: Position) -> impl Iterator<Item = TokenLink> {
        let edge = move |source, kind| TokenLink {
            source,
            target: id,
            kind,
        };
        let direct = [
            self.linked(index, &index.previous, id)
                .map(|at| edge(at, LinkKind::Next)),
            self.linked(index, &index.pair, id)
                .filter(|opener| *opener < id)
                .map(|at| edge(at, LinkKind::Matching)),
        ];
        // A nested pair contributes both endpoints. Jump over its contents.
        let first = self.linked(index, &index.next, id);
        // Each step consumes at least one token, even when a nested pair is skipped.
        let enclosed = (0..index.next.len()).scan(first, move |inside, _| {
            let source = inside.take()?;
            if self.linked(index, &index.around, source) != Some(id) {
                return None;
            }
            let closer = self
                .linked(index, &index.pair, source)
                .filter(|closer| *closer > source);
            *inside = self.linked(index, &index.next, closer.unwrap_or(source));
            Some([
                Some(edge(source, LinkKind::Enclosing)),
                closer
                    .filter(|at| self.linked(index, &index.around, *at) == Some(id))
                    .map(|at| edge(at, LinkKind::Enclosing)),
            ])
        });
        direct.into_iter().chain(enclosed.flatten()).flatten()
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
                newline.then(|| Offset::from(TableOrdinal::from_index(next).0))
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
            line: Integer::from(SignedCellCount::from_index(line).0),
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
        regions: &mut IndentationRegions,
        open: &mut IndentationRegions,
    ) -> SyntaxCompleteness {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(LayoutFactsService.indent_regions)
        )));
        let status = self.scan(file, regions, open);
        self.instruments.leave(mark, &[]);
        status
    }
}

impl<'a, I: Instruments, Worker: LayoutFactsServicePort<Recorder = I>, Out>
    From<(&'a Worker, &'a mut Out)> for LayoutFactsService<&'a I, &'a Worker, &'a mut Out>
{
    fn from((worker, emit): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            source: worker,
            instruments: worker.instruments(),
            emit,
        }
    }
}

impl<I: Instruments, G: NodeServicePort, L: TokenLinksServicePort, Out: FnMut(TokenLink)>
    LayoutScanServicePort
    for LayoutFactsService<&I, &LayoutFactsService<I, LayoutFactsInputs<G, L>>, &mut Out>
{
    fn token_links(&mut self, file: &SyntaxFile<'_>, stack: &mut OpenerStack) -> Pairing {
        let worker = self.source;
        L::Scan::from((&worker.source.links, &mut *self.emit)).scan(worker.tokens(file), stack)
    }
}
