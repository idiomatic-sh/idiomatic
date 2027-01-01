//! Standalone passive reusable worker storage and iterative `HsDraftArena` flattening.

use crate::arena::{self, HsScratch};
use crate::constants::{FRAMES_RETAIN_CAP, MIN_NODE_CAP, NODES_RETAIN_CAP, PARSE_STACK_INIT_CAP};
use crate::decl;
use crate::decl_frames::HsDeclFrame;
use crate::expr;
use crate::expr_blocks;
use crate::fields::{CommentKind, CommentSpan, Field, ParseSummary};
use crate::flat_buffer::{HsFlatBuffer, HsOpenHandle};
use crate::frames::HsParseFrame;
use crate::lex_tokens::{LexKind, LexToken};
use crate::lexer::HsLexOut;
use crate::pat;
use crate::schema::HsSourceSlice;
use crate::state::HsParserState;
use crate::syntax::{LexFlag, NodeKind};
use crate::tokens::{Mask, Token};
use crate::ty;
use ryo_parser::tree::errors::{InvariantError, ParseError};
use ryo_parser::tree::schema::{NodeIndex, SourceOffset};
use ryo_parser::tree::types::{
    BufferCapacity, BuilderCapacity, FlatTree, LeafClass, ParsedTree, ParserSource, SiblingLink,
    SourceSpan,
};

/// One iterative preorder flattening frame over `HsDraftArena`.
#[derive(Clone, Copy, Debug)]
enum HsFlattenFrame {
    /// Emit this draft node (and descend into its children if any).
    Enter {
        /// Draft node index to emit.
        draft_idx: NodeIndex,
    },
    /// Close an open branch handle in `HsFlatBuffer`.
    Exit {
        /// Open flat-tree handle to close.
        handle: HsOpenHandle,
        /// Exclusive end byte offset of the branch.
        end: SourceOffset,
    },
}

/// Passive reusable worker-local scratch storage for pure-Rust Haskell 2010 + GHC flat preorder parsing.
#[derive(Debug)]
pub struct Storage {
    /// Contiguous 16-byte flat preorder node buffer.
    builder: HsFlatBuffer,
    /// Reusable explicit iterative preorder flattening stack.
    flatten_stack: Vec<HsFlattenFrame>,
    /// Reusable lexer and iterative parser scratch buffers.
    pub(crate) scratch: HsScratch,
}

impl Storage {
    /// Allocate fresh empty worker-local scratch storage with zero initial heap allocations.
    #[must_use = "returns fresh empty reusable Haskell parser storage"]
    pub const fn empty() -> Self {
        Self {
            builder: HsFlatBuffer::empty(),
            flatten_stack: Vec::new(),
            scratch: HsScratch::empty(),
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

    /// Borrow the pre-lexed Haskell lexical tokens from the most recent parse.
    #[must_use = "returns the pre-lexed Haskell lexical token slice"]
    #[inline]
    pub fn tokens(&self) -> &[LexToken] {
        self.scratch.tokens.as_slice()
    }

    /// Borrow captured comments, haddock comments, pragmas, and CPP directives in byte order.
    #[must_use = "returns the captured Haskell comment/pragma/CPP spans"]
    #[inline]
    pub fn comment_spans(&self) -> &[CommentSpan] {
        self.scratch.comment_spans.as_slice()
    }

    /// Lex `source` directly into reusable scratch buffers (test helper).
    #[cfg(test)]
    pub(crate) fn lex(&mut self, source: ParserSource<'_>) -> Result<ParseSummary, ParseError> {
        let mut lex_out = HsLexOut {
            tokens: &mut self.scratch.tokens,
            comment_spans: &mut self.scratch.comment_spans,
        };
        let summary = lex_out.lex(source)?;
        self.scratch.compute_matching_delims()?;
        Ok(summary)
    }

    /// Total retained element capacity across primary reusable AST/parser buffers.
    #[must_use = "returns total retained Haskell parser buffer element capacity"]
    pub fn retained_capacity(&self) -> BufferCapacity {
        let total = usize::from(self.builder.retained_capacity())
            .saturating_add(self.flatten_stack.capacity())
            .saturating_add(self.scratch.tokens.capacity())
            .saturating_add(self.scratch.comment_spans.capacity())
            .saturating_add(self.scratch.matching_delim.capacity())
            .saturating_add(usize::from(self.scratch.draft.retained_capacity()))
            .saturating_add(self.scratch.frames.capacity())
            .saturating_add(self.scratch.layout.capacity())
            .saturating_add(self.scratch.delim_stack.capacity());
        BufferCapacity::from(total)
    }

    /// Release parse-only scratch buffers immediately after flattening.
    fn release_parse_scratch(&mut self) {
        self.flatten_stack.clear();
        if self.flatten_stack.capacity() > FRAMES_RETAIN_CAP {
            self.flatten_stack.shrink_to(FRAMES_RETAIN_CAP);
        }
        self.scratch.release_parse_scratch();
    }

    /// Clear all per-file state and shrink retained scratch capacities back to bounded caps.
    pub fn reset_storage(&mut self) {
        self.builder.reset(BuilderCapacity {
            nodes: BufferCapacity::from(NODES_RETAIN_CAP),
            frames: BufferCapacity::from(FRAMES_RETAIN_CAP),
        });
        self.flatten_stack.clear();
        if self.flatten_stack.capacity() > FRAMES_RETAIN_CAP {
            self.flatten_stack.shrink_to(FRAMES_RETAIN_CAP);
        }
        self.scratch.reset_all();
    }

    /// Flatten `root_idx` in `self.scratch.draft` into `self.builder` and compute the final token mask.
    fn flatten_draft(&mut self, root_idx: NodeIndex) -> Result<Mask, ParseError> {
        let mut tokens_mask = rebuild_token_mask(
            self.scratch.tokens.as_slice(),
            self.scratch.comment_spans.as_slice(),
        );
        let draft_len = usize::from(self.scratch.draft.node_count());
        self.scratch.draft.propagate_spans(root_idx)?;
        self.flatten_stack.clear();
        if self.flatten_stack.capacity() > FRAMES_RETAIN_CAP {
            self.flatten_stack.shrink_to(FRAMES_RETAIN_CAP);
        }
        self.flatten_stack.push(HsFlattenFrame::Enter {
            draft_idx: root_idx,
        });
        while let Some(frame) = self.flatten_stack.pop() {
            match frame {
                HsFlattenFrame::Enter { draft_idx } => {
                    let node = *self.scratch.draft.get(draft_idx)?;
                    if let SiblingLink::Node(next_sib) = node.next_sibling() {
                        self.flatten_stack.push(HsFlattenFrame::Enter {
                            draft_idx: next_sib,
                        });
                    }
                    let kind = node.kind();
                    if node.leaf_class() == LeafClass::Leaf {
                        let leaf_idx = self.builder.push_leaf(
                            kind,
                            node.field(),
                            SourceSpan::range(node.start(), node.end()),
                        )?;
                        debug_assert!(
                            u32::from(leaf_idx) < u32::MAX,
                            "leaf preorder index must be valid"
                        );
                        if kind.is_leaf() == LexFlag::Yes {
                            arena::record_leaf_token(kind, &mut tokens_mask);
                        }
                    } else if kind.is_leaf() == LexFlag::Yes {
                        let raw_idx = u32::from(draft_idx);
                        return Err(ParseError::InvalidTree(InvariantError::InvalidSubtreeEnd {
                            index: raw_idx,
                            subtree_end: raw_idx,
                            node_count: draft_len,
                        }));
                    } else if let SiblingLink::Node(first_child) = node.first_child() {
                        let handle = self.builder.open_node(kind, node.field(), node.start())?;
                        self.flatten_stack.push(HsFlattenFrame::Exit {
                            handle,
                            end: node.end(),
                        });
                        self.flatten_stack.push(HsFlattenFrame::Enter {
                            draft_idx: first_child,
                        });
                    } else {
                        // Unreachable: Branch implies SiblingLink::Node(first_child).
                    }
                }
                HsFlattenFrame::Exit { handle, end } => {
                    let closed = self.builder.close_node(handle, end)?;
                    debug_assert_eq!(closed, handle.index(), "closed Haskell branch must match");
                }
            }
        }
        Ok(tokens_mask)
    }

    /// Parse `source` into `self`, validate the resulting flat tree and comments, and lend it to caller.
    ///
    /// # Errors
    /// Returns [`ParseError`] when `source` violates Haskell syntax, overflows 32-bit bounds, or
    /// fails structural validation.
    pub fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, NodeKind, Field, ParseSummary>, ParseError> {
        let text = source.as_ref();
        let src_len = SourceOffset::try_from(text.len())?;
        self.reset_storage();

        let mut lex_out = HsLexOut {
            tokens: &mut self.scratch.tokens,
            comment_spans: &mut self.scratch.comment_spans,
        };
        let mut summary = lex_out.lex(source)?;
        self.scratch.compute_matching_delims()?;

        if self.scratch.frames.capacity() < PARSE_STACK_INIT_CAP {
            let extra = PARSE_STACK_INIT_CAP.saturating_sub(self.scratch.frames.len());
            self.scratch.frames.reserve(extra);
        }
        self.scratch
            .draft
            .reserve(BufferCapacity::from(MIN_NODE_CAP));

        let root_outcome = {
            let mut state = HsParserState::new(HsSourceSlice(text), &mut self.scratch);
            let root = arena::alloc_draft(
                state.draft,
                NodeKind::Haskell,
                Field::None,
                SourceOffset::ZERO,
                src_len,
            )?;
            state.push_decl(HsDeclFrame::ModuleRoot { root });
            let mut run_res = Ok(());
            while let Some(frame) = state.frames.pop() {
                let step = match frame {
                    HsParseFrame::Decl(inner) => decl::step_decl(&mut state, inner),
                    HsParseFrame::Expr(inner) => expr::step_expr(&mut state, inner),
                    HsParseFrame::ExprBlock(inner) => {
                        expr_blocks::step_expr_block(&mut state, inner)
                    }
                    HsParseFrame::Pat(inner) => pat::step_pat(&mut state, inner),
                    HsParseFrame::Type(inner) => ty::step_type(&mut state, inner),
                };
                if let Err(err) = step {
                    run_res = Err(err);
                    break;
                }
            }
            match run_res {
                Ok(()) if state.cur().kind == LexKind::Eof => Ok(root),
                Ok(()) => Err(state.error_here()),
                Err(err) => Err(err),
            }
        };

        let root_idx = match root_outcome {
            Ok(idx) => NodeIndex::try_from(idx.0)?,
            Err(err) => {
                self.reset_storage();
                return Err(err);
            }
        };

        let flatten_outcome = self.flatten_draft(root_idx);
        self.release_parse_scratch();
        match flatten_outcome {
            Ok(mask) => summary.tokens = mask,
            Err(err) => {
                self.reset_storage();
                return Err(err);
            }
        }

        if let Err(inv) = source.validate_monotonic_spans(
            self.scratch
                .comment_spans
                .iter()
                .map(|comment| SourceSpan::range(comment.start, comment.end)),
        ) {
            self.reset_storage();
            return Err(ParseError::InvalidTree(inv));
        }

        if let Err(err) = self.builder.validate_finished(source) {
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

/// Rebuild the exact lexical token mask after contextual keyword promotion during parsing.
fn rebuild_token_mask(tokens: &[LexToken], comments: &[CommentSpan]) -> Mask {
    let mut mask = Mask::EMPTY;
    for &comment in comments {
        let kind = match comment.kind {
            CommentKind::Comment => Token::Comment,
            CommentKind::Haddock => Token::Haddock,
            CommentKind::Cpp => Token::Cpp,
            CommentKind::Pragma => Token::PragmaLex,
        };
        mask.insert(kind);
    }
    for &tok in tokens {
        if tok.kind != LexKind::Eof {
            mask.insert(tok.kind.to_token_kind());
        }
    }
    mask
}
