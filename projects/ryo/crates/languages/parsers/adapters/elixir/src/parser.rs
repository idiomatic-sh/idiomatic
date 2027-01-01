//! Standalone stateless `ParserServicePort` implementation, reusable worker storage,
//! delimiter pair precomputation, direct `FlatTreeBuilder` flattener, and invariant validation.

use crate::blocks;
use crate::constants::{
    BYTES_PER_NODE_ESTIMATE, COMMENTS_RETAIN_CAP, DRAFT_RETAIN_CAP, ELIXIR_ERR_TRAILING,
    FRAMES_RETAIN_CAP, MIN_NODE_CAP, NODES_RETAIN_CAP, TOKENS_RETAIN_CAP,
};
use crate::draft_arena::ElixirDraftArena;
use crate::expr;
use crate::flat_buffer::{ElixirFlatBuffer, ElixirOpenHandle};
use crate::frames::{ElixirBlockKind, ElixirParseFrame, ElixirSepState};
use crate::items;
use crate::lexer_state::{ElixirLexOutputs, ElixirLexState};
use crate::operators::Operator;
use crate::parser_state::ElixirParserState;
use crate::postfix;
use crate::schema::{ExDraftNodeId, ExMatchDelim, ExSyntaxMsg, ExTokPos};
use crate::syntax::{CommentSpan, Field, LexFlag, NodeKind};
use crate::tokens::{LexKind, LexToken, ParseSummary};
use ryo_parser::tree::errors::{InvariantError, ParseError};
use ryo_parser::tree::schema::{NodeIndex, SourceOffset};
use ryo_parser::tree::types::{
    BufferCapacity, BuilderCapacity, FlatTree, LeafClass, ParsedTree, ParserSource, SiblingLink,
    SourceSpan,
};

/// One iterative preorder flattening frame over [`ElixirDraftArena`].
#[derive(Clone, Copy, Debug)]
enum ElixirFlattenFrame {
    /// Emit this draft node and descend into its children if any.
    Enter(NodeIndex),
    /// Close an open branch handle in `ElixirFlatBuffer`.
    Exit {
        /// Open flat-tree handle to close.
        handle: ElixirOpenHandle,
        /// Exclusive end byte offset of the branch.
        end: SourceOffset,
    },
}

/// Kind of closing token expected on the delimiter-matching stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ElixirDelimExpect {
    /// Closing `)`.
    RParen,
    /// Closing `]`.
    RBracket,
    /// Closing `}`.
    RBrace,
    /// Closing `>>`.
    RBitstring,
    /// Closing `end` matching `do` or `fn`.
    KwEnd,
    /// Closing `}` matching `#{` interpolation.
    InterpEnd,
}

/// Closed classification of a lexical token for O(N) delimiter pairing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ElixirDelimRole {
    /// Opening delimiter expecting this closing token.
    Open(ElixirDelimExpect),
    /// Closing delimiter matching this expected kind.
    Close(ElixirDelimExpect),
    /// Non-delimiter token.
    Other,
}

/// Classify `kind` as an opening delimiter, closing delimiter, or non-delimiter token.
#[inline]
const fn classify_delim(kind: LexKind) -> ElixirDelimRole {
    if matches!(kind, LexKind::LParen) {
        return ElixirDelimRole::Open(ElixirDelimExpect::RParen);
    }
    if matches!(kind, LexKind::LBracket) {
        return ElixirDelimRole::Open(ElixirDelimExpect::RBracket);
    }
    if matches!(kind, LexKind::LBrace) {
        return ElixirDelimRole::Open(ElixirDelimExpect::RBrace);
    }
    if matches!(kind, LexKind::LBitstring) {
        return ElixirDelimRole::Open(ElixirDelimExpect::RBitstring);
    }
    if matches!(kind, LexKind::KwDo | LexKind::KwFn) {
        return ElixirDelimRole::Open(ElixirDelimExpect::KwEnd);
    }
    if matches!(kind, LexKind::InterpStart) {
        return ElixirDelimRole::Open(ElixirDelimExpect::InterpEnd);
    }
    if matches!(kind, LexKind::RParen) {
        return ElixirDelimRole::Close(ElixirDelimExpect::RParen);
    }
    if matches!(kind, LexKind::RBracket) {
        return ElixirDelimRole::Close(ElixirDelimExpect::RBracket);
    }
    if matches!(kind, LexKind::RBrace) {
        return ElixirDelimRole::Close(ElixirDelimExpect::RBrace);
    }
    if matches!(kind, LexKind::RBitstring) {
        return ElixirDelimRole::Close(ElixirDelimExpect::RBitstring);
    }
    if matches!(kind, LexKind::KwEnd) {
        return ElixirDelimRole::Close(ElixirDelimExpect::KwEnd);
    }
    if matches!(kind, LexKind::InterpEnd) {
        return ElixirDelimRole::Close(ElixirDelimExpect::InterpEnd);
    }
    ElixirDelimRole::Other
}

/// One entry on the O(N) delimiter-matching stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ElixirDelimStackEntry {
    /// Token index of the opening delimiter.
    tok_idx: ExTokPos,
    /// Closing delimiter expected to match this opener.
    expect: ElixirDelimExpect,
}

/// Passive reusable worker-local scratch storage for pure-Rust Elixir flat preorder parsing.
#[derive(Debug)]
pub struct Storage {
    /// Contiguous 16-byte flat preorder node buffer.
    builder: ElixirFlatBuffer,
    /// Operator token tag aligned 1-to-1 with `builder` nodes.
    operators: Vec<Operator>,
    /// Pre-lexed Elixir token stream ending with `LexKind::Eof`.
    tokens: Vec<LexToken>,
    /// Full-source `#` comment spans captured during lexing in byte order.
    comment_spans: Vec<CommentSpan>,
    /// Precomputed O(1) bidirectional matching delimiter table (`open <-> close`), cleared after parse.
    matching_delim: Vec<ExMatchDelim>,
    /// Reusable passive linked draft AST arena, cleared after preorder flattening.
    draft: ElixirDraftArena,
    /// Reusable explicit iterative preorder flattening stack.
    flatten_stack: Vec<ElixirFlattenFrame>,
    /// Reusable explicit iterative parser continuation stack.
    frames: Vec<ElixirParseFrame>,
    /// Reusable explicit completed-node result stack.
    values: Vec<ExDraftNodeId>,
    /// Reusable explicit delimiter-matching stack.
    delim_stack: Vec<ElixirDelimStackEntry>,
    /// Reusable explicit lexer mode stack.
    lex_modes: Vec<ElixirLexState>,
}

impl Storage {
    /// Allocate fresh empty worker-local scratch storage with zero initial heap allocations.
    #[must_use = "returns fresh reusable Elixir parser storage"]
    #[inline]
    pub fn empty() -> Self {
        Self {
            builder: ElixirFlatBuffer::with_capacity(BuilderCapacity {
                nodes: BufferCapacity::from(0_usize),
                frames: BufferCapacity::from(0_usize),
            }),
            operators: Vec::new(),
            tokens: Vec::new(),
            comment_spans: Vec::new(),
            matching_delim: Vec::new(),
            draft: ElixirDraftArena::empty(),
            flatten_stack: Vec::new(),
            frames: Vec::new(),
            values: Vec::new(),
            delim_stack: Vec::new(),
            lex_modes: Vec::new(),
        }
    }

    /// Borrow the validated flat preorder AST from the most recent successful parse.
    ///
    /// # Errors
    /// Returns [`ParseError::EmptyTree`] or [`ParseError::UnclosedBuilderFrames`] if no valid tree
    /// is currently held in storage.
    #[inline]
    pub fn tree(&self) -> Result<FlatTree<'_, NodeKind, Field>, ParseError> {
        self.builder.finish()
    }

    /// Borrow the 1-to-1 preorder operator tag slice aligned with [`Self::tree`].
    #[must_use = "returns the 1-to-1 preorder operator tag slice"]
    #[inline]
    pub fn operators(&self) -> &[Operator] {
        self.operators.as_slice()
    }

    /// Borrow the pre-lexed Elixir lexical token slice from the most recent parse.
    #[must_use = "returns the pre-lexed Elixir lexical token slice"]
    #[inline]
    pub fn tokens(&self) -> &[LexToken] {
        self.tokens.as_slice()
    }

    /// Borrow the byte-ordered `#` comment spans captured during the most recent parse.
    #[must_use = "returns the byte-ordered Elixir comment spans slice"]
    #[inline]
    pub fn comment_spans(&self) -> &[CommentSpan] {
        self.comment_spans.as_slice()
    }

    /// Current retained draft-arena capacity in elements (used to verify pre-return shrink).
    #[cfg(test)]
    pub(crate) fn draft_capacity(&self) -> BufferCapacity {
        self.draft.retained_node_capacity()
    }

    /// Current retained parser continuation-frame stack capacity in elements.
    #[cfg(test)]
    pub(crate) fn frames_capacity(&self) -> BufferCapacity {
        BufferCapacity::from(self.frames.capacity())
    }

    /// Current retained `FlatTreeBuilder` open-frame stack capacity in elements.
    #[cfg(test)]
    pub(crate) fn builder_frame_capacity(&self) -> BufferCapacity {
        self.builder.retained_frame_capacity()
    }

    /// Total retained element capacity across primary reusable AST/parser buffers.
    #[must_use = "returns total retained Elixir parser buffer element capacity"]
    pub fn retained_capacity(&self) -> BufferCapacity {
        let total = usize::from(self.builder.retained_capacity())
            .saturating_add(self.operators.capacity())
            .saturating_add(self.tokens.capacity())
            .saturating_add(self.comment_spans.capacity())
            .saturating_add(self.matching_delim.capacity())
            .saturating_add(usize::from(self.draft.retained_capacity()))
            .saturating_add(self.flatten_stack.capacity())
            .saturating_add(self.frames.capacity())
            .saturating_add(self.values.capacity())
            .saturating_add(self.delim_stack.capacity())
            .saturating_add(self.lex_modes.capacity());
        BufferCapacity::from(total)
    }

    /// Clear all per-file state and shrink retained scratch capacities back to bounded caps.
    pub fn reset_storage(&mut self) {
        self.builder.reset(BuilderCapacity {
            nodes: BufferCapacity::from(NODES_RETAIN_CAP),
            frames: BufferCapacity::from(FRAMES_RETAIN_CAP),
        });
        self.operators.clear();
        if self.operators.capacity() > NODES_RETAIN_CAP {
            self.operators.shrink_to(NODES_RETAIN_CAP);
        }
        self.tokens.clear();
        if self.tokens.capacity() > TOKENS_RETAIN_CAP {
            self.tokens.shrink_to(TOKENS_RETAIN_CAP);
        }
        self.comment_spans.clear();
        if self.comment_spans.capacity() > COMMENTS_RETAIN_CAP {
            self.comment_spans.shrink_to(COMMENTS_RETAIN_CAP);
        }
        self.release_parse_scratch();
    }

    /// Flatten linked `self.draft` rooted at `root_draft` directly into `self.builder` and `operators`.
    fn flatten_draft(&mut self, root_draft: ExDraftNodeId) -> Result<(), ParseError> {
        let draft_len = usize::from(self.draft.node_count());
        let root_idx = NodeIndex::try_from(root_draft.0)?;
        if self.operators.capacity() < draft_len {
            self.operators
                .reserve(draft_len.saturating_sub(self.operators.len()));
        }
        self.flatten_stack.clear();
        if self.flatten_stack.capacity() > FRAMES_RETAIN_CAP {
            self.flatten_stack.shrink_to(FRAMES_RETAIN_CAP);
        }
        self.flatten_stack.push(ElixirFlattenFrame::Enter(root_idx));
        while let Some(frame) = self.flatten_stack.pop() {
            match frame {
                ElixirFlattenFrame::Enter(draft_idx) => {
                    let node = *self.draft.get(draft_idx)?;
                    if let SiblingLink::Node(next_sib) = node.next_sibling() {
                        self.flatten_stack.push(ElixirFlattenFrame::Enter(next_sib));
                    }
                    if let SiblingLink::Node(first_child) = node.first_child() {
                        let handle =
                            self.builder
                                .open_node(node.kind(), node.field(), node.start())?;
                        self.operators.push(node.meta().op);
                        self.flatten_stack.push(ElixirFlattenFrame::Exit {
                            handle,
                            end: node.end(),
                        });
                        self.flatten_stack
                            .push(ElixirFlattenFrame::Enter(first_child));
                    } else {
                        let leaf_idx = self.builder.push_leaf(
                            node.kind(),
                            node.field(),
                            SourceSpan::range(node.start(), node.end()),
                        )?;
                        debug_assert!(
                            u32::from(leaf_idx) < u32::MAX,
                            "leaf preorder index must be valid"
                        );
                        self.operators.push(node.meta().op);
                    }
                }
                ElixirFlattenFrame::Exit { handle, end } => {
                    let closed = self.builder.close_node(handle, end)?;
                    debug_assert_eq!(closed, handle.index(), "closed Elixir branch must match");
                }
            }
        }
        Ok(())
    }

    /// Parse `source` iteratively into `self` and lend a validated flat preorder tree.
    ///
    /// # Errors
    /// Returns [`ParseError`] when `source` violates Elixir syntax, overflows 32-bit bounds, or
    /// fails structural validation.
    pub fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, NodeKind, Field, ParseSummary>, ParseError> {
        let text = source.as_ref();
        let src_len = SourceOffset::try_from(text.len())?;
        self.reset_storage();

        let lex_out = ElixirLexOutputs {
            tokens: &mut self.tokens,
            comments: &mut self.comment_spans,
            modes: &mut self.lex_modes,
        };
        let summary = match lex_out.lex_elixir(source) {
            Ok(summary) => summary,
            Err(err) => {
                self.reset_storage();
                return Err(err);
            }
        };
        if let Err(err) = self.compute_matching_delims() {
            self.reset_storage();
            return Err(err);
        }

        let est_nodes = text
            .len()
            .saturating_div(BYTES_PER_NODE_ESTIMATE)
            .max(MIN_NODE_CAP);
        self.draft.reserve(BufferCapacity::from(est_nodes));

        let root_draft = {
            let mut state = ElixirParserState {
                src_len,
                tokens: self.tokens.as_slice(),
                matching_delim: self.matching_delim.as_slice(),
                pos: ExTokPos::ZERO,
                draft: &mut self.draft,
                frames: &mut self.frames,
                values: &mut self.values,
            };
            parse_draft_source(&mut state)
        };

        let root_draft = match root_draft {
            Ok(root) => root,
            Err(err) => {
                self.reset_storage();
                return Err(err);
            }
        };

        self.release_pre_flatten_scratch();
        let flatten_res = self.flatten_draft(root_draft);
        self.release_post_flatten_scratch();
        if let Err(err) = flatten_res {
            self.reset_storage();
            return Err(err);
        }

        if let Err(err) = self.builder.validate_finished(source) {
            self.reset_storage();
            return Err(err);
        }
        if let Err(err) = self.validate_extra(source) {
            self.reset_storage();
            return Err(err);
        }

        let tree = self.builder.finish()?;
        Ok(ParsedTree {
            tree,
            extra: summary,
        })
    }

    /// Release parse-only stacks no longer needed once draft construction completes (before flattening).
    fn release_pre_flatten_scratch(&mut self) {
        self.matching_delim.clear();
        if self.matching_delim.capacity() > TOKENS_RETAIN_CAP {
            self.matching_delim.shrink_to(TOKENS_RETAIN_CAP);
        }
        self.frames.clear();
        if self.frames.capacity() > FRAMES_RETAIN_CAP {
            self.frames.shrink_to(FRAMES_RETAIN_CAP);
        }
        self.values.clear();
        if self.values.capacity() > FRAMES_RETAIN_CAP {
            self.values.shrink_to(FRAMES_RETAIN_CAP);
        }
        self.delim_stack.clear();
        if self.delim_stack.capacity() > FRAMES_RETAIN_CAP {
            self.delim_stack.shrink_to(FRAMES_RETAIN_CAP);
        }
        self.lex_modes.clear();
        if self.lex_modes.capacity() > FRAMES_RETAIN_CAP {
            self.lex_modes.shrink_to(FRAMES_RETAIN_CAP);
        }
    }

    /// Release draft and flattener buffers immediately after flattening before returning `ParsedTree`.
    fn release_post_flatten_scratch(&mut self) {
        self.draft
            .release_scratch(BufferCapacity::from(DRAFT_RETAIN_CAP));
        self.flatten_stack.clear();
        if self.flatten_stack.capacity() > FRAMES_RETAIN_CAP {
            self.flatten_stack.shrink_to(FRAMES_RETAIN_CAP);
        }
    }

    /// Release all oversized temporary parse-only scratch buffers.
    fn release_parse_scratch(&mut self) {
        self.release_pre_flatten_scratch();
        self.release_post_flatten_scratch();
    }

    /// Precompute bidirectional matching delimiter indices (`open <-> close`) in one O(N) stack pass.
    fn compute_matching_delims(&mut self) -> Result<(), ParseError> {
        let token_count = self.tokens.len();
        if self.matching_delim.capacity() < token_count {
            self.matching_delim
                .reserve(token_count.saturating_sub(self.matching_delim.len()));
        }
        self.matching_delim.resize(token_count, ExMatchDelim::NONE);
        for (idx, tok) in self.tokens.iter().enumerate() {
            match classify_delim(tok.kind) {
                ElixirDelimRole::Open(expect) => self.delim_stack.push(ElixirDelimStackEntry {
                    tok_idx: ExTokPos(idx),
                    expect,
                }),
                ElixirDelimRole::Close(got) => {
                    if let Some(&entry) = self.delim_stack.last()
                        && entry.expect == got
                    {
                        match self.delim_stack.pop() {
                            Some(_) | None => {}
                        }
                        let open_u32 = u32::from(NodeIndex::try_from(entry.tok_idx.0)?);
                        let close_u32 = u32::from(NodeIndex::try_from(idx)?);
                        if let Some(slot) = self.matching_delim.get_mut(entry.tok_idx.0) {
                            *slot = ExMatchDelim(close_u32);
                        }
                        if let Some(slot) = self.matching_delim.get_mut(idx) {
                            *slot = ExMatchDelim(open_u32);
                        }
                    }
                }
                ElixirDelimRole::Other => {}
            }
        }
        self.delim_stack.clear();
        if self.delim_stack.capacity() > FRAMES_RETAIN_CAP {
            self.delim_stack.shrink_to(FRAMES_RETAIN_CAP);
        }
        Ok(())
    }

    /// Validate Elixir-specific side tables (parallel `operators`, leaf invariant, sorted `comment_spans`).
    fn validate_extra(&self, source: ParserSource<'_>) -> Result<(), ParseError> {
        let tree = self.builder.finish()?;
        let nodes = tree.as_slice();
        if self.operators.len() != nodes.len() {
            return Err(ParseError::InvalidTree(InvariantError::NodeOutOfBounds {
                index: u32::from(NodeIndex::try_from(self.operators.len())?),
                len: nodes.len(),
            }));
        }
        for (raw_idx, &flat) in nodes.iter().enumerate() {
            let idx = NodeIndex::try_from(raw_idx)?;
            if flat.kind().is_leaf() == LexFlag::Yes && flat.leaf_class(idx) != LeafClass::Leaf {
                return Err(ParseError::InvalidTree(InvariantError::InvalidSubtreeEnd {
                    index: u32::from(idx),
                    subtree_end: u32::from(flat.subtree_end()),
                    node_count: nodes.len(),
                }));
            }
        }
        source
            .validate_monotonic_spans(
                self.comment_spans
                    .iter()
                    .map(|comment| SourceSpan::range(comment.start, comment.end)),
            )
            .map_err(ParseError::from)
    }
}

/// Parse a complete Elixir file into a draft `NodeKind::Source` using the iterative trampoline.
pub(super) fn parse_draft_source(
    state: &mut ElixirParserState<'_>,
) -> Result<ExDraftNodeId, ParseError> {
    let root = state.alloc_node(
        NodeKind::Source,
        SourceOffset::ZERO,
        state.src_len,
        Operator::None,
    )?;
    state.frames.push(ElixirParseFrame::BlockSeq {
        container: root,
        last_child: ExDraftNodeId::NONE,
        kind: ElixirBlockKind::Source,
        sep: ElixirSepState::Start,
    });
    while let Some(frame) = state.frames.pop() {
        step_frame(state, frame)?;
    }
    if state.cur().kind != LexKind::Eof {
        return Err(state.err_here(ExSyntaxMsg(ELIXIR_ERR_TRAILING)));
    }
    Ok(root)
}

/// Dispatch one iterative [`ElixirParseFrame`] without recursion.
pub(super) fn step_frame(
    state: &mut ElixirParserState<'_>,
    frame: ElixirParseFrame,
) -> Result<(), ParseError> {
    match frame {
        ElixirParseFrame::BlockSeq {
            container,
            last_child,
            kind,
            sep,
        } => blocks::step_block_seq(state, container, last_child, kind, sep),
        ElixirParseFrame::BlockSeqAfter {
            container,
            last_child,
            kind,
        } => blocks::step_block_seq_after(state, container, last_child, kind),
        ElixirParseFrame::StabAfterArgs { stab, owner, form } => {
            blocks::step_stab_after_args(state, stab, owner, form)
        }
        ElixirParseFrame::StabAfterEmptyArgs { stab, owner } => {
            blocks::step_stab_after_empty_args(state, stab, owner)
        }
        ElixirParseFrame::StabAfterGuard { stab, args, owner } => {
            blocks::step_stab_after_guard(state, stab, args, owner)
        }
        ElixirParseFrame::StabFinish { stab, body } => blocks::step_stab_finish(state, stab, body),
        ElixirParseFrame::ExprStart {
            min_bp,
            do_policy,
            comma_policy,
        } => expr::step_expr_start(state, min_bp, do_policy, comma_policy),
        ElixirParseFrame::ExprLoop {
            min_bp,
            do_policy,
            comma_policy,
        } => postfix::step_expr_loop(state, min_bp, do_policy, comma_policy),
        ElixirParseFrame::UnaryFinish { node } => postfix::step_unary_finish(state, node),
        ElixirParseFrame::BinaryFinish { node } => postfix::step_binary_finish(state, node),
        ElixirParseFrame::AccessFinish { node } => postfix::step_access_finish(state, node),
        ElixirParseFrame::DotTupleFinish { dot } => postfix::step_dot_tuple_finish(state, dot),
        ElixirParseFrame::DotQuotedFinish { dot, call } => {
            postfix::step_dot_quoted_finish(state, dot, call)
        }
        ElixirParseFrame::CallArgsFinish { call } => postfix::step_call_args_finish(state, call),
        ElixirParseFrame::DoBlockFinish { call } => postfix::step_do_block_finish(state, call),
        ElixirParseFrame::StructAfterMod { map, struct_node } => {
            items::step_struct_after_mod(state, map, struct_node)
        }
        ElixirParseFrame::MapFinish { map } => items::step_map_finish(state, map),
        ElixirParseFrame::ItemList { cursor } => items::step_item_list(state, cursor),
        ElixirParseFrame::ItemListAfter { cursor } => items::step_item_list_after(state, cursor),
        ElixirParseFrame::PairFinish { pair } => items::step_pair_finish(state, pair),
        ElixirParseFrame::BarKeywordsFinish { bar } => items::step_bar_keywords_finish(state, bar),
        ElixirParseFrame::QuotedLit {
            node,
            last_child,
            kind,
        } => items::step_quoted_lit(state, node, last_child, kind),
        ElixirParseFrame::QuotedLitAfterInterp {
            node,
            last_child,
            kind,
        } => items::step_quoted_lit_after_interp(state, node, last_child, kind),
    }
}
