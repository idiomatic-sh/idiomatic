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

/// Result of advancing a container frame's child cursor for one target offset.
enum ChildEnter {
    /// Enter a child container covering `target`.
    Enter(ContainerFrame),
    /// No child container covers `target`.
    Stay,
}

/// Advance `verb_idx` past spans ending before `line_start` and check membership.
fn check_verbatim(
    sorted_verbatim: &[VerbatimSpan],
    verb_idx: &mut usize,
    line_start: usize,
) -> VerbatimMembership {
    while sorted_verbatim
        .get(*verb_idx)
        .is_some_and(|span| span.end.0 <= line_start)
    {
        *verb_idx = verb_idx.saturating_add(1_usize);
    }
    if sorted_verbatim
        .get(*verb_idx)
        .is_some_and(|span| line_start >= span.start.0 && line_start < span.end.0)
    {
        VerbatimMembership::Inside
    } else {
        VerbatimMembership::Outside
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
    let mut verb_idx = 0_usize;
    let mut steps = 0_usize;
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
                && check_verbatim(&sorted_verbatim, &mut verb_idx, line_start)
                    == VerbatimMembership::Outside
            {
                let owner =
                    advance_deepest_container(nodes, &mut stack, line_start, bom_shift, &mut steps);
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
            && check_verbatim(&sorted_verbatim, &mut verb_idx, line_start)
                == VerbatimMembership::Outside
        {
            let owner =
                advance_deepest_container(nodes, &mut stack, line_start, bom_shift, &mut steps);
            collector.push(
                owner,
                Kind::Token(Token::BlankLine),
                FieldCode::NO_FIELD,
                schemas::file_span(collector.bom, SourcePos(line_start), SourcePos(line_end)),
                TokenSignificance::Trivia,
            );
        }
    }
    steps
}

/// Scan `top`'s remaining children for the first container covering `target`.
fn find_entering_child(
    nodes: &[MdNodeRecord],
    top: &mut ContainerFrame,
    target: usize,
    steps: &mut usize,
) -> ChildEnter {
    while let NodeLink::Node(child) = top.next_child {
        *steps = steps.saturating_add(1_usize);
        let Some(child_rec) = nodes.get(usize::try_from(child.0).unwrap_or(usize::MAX)) else {
            top.next_child = NodeLink::None;
            break;
        };
        let c_start = usize::try_from(u32::from(child_rec.span.start)).unwrap_or(usize::MAX);
        let c_end = usize::try_from(u32::from(child_rec.span.end)).unwrap_or(0_usize);
        if c_start > target {
            break;
        }
        top.next_child = child_rec.next_sibling;
        if target <= c_end
            && matches!(
                child_rec.kind,
                Node::Blockquote | Node::List | Node::ListItem | Node::FootnoteDefinition
            )
        {
            return ChildEnter::Enter(ContainerFrame {
                node: child,
                end: c_end,
                next_child: child_rec.first_child,
            });
        }
    }
    ChildEnter::Stay
}

/// Advance the monotonic container cursor stack to the deepest container covering `offset`.
fn advance_deepest_container(
    nodes: &[MdNodeRecord],
    stack: &mut Vec<ContainerFrame>,
    offset: usize,
    bom_shift: usize,
    steps: &mut usize,
) -> MdNode {
    let target = offset.saturating_add(bom_shift);
    while stack.len() > 1_usize && stack.last().is_some_and(|frame| target > frame.end) {
        stack.truncate(stack.len().saturating_sub(1_usize));
    }
    loop {
        let Some(top) = stack.last_mut() else {
            return MdNode(0_u32);
        };
        match find_entering_child(nodes, top, target, steps) {
            ChildEnter::Enter(frame) => stack.push(frame),
            ChildEnter::Stay => {
                return stack.last().map_or(MdNode(0_u32), |frame| frame.node);
            }
        }
    }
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
        let start = buckets.get(idx).copied().unwrap_or(TokenIndex(0_u32));
        let end = buckets
            .get(idx.saturating_add(1_usize))
            .copied()
            .unwrap_or(start);
        *range = TokenRange { start, end };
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
