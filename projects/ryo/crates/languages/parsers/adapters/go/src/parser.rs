//! Standalone stateless `ParserServicePort` implementation, reusable worker storage,
//! delimiter pair precomputation, and direct `FlatTreeBuilder` preorder flattener.

use crate::constants::{
    BYTES_PER_NODE_ESTIMATE, DRAFT_RETAIN_CAP, FLATTEN_STACK_INIT_CAP, FRAMES_RETAIN_CAP,
    MAX_RETAINED_CAPACITY, MIN_NODE_CAP, NODES_RETAIN_CAP, PARSE_STACK_INIT_CAP, TOKENS_RETAIN_CAP,
    VALUE_STACK_INIT_CAP,
};
use crate::lexer;
use crate::parser_frames::{GoDeclFrame, GoParseFrame, GoSwitchGuardCtx, GoTopLevelPhase};
use crate::parser_state::{GoDraftArena, GoDraftInvariant, GoParserState};
use crate::syntax::{GoField, GoNodeKind, GoParseSummary};
use crate::tokens::{GoLexKind, GoLexToken, GoOperator};
use ryo_parser::{
    BufferCapacity, FlatNode, FlatTree, FlatTreeBuilder, NO_NODE, NodeIndex, ParseError,
    ParsedTree, ParserServicePort, ParserSessionServicePort, ParserSource,
    ParserStorageServicePort, checked_node_index, checked_offset,
};

/// Stateless pure-Rust Go 1.24 flat preorder parser implementing [`ParserServicePort`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GoParser;

/// Reusable worker-local scratch storage owned by callers of [`GoParser`].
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
    matching_delim: Vec<u32>,
    /// Reusable shared linked draft AST arena, cleared after preorder flattening.
    draft: GoDraftArena,
    /// Reusable explicit iterative continuation stack.
    frames: Vec<GoParseFrame>,
    /// Reusable explicit completed-node result stack.
    values: Vec<u32>,
    /// Reusable explicit delimiter-matching stack.
    delim_stack: Vec<(usize, GoLexKind)>,
    /// Test-only lookahead step count from the most recent parse.
    #[cfg(test)]
    pub(crate) last_lookahead_steps: usize,
}

/// Borrowed parse session binding [`GoParser`] with caller-owned [`GoParserStorage`].
#[derive(Debug)]
pub struct GoParserSession<'a> {
    /// Borrowed stateless Go parser instance.
    parser: &'a GoParser,
    /// Borrowed reusable worker-local parser storage.
    storage: &'a mut GoParserStorage,
}

impl<'a> From<(&'a GoParser, &'a mut GoParserStorage)> for GoParserSession<'a> {
    #[inline]
    fn from((parser, storage): (&'a GoParser, &'a mut GoParserStorage)) -> Self {
        Self { parser, storage }
    }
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
            draft: GoDraftArena::empty(),
            frames: Vec::with_capacity(PARSE_STACK_INIT_CAP),
            values: Vec::with_capacity(VALUE_STACK_INIT_CAP),
            delim_stack: Vec::with_capacity(FLATTEN_STACK_INIT_CAP),
            #[cfg(test)]
            last_lookahead_steps: 0_usize,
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

    /// Total heap bytes currently retained across all reusable parser buffers.
    #[must_use = "returns retained parser scratch capacity in bytes"]
    pub fn retained_bytes(&self) -> usize {
        usize::from(self.builder.retained_capacity())
            .saturating_mul(size_of::<FlatNode<GoNodeKind, GoField>>())
            .saturating_add(
                self.parents
                    .capacity()
                    .saturating_mul(size_of::<NodeIndex>()),
            )
            .saturating_add(
                self.operators
                    .capacity()
                    .saturating_mul(size_of::<GoOperator>()),
            )
            .saturating_add(
                self.tokens
                    .capacity()
                    .saturating_mul(size_of::<GoLexToken>()),
            )
            .saturating_add(
                self.matching_delim
                    .capacity()
                    .saturating_mul(size_of::<u32>()),
            )
            .saturating_add(self.draft.retained_bytes())
            .saturating_add(
                self.frames
                    .capacity()
                    .saturating_mul(size_of::<GoParseFrame>()),
            )
            .saturating_add(self.values.capacity().saturating_mul(size_of::<u32>()))
            .saturating_add(
                self.delim_stack
                    .capacity()
                    .saturating_mul(size_of::<(usize, GoLexKind)>()),
            )
    }

    /// Maximum heap bytes retained after [`ParserStorageServicePort::reset_storage`].
    #[must_use = "returns maximum bounded parser scratch retention in bytes"]
    pub const fn max_retained_bytes() -> usize {
        NODES_RETAIN_CAP
            .saturating_mul(size_of::<FlatNode<GoNodeKind, GoField>>())
            .saturating_add(NODES_RETAIN_CAP.saturating_mul(size_of::<NodeIndex>()))
            .saturating_add(NODES_RETAIN_CAP.saturating_mul(size_of::<GoOperator>()))
            .saturating_add(TOKENS_RETAIN_CAP.saturating_mul(size_of::<GoLexToken>()))
            .saturating_add(TOKENS_RETAIN_CAP.saturating_mul(size_of::<u32>()))
            .saturating_add(GoDraftArena::max_retained_bytes(
                DRAFT_RETAIN_CAP,
                FRAMES_RETAIN_CAP,
            ))
            .saturating_add(FRAMES_RETAIN_CAP.saturating_mul(size_of::<GoParseFrame>()))
            .saturating_add(FRAMES_RETAIN_CAP.saturating_mul(size_of::<u32>()))
            .saturating_add(FRAMES_RETAIN_CAP.saturating_mul(size_of::<(usize, GoLexKind)>()))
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
        self.matching_delim.resize(token_count, NO_NODE);
        for (idx, tok) in self.tokens.iter().enumerate() {
            if tok.kind == GoLexKind::Lparen {
                self.delim_stack.push((idx, GoLexKind::Rparen));
            } else if tok.kind == GoLexKind::Lbrack {
                self.delim_stack.push((idx, GoLexKind::Rbrack));
            } else if tok.kind == GoLexKind::Lbrace {
                self.delim_stack.push((idx, GoLexKind::Rbrace));
            } else if matches!(
                tok.kind,
                GoLexKind::Rparen | GoLexKind::Rbrack | GoLexKind::Rbrace
            ) {
                if let Some(&(open_idx, expected_close)) = self.delim_stack.last()
                    && expected_close == tok.kind
                {
                    match self.delim_stack.pop() {
                        Some(_) | None => {}
                    }
                    let open_u32 = u32::from(checked_node_index(open_idx)?);
                    let close_u32 = u32::from(checked_node_index(idx)?);
                    if let Some(slot) = self.matching_delim.get_mut(open_idx) {
                        *slot = close_u32;
                    }
                    if let Some(slot) = self.matching_delim.get_mut(idx) {
                        *slot = open_u32;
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
        self.draft
            .flatten_into_with(NodeIndex::ROOT, &mut self.builder, |emitted| {
                self.parents.push(emitted.parent_index);
                self.operators.push(emitted.node.meta());
                Ok(())
            })
    }

    /// Parse `source` into `self`, validate the resulting flat tree, and lend it to the caller.
    fn parse_source<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, GoNodeKind, GoField, GoParseSummary>, ParseError> {
        let text = source.as_ref();
        let src_len = u32::from(checked_offset(text.len())?);
        self.reset_storage();

        let summary = lexer::lex_go(source, &mut self.tokens)?;
        self.compute_matching_delims()?;

        let est_nodes = (text.len() / BYTES_PER_NODE_ESTIMATE).max(MIN_NODE_CAP);
        self.draft.reserve(BufferCapacity::from(est_nodes));

        let parse_outcome = {
            let mut state = GoParserState {
                source: text,
                src_len,
                tokens: self.tokens.as_slice(),
                matching_delim: self.matching_delim.as_slice(),
                pos: 0_usize,
                draft: &mut self.draft,
                frames: &mut self.frames,
                values: &mut self.values,
                xnest: 0_i32,
                guard_ctx: GoSwitchGuardCtx::Normal,
                draft_invariant: GoDraftInvariant::Valid,
                #[cfg(test)]
                lookahead_steps: core::cell::Cell::new(0_usize),
            };
            let root =
                state.alloc_node(GoNodeKind::SourceFile, u32::from(summary.bom_len), src_len);
            state
                .frames
                .push(GoParseFrame::Decl(GoDeclFrame::TopLevelNext {
                    root,
                    last_child: NO_NODE,
                    phase: GoTopLevelPhase::ExpectPackage,
                }));
            match state.run() {
                Ok(()) if state.cur().kind == GoLexKind::Eof => {
                    state.set_end(root, src_len);
                    if state.draft_invariant == GoDraftInvariant::Violated {
                        Err(ParseError::NodeIndexOverflow { index: usize::MAX })
                    } else {
                        #[cfg(test)]
                        {
                            self.last_lookahead_steps = state.lookahead_steps.get();
                        }
                        Ok(())
                    }
                }
                Ok(()) => {
                    Err(state.err_here("unexpected trailing tokens after top-level declarations"))
                }
                Err(err) => Err(err),
            }
        };

        if let Err(err) = parse_outcome {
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
        debug_assert!(
            Self::max_retained_bytes() >= MAX_RETAINED_CAPACITY,
            "retained byte cap must exceed element count cap"
        );
        Ok(ParsedTree {
            tree,
            extra: summary,
        })
    }
}

impl ParserStorageServicePort for GoParserStorage {
    fn retained_capacity(&self) -> BufferCapacity {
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

    fn reset_storage(&mut self) {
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
}

impl ParserSessionServicePort<GoNodeKind, GoField, GoParseSummary> for GoParserSession<'_> {
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, GoNodeKind, GoField, GoParseSummary>, ParseError> {
        let GoParser = *self.parser;
        self.storage.parse_source(source)
    }
}

impl ParserServicePort for GoParser {
    type Kind = GoNodeKind;
    type Field = GoField;
    type Storage = GoParserStorage;
    type Extra = GoParseSummary;
    type Session<'a> = GoParserSession<'a>;

    fn storage(&self) -> Self::Storage {
        GoParserStorage::empty()
    }
}
