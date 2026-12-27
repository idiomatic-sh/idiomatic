//! Standalone stateless `ParserServicePort` implementation, reusable worker storage,
//! delimiter pair precomputation, and shared `DraftTreeArena` flattening.

use crate::arena::{HsDraftArena, alloc_draft, checked_node_idx, record_leaf_token};
use crate::constants::{
    COMMENTS_RETAIN_CAP, DRAFT_RETAIN_CAP, FRAMES_RETAIN_CAP, LAYOUT_RETAIN_CAP,
    MAX_RETAINED_CAPACITY, MIN_NODE_CAP, NODES_RETAIN_CAP, PARSE_STACK_INIT_CAP, TOKENS_RETAIN_CAP,
};
use crate::decl::HsDeclStep as _;
use crate::expr::HsExprStep as _;
use crate::expr_blocks::HsExprBlockStep as _;
use crate::fields::{HaskellCommentKind, HaskellCommentSpan, HaskellField, HaskellParseSummary};
use crate::frames::{HsDeclFrame, HsParseFrame};
use crate::lex_tokens::{HaskellLexKind, HaskellLexToken, HsLayoutEntry};
use crate::lexer;
use crate::pat::HsPatStep as _;
use crate::state::HsParserState;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use crate::tokens::{HaskellTokenKind, HaskellTokenMask};
use crate::ty::HsTyStep as _;
use ryo_parser::{
    BufferCapacity, FlatNode, FlatTree, FlatTreeBuilder, LeafClass, NO_NODE, NodeIndex, ParseError,
    ParsedTree, ParserServicePort, ParserSessionServicePort, ParserSource,
    ParserStorageServicePort, SourceSpan, TreeInvariantError, checked_offset,
    validate_monotonic_spans,
};

/// Stateless pure-Rust Haskell 2010 + GHC flat preorder parser implementing [`ParserServicePort`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HaskellParser;

/// Reusable worker-local scratch storage owned by callers of [`HaskellParser`].
#[derive(Debug)]
pub struct HaskellParserStorage {
    /// Contiguous 16-byte flat preorder node builder.
    builder: FlatTreeBuilder<HaskellNodeKind, HaskellField>,
    /// Pre-lexed Haskell token stream ending with `HaskellLexKind::Eof`.
    pub(crate) tokens: Vec<HaskellLexToken>,
    /// Captured comments, haddock comments, pragmas, and CPP directives in source byte order.
    pub(crate) comment_spans: Vec<HaskellCommentSpan>,
    /// Precomputed O(1) bidirectional matching delimiter index table (`open <-> close`).
    pub(crate) matching_delim: Vec<u32>,
    /// Reusable shared linked draft AST arena (owns draft nodes + flattener/span stacks).
    pub(crate) draft: HsDraftArena,
    /// Reusable explicit iterative continuation stack.
    pub(crate) frames: Vec<HsParseFrame>,
    /// Reusable explicit offside-rule / explicit-brace layout stack.
    pub(crate) layout: Vec<HsLayoutEntry>,
    /// Reusable explicit delimiter-matching stack.
    delim_stack: Vec<(usize, HaskellLexKind)>,
}

/// Borrowed parse session binding [`HaskellParser`] with caller-owned [`HaskellParserStorage`].
#[derive(Debug)]
pub struct HaskellParserSession<'a> {
    /// Borrowed stateless Haskell parser instance.
    parser: &'a HaskellParser,
    /// Borrowed reusable worker-local parser storage.
    storage: &'a mut HaskellParserStorage,
}

impl<'a> From<(&'a HaskellParser, &'a mut HaskellParserStorage)> for HaskellParserSession<'a> {
    #[inline]
    fn from((parser, storage): (&'a HaskellParser, &'a mut HaskellParserStorage)) -> Self {
        Self { parser, storage }
    }
}

impl HaskellParserStorage {
    /// Allocate fresh empty worker-local scratch storage with zero initial heap allocations.
    #[must_use = "returns fresh empty reusable Haskell parser storage"]
    pub const fn empty() -> Self {
        Self {
            builder: FlatTreeBuilder::empty(),
            tokens: Vec::new(),
            comment_spans: Vec::new(),
            matching_delim: Vec::new(),
            draft: HsDraftArena::empty(),
            frames: Vec::new(),
            layout: Vec::new(),
            delim_stack: Vec::new(),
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
        self.tokens.as_slice()
    }

    /// Borrow captured comments, haddock comments, pragmas, and CPP directives in byte order.
    #[must_use = "returns the captured Haskell comment/pragma/CPP spans"]
    #[inline]
    pub fn comment_spans(&self) -> &[HaskellCommentSpan] {
        self.comment_spans.as_slice()
    }

    /// Total heap bytes currently retained across all reusable parser buffers.
    #[must_use = "returns retained parser scratch capacity in bytes"]
    pub fn retained_bytes(&self) -> usize {
        usize::from(self.builder.retained_node_capacity())
            .saturating_mul(size_of::<FlatNode<HaskellNodeKind, HaskellField>>())
            .saturating_add(
                usize::from(self.builder.retained_frame_capacity())
                    .saturating_mul(size_of::<[u32; 2]>()),
            )
            .saturating_add(
                self.tokens
                    .capacity()
                    .saturating_mul(size_of::<HaskellLexToken>()),
            )
            .saturating_add(
                self.comment_spans
                    .capacity()
                    .saturating_mul(size_of::<HaskellCommentSpan>()),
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
                    .saturating_mul(size_of::<HsParseFrame>()),
            )
            .saturating_add(
                self.layout
                    .capacity()
                    .saturating_mul(size_of::<HsLayoutEntry>()),
            )
            .saturating_add(
                self.delim_stack
                    .capacity()
                    .saturating_mul(size_of::<(usize, HaskellLexKind)>()),
            )
    }

    /// Maximum heap bytes retained after [`ParserStorageServicePort::reset_storage`].
    #[must_use = "returns maximum bounded parser scratch retention in bytes"]
    pub const fn max_retained_bytes() -> usize {
        NODES_RETAIN_CAP
            .saturating_mul(size_of::<FlatNode<HaskellNodeKind, HaskellField>>())
            .saturating_add(FRAMES_RETAIN_CAP.saturating_mul(size_of::<[u32; 2]>()))
            .saturating_add(TOKENS_RETAIN_CAP.saturating_mul(size_of::<HaskellLexToken>()))
            .saturating_add(COMMENTS_RETAIN_CAP.saturating_mul(size_of::<HaskellCommentSpan>()))
            .saturating_add(TOKENS_RETAIN_CAP.saturating_mul(size_of::<u32>()))
            .saturating_add(HsDraftArena::max_retained_bytes(
                DRAFT_RETAIN_CAP,
                FRAMES_RETAIN_CAP,
            ))
            .saturating_add(FRAMES_RETAIN_CAP.saturating_mul(size_of::<HsParseFrame>()))
            .saturating_add(LAYOUT_RETAIN_CAP.saturating_mul(size_of::<HsLayoutEntry>()))
            .saturating_add(FRAMES_RETAIN_CAP.saturating_mul(size_of::<(usize, HaskellLexKind)>()))
    }

    /// Release oversized temporary parse-only scratch buffers immediately after flattening.
    pub(crate) fn release_parse_scratch(&mut self) {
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
        self.layout.clear();
        if self.layout.capacity() > LAYOUT_RETAIN_CAP {
            self.layout.shrink_to(LAYOUT_RETAIN_CAP);
        }
        self.delim_stack.clear();
        if self.delim_stack.capacity() > FRAMES_RETAIN_CAP {
            self.delim_stack.shrink_to(FRAMES_RETAIN_CAP);
        }
    }

    /// Precompute bidirectional matching delimiter indices (`open <-> close`) in one O(N) stack pass.
    pub(crate) fn compute_matching_delims(&mut self) -> Result<(), ParseError> {
        let token_count = self.tokens.len();
        self.matching_delim.clear();
        if self.matching_delim.capacity() > TOKENS_RETAIN_CAP && token_count <= TOKENS_RETAIN_CAP {
            self.matching_delim.shrink_to(TOKENS_RETAIN_CAP);
        }
        if self.matching_delim.capacity() < token_count {
            self.matching_delim
                .reserve(token_count.saturating_sub(self.matching_delim.len()));
        }
        self.matching_delim.resize(token_count, NO_NODE);
        self.delim_stack.clear();
        for (idx, tok) in self.tokens.iter().enumerate() {
            let expected_close = if tok.kind == HaskellLexKind::LParen {
                HaskellLexKind::RParen
            } else if tok.kind == HaskellLexKind::LBracket {
                HaskellLexKind::RBracket
            } else if tok.kind == HaskellLexKind::LBrace {
                HaskellLexKind::RBrace
            } else if tok.kind == HaskellLexKind::LUnboxed {
                HaskellLexKind::RUnboxed
            } else if matches!(
                tok.kind,
                HaskellLexKind::RParen
                    | HaskellLexKind::RBracket
                    | HaskellLexKind::RBrace
                    | HaskellLexKind::RUnboxed
            ) {
                if let Some(&(open_idx, want)) = self.delim_stack.last()
                    && want == tok.kind
                {
                    match self.delim_stack.pop() {
                        Some(_) | None => {}
                    }
                    let open_u32 = checked_node_idx(open_idx)?;
                    let close_u32 = checked_node_idx(idx)?;
                    if let Some(slot) = self.matching_delim.get_mut(open_idx) {
                        *slot = close_u32;
                    }
                    if let Some(slot) = self.matching_delim.get_mut(idx) {
                        *slot = open_u32;
                    }
                }
                continue;
            } else {
                continue;
            };
            self.delim_stack.push((idx, expected_close));
        }
        self.delim_stack.clear();
        if self.delim_stack.capacity() > FRAMES_RETAIN_CAP {
            self.delim_stack.shrink_to(FRAMES_RETAIN_CAP);
        }
        Ok(())
    }

    /// Parse `source` into `self`, validate the resulting flat tree and comments, and lend it to caller.
    fn parse_source<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, HaskellNodeKind, HaskellField, HaskellParseSummary>, ParseError>
    {
        let text = source.as_ref();
        let src_len = u32::from(checked_offset(text.len())?);
        self.reset_storage();

        let mut summary = lexer::lex_haskell(source, self)?;

        if self.frames.capacity() < PARSE_STACK_INIT_CAP {
            self.frames
                .reserve(PARSE_STACK_INIT_CAP.saturating_sub(self.frames.len()));
        }
        self.draft.reserve(BufferCapacity::from(MIN_NODE_CAP));

        let root_outcome = {
            let mut state = HsParserState::new(text, self);
            let root = alloc_draft(
                state.draft,
                HaskellNodeKind::Haskell,
                HaskellField::None,
                0_u32,
                src_len,
            )?;
            state.push_decl(HsDeclFrame::ModuleRoot { root });
            match state.run() {
                Ok(()) if state.cur().kind == HaskellLexKind::Eof => Ok(root),
                Ok(()) => Err(state.error_here()),
                Err(err) => Err(err),
            }
        };

        let root_idx = match root_outcome {
            Ok(idx) => NodeIndex::try_from(idx)?,
            Err(err) => {
                self.reset_storage();
                return Err(err);
            }
        };

        let mut tokens_mask =
            rebuild_token_mask(self.tokens.as_slice(), self.comment_spans.as_slice());
        let draft_len = usize::from(self.draft.node_count());
        let flatten_outcome = self.draft.propagate_spans(root_idx).and_then(|()| {
            self.draft
                .flatten_into_with(root_idx, &mut self.builder, |emitted| {
                    let kind = emitted.node.kind();
                    if emitted.node.leaf_class() == LeafClass::Leaf {
                        if kind.is_leaf() == HaskellFlag::Yes {
                            record_leaf_token(kind, &mut tokens_mask);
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
                    Ok(())
                })
        });
        self.release_parse_scratch();
        match flatten_outcome {
            Ok(()) => summary.tokens = tokens_mask,
            Err(err) => {
                self.reset_storage();
                return Err(err);
            }
        }

        if let Err(inv) = validate_monotonic_spans(
            self.comment_spans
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

/// Crate-private iterative step methods for `HsParseRun`.
trait HsParseRun {
    /// Single unified iterative parse driver dispatching every `HsParseFrame` without recursion.
    fn run(&mut self) -> Result<(), ParseError>;
}

impl HsParseRun for HsParserState<'_> {
    fn run(&mut self) -> Result<(), ParseError> {
        while let Some(frame) = self.frames.pop() {
            match frame {
                HsParseFrame::Decl(inner) => self.step_decl(inner)?,
                HsParseFrame::Expr(inner) => self.step_expr(inner)?,
                HsParseFrame::ExprBlock(inner) => self.step_expr_block(inner)?,
                HsParseFrame::Pat(inner) => self.step_pat(inner)?,
                HsParseFrame::Type(inner) => self.step_type(inner)?,
            }
        }
        Ok(())
    }
}

impl ParserStorageServicePort for HaskellParserStorage {
    fn retained_capacity(&self) -> BufferCapacity {
        let total = usize::from(self.builder.retained_capacity())
            .saturating_add(self.tokens.capacity())
            .saturating_add(self.comment_spans.capacity())
            .saturating_add(self.matching_delim.capacity())
            .saturating_add(usize::from(self.draft.retained_capacity()))
            .saturating_add(self.frames.capacity())
            .saturating_add(self.layout.capacity())
            .saturating_add(self.delim_stack.capacity());
        BufferCapacity::from(total)
    }

    fn reset_storage(&mut self) {
        self.builder.reset(
            BufferCapacity::from(NODES_RETAIN_CAP),
            BufferCapacity::from(FRAMES_RETAIN_CAP),
        );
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
}

impl ParserSessionServicePort<HaskellNodeKind, HaskellField, HaskellParseSummary>
    for HaskellParserSession<'_>
{
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, HaskellNodeKind, HaskellField, HaskellParseSummary>, ParseError>
    {
        let HaskellParser = *self.parser;
        self.storage.parse_source(source)
    }
}

impl ParserServicePort for HaskellParser {
    type Kind = HaskellNodeKind;
    type Field = HaskellField;
    type Storage = HaskellParserStorage;
    type Extra = HaskellParseSummary;
    type Session<'a> = HaskellParserSession<'a>;

    fn storage(&self) -> Self::Storage {
        HaskellParserStorage::empty()
    }
}
