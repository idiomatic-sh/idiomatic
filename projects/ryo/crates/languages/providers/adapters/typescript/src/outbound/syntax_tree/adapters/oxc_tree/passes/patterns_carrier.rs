//! Regular-expression literal and `RegExp(...)` constructor carrier extraction.

use super::super::constants::{
    EMPTY, EMPTY_PATTERN, GLOBAL, GLOBAL_THIS, REGEX_DELIMITER, REGEXP_CONSTRUCTOR, WINDOW,
};
use super::super::types::{
    OxcFactMiss, OxcPatternBody, OxcPatternCarrier, OxcPatternInput, ResolveCtx, SourceText,
};
use super::semantics;
use super::semantics_locate::{self, LocateCache};
use oxc_ast::AstKind;
use oxc_ast::ast::{Argument, Expression};
use oxc_regular_expression::Options;
use oxc_span::{GetSpan as _, Span};
use ryo_language::Flag;

/// Extract regex literal body/flags without allocations.
pub(in super::super) fn literal_pattern_input(
    source: SourceText<'_>,
    span: Span,
) -> Result<OxcPatternInput<'_>, OxcFactMiss> {
    let (body, flags) = span
        .source_text(source.0)
        .strip_prefix(REGEX_DELIMITER)
        .ok_or(OxcFactMiss::Pattern)?
        .rsplit_once(REGEX_DELIMITER)
        .ok_or(OxcFactMiss::Pattern)?;
    let Ok(size) = u32::try_from(flags.len()) else {
        return Err(OxcFactMiss::Pattern);
    };
    Ok(OxcPatternInput {
        body: SourceText(body),
        flags: SourceText(flags),
        carrier: OxcPatternCarrier::Literal,
        body_kind: OxcPatternBody::Static,
        options: Options {
            pattern_span_offset: span.start + 1,
            flags_span_offset: span.end - size,
        },
    })
}

/// Optional native AST node inside constructor regex carrier assembly.
#[derive(Clone, Copy)]
enum OptionalAst<'a> {
    /// Argument is absent or not statically resolved.
    Absent,
    /// Statically resolved AST node.
    Present(AstKind<'a>),
}

/// Resolved constructor body/flags AST targets ready to assemble into `OxcPatternInput`.
#[derive(Clone, Copy)]
struct ConstructorParts<'a> {
    /// Static string body node, if resolved.
    body: OptionalAst<'a>,
    /// Flags string node, if supplied.
    flags: OptionalAst<'a>,
    /// Whether the first argument resolved to a `RegExpLiteral`.
    is_regex_arg: Flag,
    /// Whether the constructor call had zero arguments (`new RegExp()`).
    empty_args: Flag,
}

/// Assemble an `OxcPatternInput` from pre-resolved constructor body and flags nodes.
fn assemble_constructor_input<'a>(
    source: SourceText<'a>,
    parts: ConstructorParts<'a>,
) -> Result<OxcPatternInput<'a>, OxcFactMiss> {
    let body_kind =
        if matches!(parts.body, OptionalAst::Present(_)) || parts.empty_args == Flag::Raised {
            OxcPatternBody::Static
        } else {
            OxcPatternBody::Dynamic
        };
    if body_kind == OxcPatternBody::Dynamic
        && matches!(parts.flags, OptionalAst::Absent)
        && parts.is_regex_arg == Flag::Lowered
    {
        return Err(OxcFactMiss::Pattern);
    }
    Ok(OxcPatternInput {
        body: SourceText(match parts.body {
            OptionalAst::Present(dest) => dest.span().source_text(source.0),
            OptionalAst::Absent => EMPTY_PATTERN,
        }),
        flags: match parts.flags {
            OptionalAst::Present(dest) => semantics::decoded_string(dest)?,
            OptionalAst::Absent => SourceText(EMPTY),
        },
        carrier: match parts.flags {
            OptionalAst::Present(dest) => {
                OxcPatternCarrier::WithFlags(SourceText(dest.span().source_text(source.0)))
            }
            OptionalAst::Absent => OxcPatternCarrier::Constructor,
        },
        body_kind,
        options: Options {
            pattern_span_offset: match parts.body {
                OptionalAst::Present(dest) => dest.span().start,
                OptionalAst::Absent => 0,
            },
            flags_span_offset: match parts.flags {
                OptionalAst::Present(dest) => dest.span().start,
                OptionalAst::Absent => 0,
            },
        },
    })
}

/// Syntactic pre-classification of a `CallExpression` or `NewExpression` regex carrier.
pub(in super::super) enum DirectPatternCheck<'a> {
    /// Callee is not `RegExp` or `(globalThis|global|window).RegExp` (zero `Scoping` needed).
    NotCarrier,
    /// Pure literal `RegExp(...)` call resolved without invoking `oxc_semantic`.
    Resolved(OxcPatternInput<'a>),
    /// Needs `Scoping` (global receiver shadowing check or identifier argument alias resolution).
    NeedsScoping,
}

/// Pre-classify a `CallExpression` or `NewExpression` carrier without building `oxc_semantic`.
pub(in super::super) fn check_direct_constructor<'a>(
    source: SourceText<'a>,
    kind: AstKind<'a>,
) -> DirectPatternCheck<'a> {
    let (callee, args) = if let AstKind::CallExpression(call) = kind {
        (&call.callee, &call.arguments)
    } else if let AstKind::NewExpression(call) = kind {
        (&call.callee, &call.arguments)
    } else {
        return DirectPatternCheck::NotCarrier;
    };
    let direct_callee = if let Expression::Identifier(ident) = callee {
        if ident.name == REGEXP_CONSTRUCTOR {
            Flag::Raised
        } else {
            return DirectPatternCheck::NotCarrier;
        }
    } else if callee.as_member_expression().is_some_and(|member| {
        member.static_property_name() == Some(REGEXP_CONSTRUCTOR)
            && matches!(
                member.object(),
                Expression::Identifier(ident)
                    if matches!(ident.name.as_str(), GLOBAL_THIS | GLOBAL | WINDOW)
            )
    }) {
        Flag::Lowered
    } else {
        return DirectPatternCheck::NotCarrier;
    };
    if direct_callee == Flag::Lowered {
        return DirectPatternCheck::NeedsScoping;
    }
    let first_expr = args
        .first()
        .and_then(Argument::as_expression)
        .map(Expression::without_parentheses);
    let second_expr = args
        .get(1)
        .and_then(Argument::as_expression)
        .map(Expression::without_parentheses);
    if matches!(first_expr, Some(Expression::Identifier(_)))
        || matches!(second_expr, Some(Expression::Identifier(_)))
    {
        return DirectPatternCheck::NeedsScoping;
    }
    let first_kind = first_expr.map(AstKind::from_expression);
    let body = first_kind
        .filter(|&dest| semantics::decoded_string(dest).is_ok())
        .map_or(OptionalAst::Absent, OptionalAst::Present);
    let is_regex_arg = if matches!(first_kind, Some(AstKind::RegExpLiteral(_))) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let flags = match args.get(1) {
        Some(_) => {
            let Some(dest) = second_expr.map(AstKind::from_expression) else {
                return DirectPatternCheck::NotCarrier;
            };
            OptionalAst::Present(dest)
        }
        None => OptionalAst::Absent,
    };
    let empty_args = if args.is_empty() {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    match assemble_constructor_input(
        source,
        ConstructorParts {
            body,
            flags,
            is_regex_arg,
            empty_args,
        },
    ) {
        Ok(input) => DirectPatternCheck::Resolved(input),
        Err(_) => DirectPatternCheck::NotCarrier,
    }
}

/// Extract `RegExp(...)` constructor carrier while respecting lexical shadowing of both `RegExp`
/// and global receiver objects (`globalThis`, `global`, `window`).
pub(in super::super) fn constructor_pattern_input<'a>(
    ctx: ResolveCtx<'_, 'a>,
    source: SourceText<'a>,
    kind: AstKind<'a>,
    cache: &mut LocateCache<'a>,
) -> Result<OxcPatternInput<'a>, OxcFactMiss> {
    if let AstKind::RegExpLiteral(lit) = kind {
        return literal_pattern_input(source, lit.span);
    }
    let (callee, args) = if let AstKind::CallExpression(call) = kind {
        (&call.callee, &call.arguments)
    } else if let AstKind::NewExpression(call) = kind {
        (&call.callee, &call.arguments)
    } else {
        return Err(OxcFactMiss::Pattern);
    };
    let is_regexp = if let Expression::Identifier(ident) = callee {
        ident.name == REGEXP_CONSTRUCTOR
    } else {
        callee.as_member_expression().is_some_and(|member| {
            member.static_property_name() == Some(REGEXP_CONSTRUCTOR)
                && matches!(
                    member.object(),
                    Expression::Identifier(ident)
                        if matches!(ident.name.as_str(), GLOBAL_THIS | GLOBAL | WINDOW)
                            && semantics::is_unbound_ident(ctx.scopes, ident) == Flag::Raised
                )
        })
    };
    if !is_regexp {
        return Err(OxcFactMiss::Pattern);
    }
    let mut resolve = |arg: &'a Argument<'a>| {
        let expr = arg
            .as_expression()
            .ok_or(OxcFactMiss::Pattern)?
            .without_parentheses();
        semantics_locate::resolve_target_from_scoping(ctx, AstKind::from_expression(expr), cache)
            .map(|resolved| resolved.target)
    };
    let first_resolved = args.first().map(&mut resolve);
    let body = match first_resolved {
        Some(Ok(dest)) if semantics::decoded_string(dest).is_ok() => OptionalAst::Present(dest),
        Some(Ok(_) | Err(_)) | None => OptionalAst::Absent,
    };
    let is_regex_arg = if matches!(first_resolved, Some(Ok(AstKind::RegExpLiteral(_)))) {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let flags = match args.get(1) {
        Some(arg) => OptionalAst::Present(resolve(arg)?),
        None => OptionalAst::Absent,
    };
    let empty_args = if args.is_empty() {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    assemble_constructor_input(
        source,
        ConstructorParts {
            body,
            flags,
            is_regex_arg,
            empty_args,
        },
    )
}
