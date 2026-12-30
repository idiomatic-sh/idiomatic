//! Shared token accumulator and selection filter for lazy Markdown tokenization passes.

use super::super::types::{MdNode, MdSource, OwnedToken};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, SyntaxToken, TokenProbe, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};

/// Scratch accumulator for one lazy Markdown token extraction pass.
pub(super) struct TokenCollector<'a> {
    /// Unsorted direct tokens tagged with their owning `MdNode`.
    pub(super) raw_tokens: Vec<OwnedToken>,
    /// Exact bitset of observed lexical token kinds across the document.
    pub(super) token_kinds: KindMask,
    /// Borrowed UTF-8 Markdown source text after any leading BOM.
    pub(super) source: MdSource<'a>,
    /// Leading BOM byte shift.
    pub(super) bom: Offset,
}

impl TokenCollector<'_> {
    /// Append one lexical token for `owner` and record its kind in `token_kinds`.
    #[inline]
    pub(super) fn push(
        &mut self,
        owner: MdNode,
        kind: Kind,
        field: FieldCode,
        span: ByteSpan,
        significance: TokenSignificance,
    ) {
        let bits = syntax_types::kind_bits(kind);
        self.token_kinds.extend([bits]);
        self.raw_tokens.push(OwnedToken {
            owner,
            token: SyntaxToken {
                kind: bits,
                field,
                span,
                significance,
            },
        });
    }

    /// Push a single significant token covering `span` with no field role.
    #[inline]
    pub(super) fn push_span(&mut self, node: MdNode, token: Token, span: ByteSpan) {
        self.push(
            node,
            Kind::Token(token),
            FieldCode::NO_FIELD,
            span,
            TokenSignificance::Significant,
        );
    }
}

/// Append all tokens from `slice` accepted by `selection` into `out`.
pub(in super::super) fn push_selected_tokens(
    slice: &[SyntaxToken],
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    if selection == TokenSelection::All {
        out.extend_from_slice(slice);
        return;
    }
    for &tok in slice {
        if selection[TokenProbe {
            kind: tok.kind,
            significance: tok.significance,
        }] == Flag::Raised
        {
            out.push(tok);
        }
    }
}
