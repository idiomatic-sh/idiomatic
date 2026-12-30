//! Standalone stateless `ParserServicePort` implementation, reusable worker storage,
//! delimiter pair precomputation, and direct `FlatTreeBuilder` preorder flattener.

use crate::constants::{
    BYTES_PER_NODE_ESTIMATE, DRAFT_RETAIN_CAP, FLATTEN_STACK_INIT_CAP, FRAMES_RETAIN_CAP,
    GO_ERR_TRAILING_TOKENS, MIN_NODE_CAP, NODES_RETAIN_CAP, PARSE_STACK_INIT_CAP,
    TOKENS_RETAIN_CAP, VALUE_STACK_INIT_CAP,
};
use crate::lexer;
use crate::parser_decl;
use crate::parser_expr;
use crate::parser_for;
use crate::parser_frames::{GoDeclFrame, GoParseFrame, GoTopLevelPhase};
use crate::parser_params;
use crate::parser_postfix;
use crate::parser_state::{GoDraftInvariant, GoParserState};
use crate::parser_stmt;
use crate::parser_stmt_frames::GoSwitchGuardCtx;
use crate::parser_switch;
use crate::parser_types;
#[cfg(test)]
use crate::schema::LookaheadSteps;
use crate::schema::{ExprNest, GoDraftNodeId, GoMatchDelim, GoSourceSlice, GoSyntaxMsg, GoTokPos};
use crate::syntax::{GoField, GoNodeKind};
use crate::tokens::{GoLexKind, GoLexToken, GoOperator, GoParseSummary};
use ryo_parser::{
    BufferCapacity, DraftFlattenStep, DraftTreeArena, FlatTree, FlatTreeBuilder, NodeIndex,
    ParseError, ParsedTree, ParserSource, SourceOffset,
};

/// One entry on the O(N) delimiter-matching stack.
#[derive(Clone, Copy, Debug)]
struct DelimStackEntry {
    /// Token index of the opening delimiter (`(`, `[`, or `{`).
    open_idx: GoTokPos,
    /// Matching closing delimiter token kind (`)`, `]`, or `}`).
    expected_close: GoLexKind,
}

/// Passive reusable worker-local scratch storage for pure-Rust Go 1.24 flat preorder parsing.
#[derive(Debug)]
pub struct GoParserStorage {
    /// Contiguous 16-byte flat preorder node builder.
    builder: FlatTreeBuilder<GoNodeKind, GoField>,
    /// Parent preorder index aligned 1-to-1 with `builder` nodes (`NodeIndex::ROOT` for root).
    parents: Vec<NodeIndex>,
    /// Operator token tag aligned 1-to-1 with `builder` nodes.
    operators: Vec<GoOperator>,
    /// Pre-lexed Go token stream ending with `GoLexKind::Eof`.
    tokens: Vec<GoLexToken>,
    /// Precomputed O(1) bidirectional matching delimiter table (`open <-> close`), cleared after parse.
    matching_delim: Vec<GoMatchDelim>,
    /// Reusable shared linked draft AST arena, cleared after preorder flattening.
    draft: DraftTreeArena<GoNodeKind, GoField, GoOperator>,
    /// Reusable explicit iterative continuation stack.
    frames: Vec<GoParseFrame>,
    /// Reusable explicit completed-node result stack.
    values: Vec<GoDraftNodeId>,
    /// Reusable explicit delimiter-matching stack.
    delim_stack: Vec<DelimStackEntry>,
    /// Test-only lookahead step count from the most recent parse.
    #[cfg(test)]
    pub(crate) last_lookahead_steps: LookaheadSteps,
}

impl GoParserStorage {
    /// Allocate fresh empty worker-local scratch storage with modest initial capacities.
    #[must_use = "returns fresh reusable Go parser storage"]
    pub fn empty() -> Self {
        Self {
            builder: FlatTreeBuilder::with_capacity(
                BufferCapacity::from(MIN_NODE_CAP),
                BufferCapacity::from(FLATTEN_STACK_INIT_CAP),
            ),
            parents: Vec::new(),
            operators: Vec::new(),
            tokens: Vec::new(),
            matching_delim: Vec::new(),
            draft: DraftTreeArena::empty(),
            frames: Vec::with_capacity(PARSE_STACK_INIT_CAP),
            values: Vec::with_capacity(VALUE_STACK_INIT_CAP),
            delim_stack: Vec::with_capacity(FLATTEN_STACK_INIT_CAP),
            #[cfg(test)]
            last_lookahead_steps: LookaheadSteps(0_usize),
        }
    }

    /// Borrow the validated flat preorder AST from the most recent successful parse.
    ///
    /// # Errors
    /// Returns [`ParseError::EmptyTree`] or [`ParseError::UnclosedBuilderFrames`] if no valid tree
    /// is currently held in storage.
    #[inline]
    pub fn tree(&self) -> Result<FlatTree<'_, GoNodeKind, GoField>, ParseError> {
        self.builder.finish()
    }

    /// Borrow the pre-lexed Go lexical tokens from the most recent parse.
    #[must_use = "returns the pre-lexed Go lexical token slice"]
    #[inline]
    pub fn tokens(&self) -> &[GoLexToken] {
        self.tokens.as_slice()
    }

    /// Borrow the 1-to-1 preorder parent index table aligned with [`Self::tree`].
    #[must_use = "returns the preorder parent index slice"]
    #[inline]
    pub fn parents(&self) -> &[NodeIndex] {
        self.parents.as_slice()
    }

    /// Borrow the 1-to-1 preorder operator tag table aligned with [`Self::tree`].
    #[must_use = "returns the preorder operator tag slice"]
    #[inline]
    pub fn operators(&self) -> &[GoOperator] {
        self.operators.as_slice()
    }

    /// Total retained element capacity across primary reusable AST/parser buffers.
    #[must_use = "returns total retained Go parser buffer element capacity"]
    pub fn retained_capacity(&self) -> BufferCapacity {
        let total = usize::from(self.builder.retained_capacity())
            .saturating_add(self.parents.capacity())
            .saturating_add(self.operators.capacity())
            .saturating_add(self.tokens.capacity())
            .saturating_add(self.matching_delim.capacity())
            .saturating_add(usize::from(self.draft.retained_capacity()))
            .saturating_add(self.frames.capacity())
            .saturating_add(self.values.capacity())
            .saturating_add(self.delim_stack.capacity());
        BufferCapacity::from(total)
    }

    /// Clear all per-file state and shrink retained scratch capacities back to bounded caps.
    pub fn reset_storage(&mut self) {
        self.builder.reset(
            BufferCapacity::from(NODES_RETAIN_CAP),
            BufferCapacity::from(FRAMES_RETAIN_CAP),
        );
        self.parents.clear();
        if self.parents.capacity() > NODES_RETAIN_CAP {
            self.parents.shrink_to(NODES_RETAIN_CAP);
        }
        self.operators.clear();
        if self.operators.capacity() > NODES_RETAIN_CAP {
            self.operators.shrink_to(NODES_RETAIN_CAP);
        }
        self.tokens.clear();
        if self.tokens.capacity() > TOKENS_RETAIN_CAP {
            self.tokens.shrink_to(TOKENS_RETAIN_CAP);
        }
        self.release_parse_scratch();
    }

    /// Release oversized temporary parse-only scratch buffers immediately after flattening.
    fn release_parse_scratch(&mut self) {
        self.draft.release_scratch(
            BufferCapacity::from(DRAFT_RETAIN_CAP),
            BufferCapacity::from(FRAMES_RETAIN_CAP),
        );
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
    }

    /// Precompute bidirectional matching delimiter indices (`open <-> close`) in one O(N) stack pass.
    fn compute_matching_delims(&mut self) -> Result<(), ParseError> {
        let token_count = self.tokens.len();
        if self.matching_delim.capacity() < token_count {
            self.matching_delim
                .reserve(token_count.saturating_sub(self.matching_delim.len()));
        }
        self.matching_delim.resize(token_count, GoMatchDelim::NONE);
        for (idx, tok) in self.tokens.iter().enumerate() {
            if tok.kind == GoLexKind::Lparen {
                self.delim_stack.push(DelimStackEntry {
                    open_idx: GoTokPos(idx),
                    expected_close: GoLexKind::Rparen,
                });
            } else if tok.kind == GoLexKind::Lbrack {
                self.delim_stack.push(DelimStackEntry {
                    open_idx: GoTokPos(idx),
                    expected_close: GoLexKind::Rbrack,
                });
            } else if tok.kind == GoLexKind::Lbrace {
                self.delim_stack.push(DelimStackEntry {
                    open_idx: GoTokPos(idx),
                    expected_close: GoLexKind::Rbrace,
                });
            } else if matches!(
                tok.kind,
                GoLexKind::Rparen | GoLexKind::Rbrack | GoLexKind::Rbrace
            ) {
                if let Some(&entry) = self.delim_stack.last()
                    && entry.expected_close == tok.kind
                {
                    match self.delim_stack.pop() {
                        Some(_) | None => {}
                    }
                    let open_u32 = u32::from(ryo_parser::checked_node_index(entry.open_idx.0)?);
                    let close_u32 = u32::from(ryo_parser::checked_node_index(idx)?);
                    if let Some(slot) = self.matching_delim.get_mut(entry.open_idx.0) {
                        *slot = GoMatchDelim(close_u32);
                    }
                    if let Some(slot) = self.matching_delim.get_mut(idx) {
                        *slot = GoMatchDelim(open_u32);
                    }
                }
            } else {
                // Non-delimiter token.
            }
        }
        self.delim_stack.clear();
        if self.delim_stack.capacity() > FRAMES_RETAIN_CAP {
            self.delim_stack.shrink_to(FRAMES_RETAIN_CAP);
        }
        Ok(())
    }

    /// Flatten linked `draft` rooted at index `0` directly into `FlatTreeBuilder`, `parents`, and `operators`.
    fn flatten_draft(&mut self) -> Result<(), ParseError> {
        let draft_len = usize::from(self.draft.node_count());
        if self.parents.capacity() < draft_len {
            self.parents
                .reserve(draft_len.saturating_sub(self.parents.len()));
        }
        if self.operators.capacity() < draft_len {
            self.operators
                .reserve(draft_len.saturating_sub(self.operators.len()));
        }
        self.draft.begin_flatten(NodeIndex::ROOT)?;
        loop {
            match self.draft.step_flatten(&mut self.builder)? {
                DraftFlattenStep::Emitted(emitted) => {
                    self.parents.push(emitted.parent_index);
                    self.operators.push(emitted.node.meta());
                }
                DraftFlattenStep::Done => return Ok(()),
            }
        }
    }

    /// Execute the single top-level iterative frame-dispatch loop into `self.draft`.
    fn run_parse_state(
        &mut self,
        text: GoSourceSlice<'_>,
        src_len: SourceOffset,
        bom_len: SourceOffset,
    ) -> Result<(), ParseError> {
        let mut state = GoParserState {
            source: text,
            src_len,
            tokens: self.tokens.as_slice(),
            matching_delim: self.matching_delim.as_slice(),
            pos: GoTokPos::ZERO,
            draft: &mut self.draft,
            frames: &mut self.frames,
            values: &mut self.values,
            xnest: ExprNest::ZERO,
            guard_ctx: GoSwitchGuardCtx::Normal,
            draft_invariant: GoDraftInvariant::Valid,
            #[cfg(test)]
            lookahead_steps: LookaheadSteps(0_usize),
        };
        let root = state.alloc_node(GoNodeKind::SourceFile, bom_len, src_len);
        state
            .frames
            .push(GoParseFrame::Decl(GoDeclFrame::TopLevelNext {
                root,
                last_child: GoDraftNodeId::NONE,
                phase: GoTopLevelPhase::ExpectPackage,
            }));
        while let Some(frame) = state.frames.pop() {
            match frame {
                GoParseFrame::Decl(sub) => parser_decl::step(&mut state, sub)?,
                GoParseFrame::Type(sub) => parser_types::step(&mut state, sub)?,
                GoParseFrame::Param(sub) => parser_params::step(&mut state, sub)?,
                GoParseFrame::Stmt(sub) => parser_stmt::step(&mut state, sub)?,
                GoParseFrame::For(sub) => parser_for::step(&mut state, sub)?,
                GoParseFrame::Switch(sub) => parser_switch::step(&mut state, sub)?,
                GoParseFrame::Expr(sub) => parser_expr::step(&mut state, sub)?,
                GoParseFrame::Postfix(sub) => parser_postfix::step(&mut state, sub)?,
            }
            if state.draft_invariant == GoDraftInvariant::Violated {
                return Err(ParseError::NodeIndexOverflow { index: usize::MAX });
            }
        }
        if state.cur().kind != GoLexKind::Eof {
            return Err(state.err_here(GoSyntaxMsg(GO_ERR_TRAILING_TOKENS)));
        }
        state.set_end(root, src_len);
        if state.draft_invariant == GoDraftInvariant::Violated {
            return Err(ParseError::NodeIndexOverflow { index: usize::MAX });
        }
        #[cfg(test)]
        {
            self.last_lookahead_steps = state.lookahead_steps;
        }
        Ok(())
    }

    /// Parse `source` into `self`, validate the resulting flat tree, and lend it to the caller.
    /// Parse `source` iteratively into this storage and lend a validated flat preorder Go AST.
    ///
    /// # Errors
    /// Returns [`ParseError`] when `source` violates Go 1.24 syntax, overflows 32-bit bounds, or
    /// fails structural validation.
    pub fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, GoNodeKind, GoField, GoParseSummary>, ParseError> {
        let text = source.as_ref();
        let src_len = ryo_parser::checked_offset(text.len())?;
        self.reset_storage();

        let summary = lexer::lex_go(source, &mut self.tokens)?;
        self.compute_matching_delims()?;

        let est_nodes = (text.len() / BYTES_PER_NODE_ESTIMATE).max(MIN_NODE_CAP);
        self.draft.reserve(BufferCapacity::from(est_nodes));

        if let Err(err) = self.run_parse_state(GoSourceSlice(text), src_len, summary.bom_len) {
            self.reset_storage();
            return Err(err);
        }

        let flatten_res = self.flatten_draft();
        self.release_parse_scratch();
        if let Err(err) = flatten_res {
            self.reset_storage();
            return Err(err);
        }

        if let Err(err) = self.builder.finish_and_validate(source) {
            self.reset_storage();
            return Err(err);
        }

        let tree = self.builder.finish()?;
        Ok(ParsedTree {
            tree,
            extra: summary,
        })
    }
}
