//! Standalone stateless `ParserServicePort` implementation, reusable worker storage,
//! and shared `DraftTreeArena` flattening.

use crate::arena::{self, HsScratch};
use crate::constants::{FRAMES_RETAIN_CAP, MIN_NODE_CAP, NODES_RETAIN_CAP, PARSE_STACK_INIT_CAP};
use crate::decl;
use crate::decl_frames::HsDeclFrame;
use crate::expr;
use crate::expr_blocks;
use crate::fields::{HaskellCommentKind, HaskellCommentSpan, HaskellField, HaskellParseSummary};
use crate::frames::HsParseFrame;
use crate::lex_tokens::{HaskellLexKind, HaskellLexToken};
use crate::lexer::HsLexOut;
use crate::pat;
use crate::schema::HsSourceSlice;
use crate::state::HsParserState;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use crate::tokens::{HaskellTokenKind, HaskellTokenMask};
use crate::ty;
use ryo_parser::{
    BufferCapacity, DraftFlattenStep, FlatTree, FlatTreeBuilder, LeafClass, NodeIndex, ParseError,
    ParsedTree, ParserSource, SourceOffset, SourceSpan, TreeInvariantError,
};

/// Passive reusable worker-local scratch storage for pure-Rust Haskell 2010 + GHC flat preorder parsing.
#[derive(Debug)]
pub struct HaskellParserStorage {
    /// Contiguous 16-byte flat preorder node builder.
    builder: FlatTreeBuilder<HaskellNodeKind, HaskellField>,
    /// Reusable lexer and iterative parser scratch buffers.
    pub(crate) scratch: HsScratch,
}

impl HaskellParserStorage {
    /// Allocate fresh empty worker-local scratch storage with zero initial heap allocations.
    #[must_use = "returns fresh empty reusable Haskell parser storage"]
    pub const fn empty() -> Self {
        Self {
            builder: FlatTreeBuilder::empty(),
            scratch: HsScratch::empty(),
        }
    }

    /// Borrow the validated flat preorder AST from the most recent successful parse.
    ///
    /// # Errors
    /// Returns [`ParseError::EmptyTree`] or [`ParseError::UnclosedBuilderFrames`] if no valid tree
    /// is currently held in storage.
    #[inline]
    pub fn tree(&self) -> Result<FlatTree<'_, HaskellNodeKind, HaskellField>, ParseError> {
        self.builder.finish()
    }

    /// Borrow the pre-lexed Haskell lexical tokens from the most recent parse.
    #[must_use = "returns the pre-lexed Haskell lexical token slice"]
    #[inline]
    pub fn tokens(&self) -> &[HaskellLexToken] {
        self.scratch.tokens.as_slice()
    }

    /// Borrow captured comments, haddock comments, pragmas, and CPP directives in byte order.
    #[must_use = "returns the captured Haskell comment/pragma/CPP spans"]
    #[inline]
    pub fn comment_spans(&self) -> &[HaskellCommentSpan] {
        self.scratch.comment_spans.as_slice()
    }

    /// Lex `source` directly into reusable scratch buffers (test helper).
    #[cfg(test)]
    pub(crate) fn lex(
        &mut self,
        source: ParserSource<'_>,
    ) -> Result<HaskellParseSummary, ParseError> {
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
            .saturating_add(self.scratch.tokens.capacity())
            .saturating_add(self.scratch.comment_spans.capacity())
            .saturating_add(self.scratch.matching_delim.capacity())
            .saturating_add(usize::from(self.scratch.draft.retained_capacity()))
            .saturating_add(self.scratch.frames.capacity())
            .saturating_add(self.scratch.layout.capacity())
            .saturating_add(self.scratch.delim_stack.capacity());
        BufferCapacity::from(total)
    }

    /// Clear all per-file state and shrink retained scratch capacities back to bounded caps.
    pub fn reset_storage(&mut self) {
        self.builder.reset(
            BufferCapacity::from(NODES_RETAIN_CAP),
            BufferCapacity::from(FRAMES_RETAIN_CAP),
        );
        self.scratch.reset_all();
    }

    /// Flatten `root_idx` in `self.scratch.draft` into `self.builder` and compute the final token mask.
    fn flatten_draft(&mut self, root_idx: NodeIndex) -> Result<HaskellTokenMask, ParseError> {
        let mut tokens_mask = rebuild_token_mask(
            self.scratch.tokens.as_slice(),
            self.scratch.comment_spans.as_slice(),
        );
        let draft_len = usize::from(self.scratch.draft.node_count());
        self.scratch.draft.propagate_spans(root_idx)?;
        self.scratch.draft.begin_flatten(root_idx)?;
        loop {
            match self.scratch.draft.step_flatten(&mut self.builder)? {
                DraftFlattenStep::Emitted(emitted) => {
                    let kind = emitted.node.kind();
                    if emitted.node.leaf_class() == LeafClass::Leaf {
                        if kind.is_leaf() == HaskellFlag::Yes {
                            arena::record_leaf_token(kind, &mut tokens_mask);
                        }
                    } else if kind.is_leaf() == HaskellFlag::Yes {
                        let raw_idx = u32::from(emitted.draft_index);
                        return Err(ParseError::InvalidTree(
                            TreeInvariantError::InvalidSubtreeEnd {
                                index: raw_idx,
                                subtree_end: raw_idx,
                                node_count: draft_len,
                            },
                        ));
                    } else {
                        // Non-leaf branch node.
                    }
                }
                DraftFlattenStep::Done => return Ok(tokens_mask),
            }
        }
    }

    /// Parse `source` into `self`, validate the resulting flat tree and comments, and lend it to caller.
    ///
    /// # Errors
    /// Returns [`ParseError`] when `source` violates Haskell syntax, overflows 32-bit bounds, or
    /// fails structural validation.
    pub fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, HaskellNodeKind, HaskellField, HaskellParseSummary>, ParseError>
    {
        let text = source.as_ref();
        let src_len = ryo_parser::checked_offset(text.len())?;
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
                HaskellNodeKind::Haskell,
                HaskellField::None,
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
                Ok(()) if state.cur().kind == HaskellLexKind::Eof => Ok(root),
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
        self.scratch.release_parse_scratch();
        match flatten_outcome {
            Ok(mask) => summary.tokens = mask,
            Err(err) => {
                self.reset_storage();
                return Err(err);
            }
        }

        if let Err(inv) = ryo_parser::validate_monotonic_spans(
            self.scratch
                .comment_spans
                .iter()
                .map(|comment| SourceSpan::new(comment.start, comment.end)),
            source,
        ) {
            self.reset_storage();
            return Err(ParseError::InvalidTree(inv));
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

/// Rebuild the exact lexical token mask after contextual keyword promotion during parsing.
fn rebuild_token_mask(
    tokens: &[HaskellLexToken],
    comments: &[HaskellCommentSpan],
) -> HaskellTokenMask {
    let mut mask = HaskellTokenMask::EMPTY;
    for &comment in comments {
        let kind = match comment.kind {
            HaskellCommentKind::Comment => HaskellTokenKind::Comment,
            HaskellCommentKind::Haddock => HaskellTokenKind::Haddock,
            HaskellCommentKind::Cpp => HaskellTokenKind::Cpp,
            HaskellCommentKind::Pragma => HaskellTokenKind::PragmaLex,
        };
        mask.insert(kind);
    }
    for &tok in tokens {
        if tok.kind != HaskellLexKind::Eof {
            mask.insert(tok.kind.to_token_kind());
        }
    }
    mask
}
