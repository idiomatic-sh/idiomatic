//! Pure lexical `LexicalFileServicePort` view for UTF-8-valid Python files with syntax errors.

use super::super::passes::{annotations, facts, token_masks, tokens};
use super::super::schemas;
use super::super::types::{ManifestDiagnostic, SourceText, TokenKindMasks};
use super::TreePoint;
use core::cell::OnceCell;
use ruff_python_ast::token::Token as RuffToken;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    SyntaxToken, TokenKindMasks as TreeTokenKindMasks, TokenSelection,
};
use ryo_language::{Flag, Instruments, KindBits, Offset, SyntaxProperty};

/// Read-only lexical view over a UTF-8-valid Python file whose parser reported syntax errors.
///
/// Exposes raw lexed tokens, token kind masks, comments, and logical-line ends so syntax-independent
/// file, line, token, and comment queries evaluate cleanly while the session returns
/// [`ryo_language::SyntaxAcceptance::Rejected`].
pub(super) struct RuffLexicalFile<'ast, I> {
    /// Raw lexed token slice from `ruff_python_parser::Parsed<Mod>`.
    tokens: &'ast [RuffToken],
    /// Validated UTF-8 source text.
    source: SourceText<'ast>,
    /// Source byte length.
    source_len: Offset,
    /// Exclusive measurement kit.
    instruments: &'ast I,
    /// Lazily computed exact token presence/adjacency masks over `tokens`.
    token_kinds: OnceCell<TokenKindMasks>,
    /// Lazily materialized file comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
}

impl<'ast, I> RuffLexicalFile<'ast, I> {
    /// Construct a lexical-only file view over `tokens` and `source`.
    pub(super) const fn new(
        tokens: &'ast [RuffToken],
        source: SourceText<'ast>,
        source_len: Offset,
        instruments: &'ast I,
    ) -> Self {
        Self {
            tokens,
            source,
            source_len,
            instruments,
            token_kinds: OnceCell::new(),
            comments: OnceCell::new(),
        }
    }

    /// Compute and cache exact lexical token presence and adjacency masks.
    fn masks(&self) -> &TokenKindMasks {
        self.token_kinds.get_or_init(|| {
            let empty_annotations = annotations::empty();
            token_masks::build_token_kind_masks(
                ManifestDiagnostic::Valid,
                self.source,
                self.tokens,
                &empty_annotations,
            )
        })
    }
}

impl<I: Instruments> LexicalFileServicePort for RuffLexicalFile<'_, I> {
    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let empty_annotations = annotations::empty();
        tokens::push_file_tokens(
            self.tokens,
            self.source_len,
            &empty_annotations,
            selection,
            out,
        );
    }

    fn token_fact(
        &self,
        _token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if facts::is_supported_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        Ok(SyntaxValue::Absent)
    }

    #[inline]
    fn token_kind_masks(&self) -> TreeTokenKindMasks {
        let masks = self.masks();
        TreeTokenKindMasks::supported(masks.present, masks.adjacent)
    }

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.masks().present[kind]
    }

    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            self.instruments.measure(TreePoint::Comments.into(), || {
                schemas::collect_comments(self.tokens, self.source.0)
            })
        })
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        tokens::logical_line_end(self.tokens, self.source, offset)
    }
}
