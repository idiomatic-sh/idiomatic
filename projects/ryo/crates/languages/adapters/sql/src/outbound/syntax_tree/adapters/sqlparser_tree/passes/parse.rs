//! SQL tokenization and AST parsing entry point backed by `sqlparser`.

use super::super::constants::{
    SOFT_CAP_LEXEMES, SOFT_CAP_LINES, SOFT_CAP_NODES, SOFT_CAP_TEXT_BYTES,
};
use super::super::schemas;
use super::super::types::{LineStart, SqlLexeme, SqlSource, SqlStorage};
use super::lower;
use crate::domain::syntax::types as syntax_types;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{ByteSpan, Offset};
use sqlparser::dialect::GenericDialect;
use sqlparser::parser::Parser;
use sqlparser::tokenizer::{Token, Tokenizer};

/// Reset reusable worker storage while capping retained heap capacities.
pub(in super::super) fn reset_storage(storage: &mut SqlStorage) {
    storage.nodes.clear();
    if storage.nodes.capacity() > SOFT_CAP_NODES {
        storage.nodes.shrink_to(SOFT_CAP_NODES);
    }
    storage.lexemes.clear();
    if storage.lexemes.capacity() > SOFT_CAP_LEXEMES {
        storage.lexemes.shrink_to(SOFT_CAP_LEXEMES);
    }
    storage.decoded_text.0.clear();
    if storage.decoded_text.0.capacity() > SOFT_CAP_TEXT_BYTES {
        storage.decoded_text.0.shrink_to(SOFT_CAP_TEXT_BYTES);
    }
    storage.line_starts.clear();
    if storage.line_starts.capacity() > SOFT_CAP_LINES {
        storage.line_starts.shrink_to(SOFT_CAP_LINES);
    }
    storage.diagnostics.clear();
}

/// Populate `line_starts` with the byte offset of every 1-based line in `source`.
fn index_lines(source: SqlSource<'_>, out: &mut Vec<LineStart>) {
    out.clear();
    out.push(LineStart(0_u32));
    for (idx, byte) in source.0.bytes().enumerate() {
        if byte == b'\n' {
            let next = idx.saturating_add(1_usize);
            out.push(LineStart(u32::try_from(next).unwrap_or(u32::MAX)));
        }
    }
}

/// Tokenize and parse one SQL file into `storage`, returning its lexical `KindMask`.
///
/// # Errors
///
/// Records diagnostic spans in `storage.diagnostics` and returns `Err(())` when `sqlparser`
/// rejects lexically or syntactically malformed SQL.
pub(in super::super) fn parse_script(
    source: SqlSource<'_>,
    bom: Offset,
    storage: &mut SqlStorage,
) -> Result<KindMask, ()> {
    reset_storage(storage);
    index_lines(source, &mut storage.line_starts);

    let dialect = GenericDialect {};
    let mut tokenizer = Tokenizer::new(&dialect, source.0);
    let raw_tokens = match tokenizer.tokenize_with_location() {
        Ok(tokens) => tokens,
        Err(err) => {
            let start = schemas::location_to_offset(err.location, &storage.line_starts, source, bom);
            storage.diagnostics.push(ByteSpan { start, end: start });
            return Err(());
        }
    };

    let mut mask = KindMask::default();
    storage.lexemes.reserve(raw_tokens.len());
    for item in &raw_tokens {
        if matches!(item.token, Token::EOF) {
            continue;
        }
        let kind = syntax_types::kind_bits(schemas::token_kind(&item.token));
        let span = schemas::span_to_byte_span(item.span, &storage.line_starts, source, bom);
        let significance = schemas::token_significance(&item.token);
        mask.extend([kind]);
        storage.lexemes.push(SqlLexeme {
            kind,
            span,
            significance,
        });
    }

    let statements = match Parser::new(&dialect)
        .with_tokens_with_locations(raw_tokens)
        .parse_statements()
    {
        Ok(stmts) => stmts,
        Err(_err) => {
            let end = schemas::to_offset(source.0.len(), bom);
            storage.diagnostics.push(ByteSpan { start: bom, end });
            return Err(());
        }
    };

    lower::lower_script(&statements, source, bom, storage);
    Ok(mask)
}
