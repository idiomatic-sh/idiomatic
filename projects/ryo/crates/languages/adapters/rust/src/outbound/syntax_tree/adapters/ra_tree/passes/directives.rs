//! Scoped lint-level directive extraction (`#[allow]`, `#[expect]`, `#[warn]`, `#[deny]`, `#[forbid]`).

use super::super::constants::{ERROR_LEVELS, SILENT_LEVELS, WARN_LEVEL};
use crate::domain::syntax::types::{Directive, DirectiveName, Level, LexemeText};
use ra_ap_syntax::ast::{Attr, SourceFile};
use ra_ap_syntax::{AstNode as _, Edition, SyntaxKind};
use ryo_language::ByteSpan;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;

/// Decode only attributes in files with surviving candidates. Grammar scope
/// comes directly from the original visit.
pub(in super::super) fn directives(
    source: ByteSlice<'_>,
    annotations: &[ScopedAnnotation],
    result: &mut Vec<Directive>,
) {
    result.clear();
    let Ok(input) = std::str::from_utf8(source.into()) else {
        return;
    };
    for annotation in annotations {
        if let (Ok(start), Ok(end)) = (
            usize::try_from(u32::from(annotation.span.start)),
            usize::try_from(u32::from(annotation.span.end)),
        ) && let Some(text) = input.get(start..end)
            && (text.contains(WARN_LEVEL)
                || SILENT_LEVELS
                    .iter()
                    .chain(&ERROR_LEVELS)
                    .any(|name| text.contains(name)))
        {
            extract(LexemeText(text), annotation.owner, result);
        }
    }
}

/// Interpret a single attribute, never the surrounding file.
fn extract(text: LexemeText<'_>, span: ByteSpan, result: &mut Vec<Directive>) {
    let root = SourceFile::parse(text.0, Edition::CURRENT).tree();
    let Some(attr) = root.syntax().descendants().find_map(Attr::cast) else {
        return;
    };
    let Some((name, args)) = attr.as_simple_call() else {
        return;
    };
    let effect = if SILENT_LEVELS.contains(&name.as_str()) {
        Level::Silent
    } else if name == WARN_LEVEL {
        Level::Warn
    } else if ERROR_LEVELS.contains(&name.as_str()) {
        Level::Error
    } else {
        return;
    };
    let mut path = String::new();
    for item in args.syntax().children_with_tokens() {
        if item.kind().is_trivia() || item.kind() == SyntaxKind::L_PAREN {
            continue;
        }
        if matches!(item.kind(), SyntaxKind::COMMA | SyntaxKind::R_PAREN) {
            if !path.is_empty() {
                result.push(Directive {
                    span,
                    name: DirectiveName(std::mem::take(&mut path)),
                    effect,
                });
            }
        } else if matches!(
            item.kind(),
            SyntaxKind::IDENT | SyntaxKind::COLON | SyntaxKind::COLON2
        ) {
            path.push_str(&item.to_string());
        } else {
            break;
        }
    }
}
