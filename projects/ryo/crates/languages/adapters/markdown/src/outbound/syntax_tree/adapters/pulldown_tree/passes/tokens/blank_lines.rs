//! O(N + B) monotonic blank-line token emission and O(N + T) per-owner token bucketing.

use super::super::super::schemas;
use super::super::super::types::{
    MdNode, MdNodeRecord, NodeLink, OwnedToken, SourcePos, TokenIndex, TokenRange, VerbatimSpan,
};
use super::TokenCollector;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::FieldCode;
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSignificance};

/// Active container cursor frame for O(N + B) monotonic blank-line ownership lookup.
struct ContainerFrame {
    /// Owning container node handle (`Document`, `Blockquote`, `List`, `ListItem`, `FootnoteDefinition`).
    node: MdNode,
    /// Inclusive end byte offset of this container (`usize::MAX` for root `Document`).
    end: usize,
    /// Next uninspected direct child of `node` in ascending `span.start` order.
    next_child: NodeLink,
}

/// Whether the line currently being scanned contains only blank characters so far.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BlankLineState {
    /// Only spaces/tabs seen on the line so far.
    Blank,
    /// At least one non-blank byte seen on the line.
    NonBlank,
}

/// Whether `line_start` falls inside a verbatim block span.
#[derive(Clone, Copy, PartialEq, Eq)]
enum VerbatimMembership {
    /// Line lies inside a verbatim block and must not emit a blank-line token.
    Inside,
    /// Line lies outside all verbatim blocks.
    Outside,
}

/// Stateful monotonic cursor tracking verbatim spans and deepest enclosing container.
struct BlankLineCursor<'a> {
    /// Arena records for container boundary queries.
    nodes: &'a [MdNodeRecord],
    /// Verbatim spans sorted by `(start, end)` for O(1) amortized membership checks.
    sorted_verbatim: Vec<VerbatimSpan>,
    /// Current cursor index into `sorted_verbatim`.
    verb_idx: usize,
    /// Monotonic active container stack rooted at `Document`.
    stack: Vec<ContainerFrame>,
    /// Leading BOM byte shift.
    bom_shift: usize,
    /// Diagnostic step counter verifying amortized O(N) traversal.
    steps: usize,
}

impl BlankLineCursor<'_> {
    /// Advance `self.verb_idx` past spans ending before `line_start` and check membership.
    fn check_verbatim(&mut self, line_start: usize) -> VerbatimMembership {
        while self
            .sorted_verbatim
            .get(self.verb_idx)
            .is_some_and(|span| span.end.0 <= line_start)
        {
            self.verb_idx = self.verb_idx.saturating_add(1_usize);
        }
        if self
            .sorted_verbatim
            .get(self.verb_idx)
            .is_some_and(|span| line_start >= span.start.0 && line_start < span.end.0)
        {
            VerbatimMembership::Inside
        } else {
            VerbatimMembership::Outside
        }
    }

    /// Advance the monotonic container cursor stack to the deepest container covering `offset`.
    fn advance_deepest_container(&mut self, offset: usize) -> MdNode {
        let target = offset.saturating_add(self.bom_shift);
        while self.stack.len() > 1_usize
            && self.stack.last().is_some_and(|frame| target > frame.end)
        {
            if self.stack.pop().is_none() {
                break;
            }
        }
        loop {
            let next_child = match self.stack.last() {
                Some(top) => top.next_child,
                None => return MdNode(0_u32),
            };
            let NodeLink::Node(child) = next_child else {
                return self.stack.last().map_or(MdNode(0_u32), |frame| frame.node);
            };
            self.steps = self.steps.saturating_add(1_usize);
            let Some(child_rec) = self
                .nodes
                .get(usize::try_from(child.0).unwrap_or(usize::MAX))
            else {
                if let Some(top) = self.stack.last_mut() {
                    top.next_child = NodeLink::None;
                }
                return self.stack.last().map_or(MdNode(0_u32), |frame| frame.node);
            };
            let c_start = usize::try_from(u32::from(child_rec.span.start)).unwrap_or(usize::MAX);
            let c_end = usize::try_from(u32::from(child_rec.span.end)).unwrap_or(0_usize);
            if c_start > target {
                return self.stack.last().map_or(MdNode(0_u32), |frame| frame.node);
            }
            if let Some(top) = self.stack.last_mut() {
                top.next_child = child_rec.next_sibling;
            }
            if target <= c_end
                && matches!(
                    child_rec.kind,
                    Node::Blockquote | Node::List | Node::ListItem | Node::FootnoteDefinition
                )
            {
                self.stack.push(ContainerFrame {
                    node: child,
                    end: c_end,
                    next_child: child_rec.first_child,
                });
            }
        }
    }
}

/// Emit `Token::BlankLine` (trivia) for every blank line outside verbatim blocks in O(N + B).
pub(super) fn emit_blank_lines(
    collector: &mut TokenCollector<'_>,
    nodes: &[MdNodeRecord],
    verbatim_spans: &[VerbatimSpan],
) -> usize {
    let bytes = collector.source.0.as_bytes();
    if bytes.is_empty() {
        return 0_usize;
    }
    let mut sorted_verbatim = verbatim_spans.to_vec();
    sorted_verbatim.sort_unstable_by_key(|span| (span.start.0, span.end.0));
    let bom_shift = usize::try_from(u32::from(collector.bom)).unwrap_or(0_usize);
    let root_first = nodes
        .first()
        .map_or(NodeLink::None, |root| root.first_child);
    let mut stack = Vec::with_capacity(8_usize);
    stack.push(ContainerFrame {
        node: MdNode(0_u32),
        end: usize::MAX,
        next_child: root_first,
    });
    let mut cursor = BlankLineCursor {
        nodes,
        sorted_verbatim,
        verb_idx: 0_usize,
        stack,
        bom_shift,
        steps: 0_usize,
    };
    let mut line_start = 0_usize;
    let mut state = BlankLineState::Blank;

    for (idx, &byte) in bytes.iter().enumerate() {
        if byte == b'\n' {
            let line_end =
                if idx > line_start && bytes.get(idx.saturating_sub(1_usize)) == Some(&b'\r') {
                    idx.saturating_sub(1_usize)
                } else {
                    idx
                };
            if state == BlankLineState::Blank
                && cursor.check_verbatim(line_start) == VerbatimMembership::Outside
            {
                let owner = cursor.advance_deepest_container(line_start);
                collector.push(
                    owner,
                    Kind::Token(Token::BlankLine),
                    FieldCode::NO_FIELD,
                    schemas::file_span(collector.bom, SourcePos(line_start), SourcePos(line_end)),
                    TokenSignificance::Trivia,
                );
            }
            line_start = idx.saturating_add(1_usize);
            state = BlankLineState::Blank;
        } else if byte == b'\r' {
            let is_crlf = bytes.get(idx.saturating_add(1_usize)) == Some(&b'\n');
            if !is_crlf {
                state = BlankLineState::NonBlank;
            }
        } else if !matches!(byte, b' ' | b'\t') {
            state = BlankLineState::NonBlank;
        } else {
            // Horizontal whitespace preserves blank-line status.
        }
    }

    if line_start < bytes.len() {
        let end = bytes.len();
        let line_end = if end > line_start && bytes.get(end.saturating_sub(1_usize)) == Some(&b'\r')
        {
            end.saturating_sub(1_usize)
        } else {
            end
        };
        if state == BlankLineState::Blank
            && cursor.check_verbatim(line_start) == VerbatimMembership::Outside
        {
            let owner = cursor.advance_deepest_container(line_start);
            collector.push(
                owner,
                Kind::Token(Token::BlankLine),
                FieldCode::NO_FIELD,
                schemas::file_span(collector.bom, SourcePos(line_start), SourcePos(line_end)),
                TokenSignificance::Trivia,
            );
        }
    }
    cursor.steps
}

/// Group `raw_tokens` contiguously by owning `MdNode` into `(tokens, ranges)` in O(N + T log T).
pub(super) fn bucket_tokens(
    node_count: usize,
    mut raw_tokens: Vec<OwnedToken>,
) -> (Box<[SyntaxToken]>, Box<[TokenRange]>) {
    let mut ranges = vec![
        TokenRange {
            start: TokenIndex(0_u32),
            end: TokenIndex(0_u32),
        };
        node_count
    ];
    let Some(first_raw) = raw_tokens.first().copied() else {
        return (Box::new([]), ranges.into_boxed_slice());
    };
    if node_count == 0_usize {
        return (Box::new([]), Box::new([]));
    }
    // One global sort before stable counting-sort scatter guarantees every owner bucket is sorted.
    raw_tokens
        .sort_unstable_by_key(|item| (item.token.span.start, item.token.span.end, item.owner.0));
    let mut buckets = vec![TokenIndex(0_u32); node_count.saturating_add(1_usize)];
    for item in &raw_tokens {
        let idx = usize::try_from(item.owner.0).unwrap_or(usize::MAX);
        if let Some(slot) = buckets.get_mut(idx.saturating_add(1_usize)) {
            slot.0 = slot.0.saturating_add(1_u32);
        }
    }
    let mut running = 0_u32;
    for slot in &mut buckets {
        running = running.saturating_add(slot.0);
        slot.0 = running;
    }
    for (idx, range) in ranges.iter_mut().enumerate() {
        if let Some(&start) = buckets.get(idx) {
            let mut end = start;
            if let Some(&next_start) = buckets.get(idx.saturating_add(1_usize)) {
                end = next_start;
            }
            *range = TokenRange { start, end };
        }
    }
    let mut tokens = vec![first_raw.token; raw_tokens.len()];
    for item in &raw_tokens {
        let idx = usize::try_from(item.owner.0).unwrap_or(usize::MAX);
        if let Some(cursor) = buckets.get_mut(idx) {
            let dst = usize::try_from(cursor.0).unwrap_or(usize::MAX);
            if let Some(slot) = tokens.get_mut(dst) {
                *slot = item.token;
            }
            cursor.0 = cursor.0.saturating_add(1_u32);
        }
    }
    (tokens.into_boxed_slice(), ranges.into_boxed_slice())
}
