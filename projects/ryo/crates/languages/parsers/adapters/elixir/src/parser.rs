//! Standalone stateless `ParserServicePort` implementation, reusable worker storage,
//! delimiter pair precomputation, direct `FlatTreeBuilder` flattener, and invariant validation.

use crate::constants::{
    BYTES_PER_NODE_ESTIMATE, COMMENTS_RETAIN_CAP, DRAFT_RETAIN_CAP, FRAMES_RETAIN_CAP,
    MAX_RETAINED_CAPACITY, MIN_NODE_CAP, NODES_RETAIN_CAP, TOKENS_RETAIN_CAP,
};
use crate::frames::ElixirParseFrame;
use crate::lexer::{self, ElixirLexOutputs, ElixirLexState};
use crate::operators::ElixirOperator;
use crate::parser_state::{ElixirDraftArena, ElixirParserState};
use crate::syntax::{
    ElixirCommentSpan, ElixirField, ElixirFlag, ElixirNodeKind, ElixirParseSummary,
};
use crate::tokens::{ElixirLexKind, ElixirLexToken};
use ryo_parser::{
    BufferCapacity, FlatNode, FlatTree, FlatTreeBuilder, LeafClass, NO_NODE, NodeIndex, ParseError,
    ParsedTree, ParserServicePort, ParserSessionServicePort, ParserSource,
    ParserStorageServicePort, SiblingLink, SourceSpan, TreeInvariantError, checked_node_index,
    checked_offset, validate_monotonic_spans,
};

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
const fn classify_delim(kind: ElixirLexKind) -> ElixirDelimRole {
    if matches!(kind, ElixirLexKind::LParen) {
        return ElixirDelimRole::Open(ElixirDelimExpect::RParen);
    }
    if matches!(kind, ElixirLexKind::LBracket) {
        return ElixirDelimRole::Open(ElixirDelimExpect::RBracket);
    }
    if matches!(kind, ElixirLexKind::LBrace) {
        return ElixirDelimRole::Open(ElixirDelimExpect::RBrace);
    }
    if matches!(kind, ElixirLexKind::LBitstring) {
        return ElixirDelimRole::Open(ElixirDelimExpect::RBitstring);
    }
    if matches!(kind, ElixirLexKind::KwDo | ElixirLexKind::KwFn) {
        return ElixirDelimRole::Open(ElixirDelimExpect::KwEnd);
    }
    if matches!(kind, ElixirLexKind::InterpStart) {
        return ElixirDelimRole::Open(ElixirDelimExpect::InterpEnd);
    }
    if matches!(kind, ElixirLexKind::RParen) {
        return ElixirDelimRole::Close(ElixirDelimExpect::RParen);
    }
    if matches!(kind, ElixirLexKind::RBracket) {
        return ElixirDelimRole::Close(ElixirDelimExpect::RBracket);
    }
    if matches!(kind, ElixirLexKind::RBrace) {
        return ElixirDelimRole::Close(ElixirDelimExpect::RBrace);
    }
    if matches!(kind, ElixirLexKind::RBitstring) {
        return ElixirDelimRole::Close(ElixirDelimExpect::RBitstring);
    }
    if matches!(kind, ElixirLexKind::KwEnd) {
        return ElixirDelimRole::Close(ElixirDelimExpect::KwEnd);
    }
    if matches!(kind, ElixirLexKind::InterpEnd) {
        return ElixirDelimRole::Close(ElixirDelimExpect::InterpEnd);
    }
    ElixirDelimRole::Other
}

/// Stateless pure-Rust Elixir flat preorder parser implementing [`ParserServicePort`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElixirParser;

/// Reusable worker-local scratch storage owned by callers of [`ElixirParser`].
#[derive(Debug)]
pub struct ElixirParserStorage {
    /// Contiguous 16-byte flat preorder node builder.
    builder: FlatTreeBuilder<ElixirNodeKind, ElixirField>,
    /// Operator token tag aligned 1-to-1 with `builder` nodes.
    operators: Vec<ElixirOperator>,
    /// Pre-lexed Elixir token stream ending with `ElixirLexKind::Eof`.
    tokens: Vec<ElixirLexToken>,
    /// Full-source `#` comment spans captured during lexing in byte order.
    comment_spans: Vec<ElixirCommentSpan>,
    /// Precomputed O(1) bidirectional matching delimiter table (`open <-> close`), cleared after parse.
    matching_delim: Vec<u32>,
    /// Reusable shared linked draft AST arena, cleared after preorder flattening.
    draft: ElixirDraftArena,
    /// Reusable explicit iterative parser continuation stack.
    frames: Vec<ElixirParseFrame>,
    /// Reusable explicit completed-node result stack.
    values: Vec<u32>,
    /// Reusable explicit delimiter-matching stack.
    delim_stack: Vec<(usize, ElixirDelimExpect)>,
    /// Reusable explicit lexer mode stack.
    lex_modes: Vec<ElixirLexState>,
}

/// Borrowed parse session binding [`ElixirParser`] with caller-owned [`ElixirParserStorage`].
#[derive(Debug)]
pub struct ElixirParserSession<'a> {
    /// Borrowed stateless Elixir parser instance.
    parser: &'a ElixirParser,
    /// Borrowed reusable worker-local parser storage.
    storage: &'a mut ElixirParserStorage,
}

impl<'a> From<(&'a ElixirParser, &'a mut ElixirParserStorage)> for ElixirParserSession<'a> {
    #[inline]
    fn from((parser, storage): (&'a ElixirParser, &'a mut ElixirParserStorage)) -> Self {
        Self { parser, storage }
    }
}

impl ElixirParserStorage {
    /// Allocate fresh empty worker-local scratch storage with zero initial heap allocations.
    #[must_use = "returns fresh reusable Elixir parser storage"]
    #[inline]
    pub const fn empty() -> Self {
        Self {
            builder: FlatTreeBuilder::empty(),
            operators: Vec::new(),
            tokens: Vec::new(),
            comment_spans: Vec::new(),
            matching_delim: Vec::new(),
            draft: ElixirDraftArena::empty(),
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
    pub fn tree(&self) -> Result<FlatTree<'_, ElixirNodeKind, ElixirField>, ParseError> {
        self.builder.finish()
    }

    /// Borrow the 1-to-1 preorder operator tag slice aligned with [`Self::tree`].
    #[must_use = "returns the 1-to-1 preorder operator tag slice"]
    #[inline]
    pub fn operators(&self) -> &[ElixirOperator] {
        self.operators.as_slice()
    }

    /// Borrow the pre-lexed Elixir lexical token slice from the most recent parse.
    #[must_use = "returns the pre-lexed Elixir lexical token slice"]
    #[inline]
    pub fn tokens(&self) -> &[ElixirLexToken] {
        self.tokens.as_slice()
    }

    /// Borrow the byte-ordered `#` comment spans captured during the most recent parse.
    #[must_use = "returns the byte-ordered Elixir comment spans slice"]
    #[inline]
    pub fn comment_spans(&self) -> &[ElixirCommentSpan] {
        self.comment_spans.as_slice()
    }

    /// Current retained draft-arena capacity in elements (used to verify pre-return shrink).
    #[cfg(test)]
    pub(crate) fn draft_capacity(&self) -> usize {
        usize::from(self.draft.retained_node_capacity())
    }

    /// Current retained parser continuation-frame stack capacity in elements.
    #[cfg(test)]
    pub(crate) fn frames_capacity(&self) -> usize {
        self.frames.capacity()
    }

    /// Current retained `FlatTreeBuilder` open-frame stack capacity in elements.
    #[cfg(test)]
    pub(crate) fn builder_frame_capacity(&self) -> BufferCapacity {
        self.builder.retained_frame_capacity()
    }

    /// Total heap bytes currently retained across all reusable parser buffers.
    #[must_use = "returns total retained heap capacity in bytes"]
    pub fn retained_bytes(&self) -> usize {
        usize::from(self.builder.retained_node_capacity())
            .saturating_mul(size_of::<FlatNode<ElixirNodeKind, ElixirField>>())
            .saturating_add(
                usize::from(self.builder.retained_frame_capacity()).saturating_mul(size_of::<(
                    NodeIndex,
                    SiblingLink,
                )>(
                )),
            )
            .saturating_add(
                self.operators
                    .capacity()
                    .saturating_mul(size_of::<ElixirOperator>()),
            )
            .saturating_add(
                self.tokens
                    .capacity()
                    .saturating_mul(size_of::<ElixirLexToken>()),
            )
            .saturating_add(
                self.comment_spans
                    .capacity()
                    .saturating_mul(size_of::<ElixirCommentSpan>()),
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
                    .saturating_mul(size_of::<ElixirParseFrame>()),
            )
            .saturating_add(self.values.capacity().saturating_mul(size_of::<u32>()))
            .saturating_add(
                self.delim_stack
                    .capacity()
                    .saturating_mul(size_of::<(usize, ElixirDelimExpect)>()),
            )
            .saturating_add(
                self.lex_modes
                    .capacity()
                    .saturating_mul(size_of::<ElixirLexState>()),
            )
    }

    /// Maximum heap bytes retained after [`ParserStorageServicePort::reset_storage`].
    #[must_use = "returns maximum bounded parser scratch retention in bytes"]
    pub const fn max_retained_bytes() -> usize {
        NODES_RETAIN_CAP
            .saturating_mul(size_of::<FlatNode<ElixirNodeKind, ElixirField>>())
            .saturating_add(FRAMES_RETAIN_CAP.saturating_mul(size_of::<(NodeIndex, SiblingLink)>()))
            .saturating_add(NODES_RETAIN_CAP.saturating_mul(size_of::<ElixirOperator>()))
            .saturating_add(TOKENS_RETAIN_CAP.saturating_mul(size_of::<ElixirLexToken>()))
            .saturating_add(COMMENTS_RETAIN_CAP.saturating_mul(size_of::<ElixirCommentSpan>()))
            .saturating_add(TOKENS_RETAIN_CAP.saturating_mul(size_of::<u32>()))
            .saturating_add(ElixirDraftArena::max_retained_bytes(
                DRAFT_RETAIN_CAP,
                FRAMES_RETAIN_CAP,
            ))
            .saturating_add(FRAMES_RETAIN_CAP.saturating_mul(size_of::<ElixirParseFrame>()))
            .saturating_add(FRAMES_RETAIN_CAP.saturating_mul(size_of::<u32>()))
            .saturating_add(
                FRAMES_RETAIN_CAP.saturating_mul(size_of::<(usize, ElixirDelimExpect)>()),
            )
            .saturating_add(FRAMES_RETAIN_CAP.saturating_mul(size_of::<ElixirLexState>()))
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
        self.draft.release_scratch(
            BufferCapacity::from(DRAFT_RETAIN_CAP),
            BufferCapacity::from(FRAMES_RETAIN_CAP),
        );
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
        self.matching_delim.resize(token_count, NO_NODE);
        for (idx, tok) in self.tokens.iter().enumerate() {
            match classify_delim(tok.kind) {
                ElixirDelimRole::Open(expect) => self.delim_stack.push((idx, expect)),
                ElixirDelimRole::Close(got) => {
                    if let Some(&(open_idx, expected)) = self.delim_stack.last()
                        && expected == got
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

    /// Flatten linked `draft` rooted at `root_draft` directly into `FlatTreeBuilder` and `operators`.
    fn flatten_draft(&mut self, root_draft: u32) -> Result<(), ParseError> {
        let draft_len = usize::from(self.draft.node_count());
        let root_idx = NodeIndex::try_from(root_draft)?;
        if self.operators.capacity() < draft_len {
            self.operators
                .reserve(draft_len.saturating_sub(self.operators.len()));
        }
        self.draft
            .flatten_into_with(root_idx, &mut self.builder, |emitted| {
                self.operators.push(emitted.node.meta().op);
                Ok(())
            })
    }

    /// Validate Elixir-specific side tables (parallel `operators`, leaf invariant, sorted `comment_spans`).
    fn validate_extra(&self, source: ParserSource<'_>) -> Result<(), ParseError> {
        let tree = self.builder.finish()?;
        let nodes = tree.as_slice();
        if self.operators.len() != nodes.len() {
            return Err(ParseError::InvalidTree(
                TreeInvariantError::NodeOutOfBounds {
                    index: u32::from(checked_node_index(self.operators.len())?),
                    len: nodes.len(),
                },
            ));
        }
        for (raw_idx, &flat) in nodes.iter().enumerate() {
            let idx = checked_node_index(raw_idx)?;
            if flat.kind().is_leaf() == ElixirFlag::Yes && flat.leaf_class(idx) != LeafClass::Leaf {
                return Err(ParseError::InvalidTree(
                    TreeInvariantError::InvalidSubtreeEnd {
                        index: u32::from(idx),
                        subtree_end: u32::from(flat.subtree_end()),
                        node_count: nodes.len(),
                    },
                ));
            }
        }
        validate_monotonic_spans(
            self.comment_spans
                .iter()
                .map(|comment| SourceSpan::new(comment.start, comment.end)),
            source,
        )
        .map_err(ParseError::from)
    }

    /// Parse `source` into `self`, validate the resulting flat tree, and lend it to the caller.
    fn parse_source<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, ElixirNodeKind, ElixirField, ElixirParseSummary>, ParseError> {
        let text = source.as_ref();
        let src_len = checked_offset(text.len())?;
        self.reset_storage();

        let summary = match lexer::lex_elixir(
            source,
            ElixirLexOutputs {
                tokens: &mut self.tokens,
                comments: &mut self.comment_spans,
                modes: &mut self.lex_modes,
            },
        ) {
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
                pos: 0_usize,
                draft: &mut self.draft,
                frames: &mut self.frames,
                values: &mut self.values,
            };
            state.parse_source()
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

        if let Err(err) = self.builder.finish_and_validate(source) {
            self.reset_storage();
            return Err(err);
        }
        if let Err(err) = self.validate_extra(source) {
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

impl ParserStorageServicePort for ElixirParserStorage {
    fn retained_capacity(&self) -> BufferCapacity {
        let total = usize::from(self.builder.retained_capacity())
            .saturating_add(self.operators.capacity())
            .saturating_add(self.tokens.capacity())
            .saturating_add(self.comment_spans.capacity())
            .saturating_add(self.matching_delim.capacity())
            .saturating_add(usize::from(self.draft.retained_capacity()))
            .saturating_add(self.frames.capacity())
            .saturating_add(self.values.capacity())
            .saturating_add(self.delim_stack.capacity())
            .saturating_add(self.lex_modes.capacity());
        BufferCapacity::from(total)
    }

    fn reset_storage(&mut self) {
        self.builder.reset(
            BufferCapacity::from(NODES_RETAIN_CAP),
            BufferCapacity::from(FRAMES_RETAIN_CAP),
        );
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
}

impl ParserSessionServicePort<ElixirNodeKind, ElixirField, ElixirParseSummary>
    for ElixirParserSession<'_>
{
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, ElixirNodeKind, ElixirField, ElixirParseSummary>, ParseError> {
        let ElixirParser = *self.parser;
        self.storage.parse_source(source)
    }
}

impl ParserServicePort for ElixirParser {
    type Kind = ElixirNodeKind;
    type Field = ElixirField;
    type Storage = ElixirParserStorage;
    type Extra = ElixirParseSummary;
    type Session<'a> = ElixirParserSession<'a>;

    fn storage(&self) -> Self::Storage {
        ElixirParserStorage::empty()
    }
}
