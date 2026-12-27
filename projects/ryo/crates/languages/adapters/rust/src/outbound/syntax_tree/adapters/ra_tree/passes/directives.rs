//! Scoped lint-level directive extraction (`#[allow]`, `#[expect]`, `#[warn]`, `#[deny]`, `#[forbid]`).

use super::super::constants::{ERROR_LEVELS, SILENT_LEVELS, WARN_LEVEL};
use crate::domain::syntax::types::{Directive, DirectiveName, Level, LexemeText};
use ra_ap_syntax::ast::{Attr, SourceFile};
use ra_ap_syntax::{AstNode as _, Edition, SyntaxKind};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;
use ryo_language::{ByteSpan, Flag};

/// Stateful collector extracting lint-level directives from scoped attributes.
struct DirectiveCollector<'a> {
    /// Destination directive list.
    result: &'a mut Vec<Directive>,
    /// Reusable scratch buffer accumulating one directive path at a time.
    path: String,
}

impl DirectiveCollector<'_> {
    /// Interpret a single attribute, never the surrounding file.
    fn extract(&mut self, text: LexemeText<'_>, span: ByteSpan) {
        let root = SourceFile::parse(text.0, Edition::CURRENT).tree();
        let Some(attr) = root.syntax().descendants().find_map(Attr::cast) else {
            return;
        };
        let Some((name, args)) = attr.as_simple_call() else {
            return;
        };
        let effect = if name == SILENT_LEVELS[0] || name == SILENT_LEVELS[1] {
            Level::Silent
        } else if name == WARN_LEVEL {
            Level::Warn
        } else if name == ERROR_LEVELS[0] || name == ERROR_LEVELS[1] {
            Level::Error
        } else {
            return;
        };
        self.path.clear();
        if self.path.capacity() > 256_usize {
            self.path.shrink_to(256_usize);
        }
        for item in args.syntax().children_with_tokens() {
            if item.kind().is_trivia() || item.kind() == SyntaxKind::L_PAREN {
                continue;
            }
            if matches!(item.kind(), SyntaxKind::COMMA | SyntaxKind::R_PAREN) {
                if !self.path.is_empty() {
                    self.result.push(Directive {
                        span,
                        name: DirectiveName(std::mem::take(&mut self.path)),
                        effect,
                    });
                }
            } else if let Some(tok) = item.as_token()
                && matches!(
                    tok.kind(),
                    SyntaxKind::IDENT | SyntaxKind::COLON | SyntaxKind::COLON2
                )
            {
                self.path.push_str(tok.text());
            } else {
                break;
            }
        }
    }
}

/// O(1) prefix check for attributes that may carry a lint-level directive.
fn maybe_level_directive(text: LexemeText<'_>) -> Flag {
    let rest = text.0.trim_start();
    let Some(after_hash) = rest.strip_prefix('#') else {
        return Flag::Lowered;
    };
    let after_bang = after_hash
        .trim_start()
        .strip_prefix('!')
        .unwrap_or(after_hash);
    let Some(after_bracket) = after_bang.trim_start().strip_prefix('[') else {
        return Flag::Lowered;
    };
    let head = after_bracket.trim_start();
    if head.starts_with('/')
        || head.starts_with(WARN_LEVEL)
        || head.starts_with(SILENT_LEVELS[0])
        || head.starts_with(SILENT_LEVELS[1])
        || head.starts_with(ERROR_LEVELS[0])
        || head.starts_with(ERROR_LEVELS[1])
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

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
    let mut collector = DirectiveCollector {
        result,
        path: String::with_capacity(64_usize),
    };
    for annotation in annotations {
        if let (Ok(start), Ok(end)) = (
            usize::try_from(u32::from(annotation.span.start)),
            usize::try_from(u32::from(annotation.span.end)),
        ) && let Some(text) = input.get(start..end)
            && maybe_level_directive(LexemeText(text)) == Flag::Raised
        {
            collector.extract(LexemeText(text), annotation.owner);
        }
    }
}
