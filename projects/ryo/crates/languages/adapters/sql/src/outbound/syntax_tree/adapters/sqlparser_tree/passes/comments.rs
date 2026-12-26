//! Lazy SQL raw comment extraction from `sqlparser` lexical tokens.

use super::super::constants::{
    BLOCK_COMMENT_DELIM_LEN, DASH_COMMENT_PREFIX, DASH_COMMENT_PREFIX_LEN,
};
use super::super::types::{SqlLexeme, SqlSource};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::{ByteSpan, Offset};

/// Materialize all SQL single-line (`--`, `#`) and block (`/* ... */`) comments in byte order.
pub(in super::super) fn collect_comments(
    lexemes: &[SqlLexeme],
    source: SqlSource<'_>,
    bom: Offset,
) -> Box<[RawComment]> {
    let line_kind = syntax_types::kind_bits(Kind::Extra(Extra::LineComment));
    let block_kind = syntax_types::kind_bits(Kind::Extra(Extra::BlockComment));
    let bom_usize = usize::try_from(u32::from(bom)).unwrap_or(0_usize);
    let mut out = Vec::new();

    for lex in lexemes {
        if lex.kind != line_kind && lex.kind != block_kind {
            continue;
        }
        let start = usize::try_from(u32::from(lex.span.start))
            .unwrap_or(0_usize)
            .saturating_sub(bom_usize);
        let end = usize::try_from(u32::from(lex.span.end))
            .unwrap_or(0_usize)
            .saturating_sub(bom_usize);
        let raw = source.0.get(start..end).unwrap_or_default();

        if lex.kind == line_kind {
            let trimmed_end = raw.trim_end_matches(['\r', '\n']).len();
            let prefix_len = if raw.starts_with(DASH_COMMENT_PREFIX) {
                DASH_COMMENT_PREFIX_LEN
            } else {
                usize::from(raw.starts_with('#'))
            };
            let body_end = start.saturating_add(trimmed_end);
            let body_start = start.saturating_add(prefix_len).min(body_end);
            out.push(RawComment {
                span: ByteSpan {
                    start: lex.span.start,
                    end: Offset::from(
                        u32::try_from(bom_usize.saturating_add(body_end)).unwrap_or(u32::MAX),
                    ),
                },
                body: ByteSpan {
                    start: Offset::from(
                        u32::try_from(bom_usize.saturating_add(body_start)).unwrap_or(u32::MAX),
                    ),
                    end: Offset::from(
                        u32::try_from(bom_usize.saturating_add(body_end)).unwrap_or(u32::MAX),
                    ),
                },
            });
        } else {
            let body_start = start.saturating_add(BLOCK_COMMENT_DELIM_LEN).min(end);
            let body_end = end.saturating_sub(BLOCK_COMMENT_DELIM_LEN).max(body_start);
            out.push(RawComment {
                span: lex.span,
                body: ByteSpan {
                    start: Offset::from(
                        u32::try_from(bom_usize.saturating_add(body_start)).unwrap_or(u32::MAX),
                    ),
                    end: Offset::from(
                        u32::try_from(bom_usize.saturating_add(body_end)).unwrap_or(u32::MAX),
                    ),
                },
            });
        }
    }
    out.into_boxed_slice()
}
