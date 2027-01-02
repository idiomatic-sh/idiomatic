//! SQL tokenization and AST parsing entry point backed by `sqlparser`.

use super::super::constants::{
    SOFT_CAP_LEXEMES, SOFT_CAP_LINES, SOFT_CAP_NODES, SOFT_CAP_TEXT_BYTES,
};
use super::super::schemas;
use super::super::types::{
    LowerError, ParseFailure, ParseMasks, PrevSigKind, SqlLexeme, SqlSource, SqlStorage,
};
use super::{dismantle, lower_driver};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::walk::concepts::syntax_tree::schema::{
    EMPTY_KIND_MASK, KindMask, TokenSignificance,
};
use ryo_language::{ByteSpan, Flag, Offset};
use sqlparser::ast::Statement;
use sqlparser::dialect::GenericDialect;
use sqlparser::parser::Parser;
use sqlparser::tokenizer::{Token, Tokenizer};
use strum::IntoEnumIterator as _;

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
    storage.line_index.lines.clear();
    if storage.line_index.lines.capacity() > SOFT_CAP_LINES {
        storage.line_index.lines.shrink_to(SOFT_CAP_LINES);
    }
    storage.line_index.utf8_col_bytes.clear();
    if storage.line_index.utf8_col_bytes.capacity() > SOFT_CAP_TEXT_BYTES {
        storage
            .line_index
            .utf8_col_bytes
            .shrink_to(SOFT_CAP_TEXT_BYTES);
    }
    storage.diagnostics.clear();
    storage.diagnostics.shrink_to(64_usize);
}

/// Invert `present_nodes` over all SQL AST `Node` kinds to form the exact absent-node bitset.
fn absent_node_mask(present_nodes: KindMask) -> KindMask {
    let mut absent = EMPTY_KIND_MASK;
    for kind in Node::iter() {
        let bits = syntax_types::kind_bits(Kind::Node(kind));
        if present_nodes[bits] == Flag::Lowered {
            absent.extend([bits]);
        }
    }
    absent
}

/// Tokenize and parse one SQL file into `storage`, returning exact AST and lexical screening masks.
///
/// # Errors
///
/// Records diagnostic spans in `storage.diagnostics` and returns `Err(ParseFailure::SyntaxError)`
/// when `sqlparser` rejects lexically or syntactically malformed SQL, or
/// `Err(ParseFailure::LowerInvariant)` if AST lowering violates an internal stack invariant.
pub(in super::super) fn parse_script(
    source: SqlSource<'_>,
    bom: Offset,
    storage: &mut SqlStorage,
) -> Result<ParseMasks, ParseFailure> {
    reset_storage(storage);
    schemas::build_line_index(source, &mut storage.line_index);

    let dialect = GenericDialect {};
    let mut tokenizer = Tokenizer::new(&dialect, source.0);
    let raw_tokens = match tokenizer.tokenize_with_location() {
        Ok(tokens) => tokens,
        Err(err) => {
            let start = schemas::location_to_offset(err.location, &storage.line_index, source, bom);
            storage.diagnostics.push(ByteSpan { start, end: start });
            return Err(ParseFailure::SyntaxError);
        }
    };

    let mut present_tokens = EMPTY_KIND_MASK;
    let mut adjacent_tokens = EMPTY_KIND_MASK;
    let mut prev_sig = PrevSigKind::Absent;
    storage.lexemes.reserve(raw_tokens.len());
    for item in &raw_tokens {
        if matches!(item.token, Token::EOF) {
            continue;
        }
        let kind = syntax_types::kind_bits(schemas::token_kind(&item.token));
        let span = schemas::span_to_byte_span(item.span, &storage.line_index, source, bom);
        let significance = schemas::token_significance(&item.token);
        present_tokens.extend([kind]);
        match significance {
            TokenSignificance::Significant => {
                if prev_sig == PrevSigKind::Kind(kind) {
                    adjacent_tokens.extend([kind]);
                }
                prev_sig = PrevSigKind::Kind(kind);
            }
            TokenSignificance::Trivia => {
                adjacent_tokens.extend([kind]);
            }
        }
        storage.lexemes.push(SqlLexeme {
            kind,
            span,
            significance,
        });
    }

    let Ok(statements) = Parser::new(&dialect)
        .with_tokens_with_locations(raw_tokens)
        .parse_statements()
    else {
        let end = schemas::to_offset(source.0.len(), bom);
        storage.diagnostics.push(ByteSpan { start: bom, end });
        return Err(ParseFailure::SyntaxError);
    };

    let present_nodes = lower_and_dismantle(statements, source, bom, storage)
        .map_err(ParseFailure::LowerInvariant)?;
    let absent_nodes = absent_node_mask(present_nodes);
    Ok(ParseMasks {
        present_tokens,
        adjacent_tokens,
        absent_nodes,
    })
}

/// Lower owned `sqlparser` statements into `storage` and iteratively dismantle the AST in O(1) stack.
///
/// # Errors
/// Returns [`LowerError`] if iterative lowering detects a value-stack invariant violation.
pub(in super::super) fn lower_and_dismantle(
    statements: Vec<Statement>,
    source: SqlSource<'_>,
    bom: Offset,
    storage: &mut SqlStorage,
) -> Result<KindMask, LowerError> {
    let result = lower_driver::lower_script(&statements, source, bom, storage);
    dismantle::dismantle_statements(statements);
    result
}
