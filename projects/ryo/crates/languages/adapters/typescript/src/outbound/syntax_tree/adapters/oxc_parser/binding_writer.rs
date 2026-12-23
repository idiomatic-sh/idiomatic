//! Resolve names against the current program.
use super::{
    constants as words,
    types::{BindingWord, ReadMiss, RegexBody, RegexCarrier, RegexInput},
};
use crate::domain::bindings::constants as bindings;
use crate::domain::packages::constants::EMPTY;
use crate::domain::patterns::constants::REGEXP_CONSTRUCTOR;
use oxc_ast::ast::{Argument, BindingPattern, Expression, IdentifierReference};
use oxc_ast::{AstKind, ast::Comment};
use oxc_parser::Kind as Lexeme;
use oxc_regular_expression::Options;
use oxc_semantic::{AstNode, Semantic, SymbolId};
use oxc_span::{GetSpan as _, Span};
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, BindingState};
use ryo_language::walk::concepts::syntax_stream::schema::{
    RawComment, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::{ByteSpan, SyntaxProperty as Property};
use std::collections::{BTreeMap, BTreeSet};
/// Integer range of a catalog cell.
type Magnitude = i64;
/// Borrowed fact spelling.
type Spelling = str;

/// Convert native coordinates without changing their origin.
pub(super) fn bytes(span: Span) -> ByteSpan {
    ByteSpan {
        start: span.start.into(),
        end: span.end.into(),
    }
}
/// Encode counts and truth values.
fn number(value: impl Into<Magnitude>) -> SyntaxValue {
    SyntaxValue::Number(value.into().into())
}
/// Own one requested category.
fn text(value: &Spelling) -> SyntaxValue {
    SyntaxValue::Text(value.to_owned())
}
/// Keep the parser span, and exclude delimiters and the CR of a CRLF ending.
pub(super) fn raw_comment(comment: &Comment, source: &Spelling) -> RawComment {
    let mut body = comment.content_span();
    if body.source_text(source).ends_with('\r') {
        body.end -= 1;
    }
    RawComment {
        span: bytes(comment.span),
        body: bytes(body),
    }
}

/// Per-symbol totals populated only on the first request for each direction.
#[derive(Default)]
pub(super) struct ReferenceCounts {
    /// Read references.
    reads: BTreeMap<SymbolId, Magnitude>,
    /// Write references.
    writes: BTreeMap<SymbolId, Magnitude>,
}
/// Read the requested semantic column.
pub(super) fn answer(
    semantic: &Semantic<'_>,
    node: &AstNode<'_>,
    property: Property,

    counts: &mut ReferenceCounts,
) -> Result<SyntaxValue, ReadMiss> {
    if matches!(
        property,
        Property::BindingDepth
            | Property::BindingTarget
            | Property::StringEscaped
            | Property::StringDecoded
    ) {
        let BindingDestination { kind, depth } = target(semantic, node.kind())?;
        if property == Property::BindingDepth {
            return matches!(node.kind(), AstKind::IdentifierReference(_))
                .then(|| number(depth))
                .ok_or(ReadMiss::Property);
        }
        if property == Property::StringDecoded {
            return decoded(kind).map(text);
        }
        if property == Property::StringEscaped {
            return decoded(kind).map(|_| {
                number(
                    kind.span()
                        .source_text(semantic.source_text())
                        .contains('\\'),
                )
            });
        }
        return destination(kind, depth);
    }
    if property == Property::ScopeId {
        return Ok(number(node.scope_id().raw().get()));
    }
    binding(semantic, node, property, counts)
}

/// Read one declaration or use from the symbol table.
fn binding(
    semantic: &Semantic<'_>,
    node: &AstNode<'_>,
    property: Property,
    counts: &mut ReferenceCounts,
) -> Result<SyntaxValue, ReadMiss> {
    let scopes = semantic.scoping();
    let (symbol, access) = if let AstKind::IdentifierReference(id) = node.kind() {
        let reference = scopes.get_reference(id.reference_id.get().ok_or(ReadMiss::Binding)?);
        if property == Property::BindingState && reference.symbol_id().is_none() {
            return Ok(SyntaxValue::BindingState(
                if bindings::BUILTINS.contains(&id.name.as_str()) {
                    BindingState::Builtin
                } else {
                    BindingState::Unbound
                },
            ));
        }
        let access = match (reference.is_write(), reference.is_read()) {
            (true, true) => BindingAccess::ReadWrite,
            (true, false) => BindingAccess::Write,
            (false, true) => BindingAccess::Read,
            (false, false) => BindingAccess::Type,
        };
        (reference.symbol_id().ok_or(ReadMiss::Binding), access)
    } else if let AstKind::BindingIdentifier(id) = node.kind() {
        (
            id.symbol_id.get().ok_or(ReadMiss::Binding),
            BindingAccess::Declaration,
        )
    } else {
        return Err(ReadMiss::Binding);
    };
    if property == Property::BindingAccess {
        return Ok(SyntaxValue::BindingAccess(access));
    }
    let symbol = symbol?;
    Ok(match (property, scopes.symbol_flags(symbol)) {
        (Property::BindingDeclaration, _) => declarations(semantic, symbol),
        (Property::BindingValueReads, _) => number(
            scopes
                .get_resolved_references(symbol)
                .map(|reference| Magnitude::from(reference.is_read() && !reference.is_type()))
                .sum::<Magnitude>(),
        ),
        (Property::BindingId, _) => number(scopes.symbol_span(symbol).start),
        (Property::BindingKind, flags) => {
            text(match (semantic.symbol_declaration(symbol).kind(), flags) {
                (AstKind::VariableDeclarator(it), _) => it.kind.as_str(),
                (AstKind::ImportNamespaceSpecifier(_), _) => BindingWord::Namespace.into(),
                (AstKind::FormalParameter(_) | AstKind::FormalParameterRest(_), _) => {
                    BindingWord::Parameter.into()
                }
                (_, flags) if flags.is_function() => Lexeme::Function.to_str(),
                (AstKind::TSImportEqualsDeclaration(_), _) => BindingWord::ImportEquals.into(),
                (_, flags) if flags.is_import() => Lexeme::Import.to_str(),
                (_, flags) if flags.is_class() => Lexeme::Class.to_str(),
                (_, flags) if flags.is_catch_variable() => Lexeme::Catch.to_str(),
                (_, flags) if flags.is_enum() => Lexeme::Enum.to_str(),
                (_, flags) if flags.is_interface() => Lexeme::Interface.to_str(),
                (_, flags) if flags.is_type() => bindings::TYPE,
                _ => BindingWord::Variable.into(),
            })
        }
        (Property::BindingState, _) => {
            SyntaxValue::BindingState(if scopes.symbol_redeclarations(symbol).is_empty() {
                BindingState::UniqueDeclaration
            } else {
                BindingState::AlternativeDeclarations
            })
        }
        (Property::BindingReads, _) => number(*counts.reads.entry(symbol).or_insert_with(|| {
            scopes
                .get_resolved_references(symbol)
                .map(|reference| i64::from(reference.is_read() || reference.is_type()))
                .sum()
        })),
        (Property::BindingWrites, _) => number(*counts.writes.entry(symbol).or_insert_with(|| {
            scopes
                .get_resolved_references(symbol)
                .map(|reference| i64::from(reference.is_write()))
                .sum()
        })),
        _ => return Err(ReadMiss::Binding),
    })
}

/// A declaration lookup uses the symbol table directly. Only simple stable
/// initializers can propagate values across a reference.
struct BindingDestination<'a> {
    /// Resolved syntax.
    kind: AstKind<'a>,
    /// Number of bindings followed.
    depth: Magnitude,
}

/// Resolve a stable initializer chain.
fn target<'a>(
    semantic: &Semantic<'a>,
    mut kind: AstKind<'a>,
) -> Result<BindingDestination<'a>, ReadMiss> {
    let scopes = semantic.scoping();
    let mut seen = BTreeSet::new();
    let mut depth = 0;
    while let AstKind::IdentifierReference(id) = kind {
        let Some(symbol) = scopes
            .get_reference(id.reference_id.get().ok_or(ReadMiss::Binding)?)
            .symbol_id()
        else {
            break;
        };
        if !seen.insert(symbol)
            || !scopes.symbol_redeclarations(symbol).is_empty()
            || scopes.symbol_is_mutated(symbol)
        {
            return Err(ReadMiss::Binding);
        }
        let AstKind::VariableDeclarator(decl) = semantic.symbol_declaration(symbol).kind() else {
            return Err(ReadMiss::Binding);
        };
        if !matches!(decl.id, BindingPattern::BindingIdentifier(_)) {
            return Err(ReadMiss::Binding);
        }
        let init = decl.init.as_ref().ok_or(ReadMiss::Binding)?;
        if decl.span.end != init.span().end {
            return Err(ReadMiss::Binding);
        }
        kind = AstKind::from_expression(init);
        depth += 1;
    }
    Ok(BindingDestination { kind, depth })
}

/// Static string content after language escape processing.
pub(super) fn decoded(kind: AstKind<'_>) -> Result<&Spelling, ReadMiss> {
    if let AstKind::StringLiteral(it) = kind {
        return Ok(it.value.as_str());
    }
    let AstKind::TemplateLiteral(it) = kind else {
        return Err(ReadMiss::Dynamic);
    };
    if !it.is_no_substitution_template() {
        return Err(ReadMiss::Dynamic);
    }
    let cooked = it
        .quasis
        .first()
        .and_then(|quasi| quasi.value.cooked.as_ref())
        .ok_or(ReadMiss::Dynamic)?;
    Ok(cooked.as_str())
}

/// Identify native carriers before allocating any parser storage.
pub(super) fn carrier<'a>(
    semantic: &Semantic<'a>,
    kind: AstKind<'a>,
) -> Result<RegexInput<'a>, ReadMiss> {
    let source = semantic.source_text();
    if let AstKind::RegExpLiteral(it) = kind {
        return literal(source, it.span);
    }
    let (callee, args) = if let AstKind::CallExpression(it) = kind {
        (&it.callee, &it.arguments)
    } else if let AstKind::NewExpression(it) = kind {
        (&it.callee, &it.arguments)
    } else {
        return Err(ReadMiss::Pattern);
    };
    let global = |id: &IdentifierReference<'_>| {
        semantic
            .scoping()
            .get_reference(id.reference_id())
            .symbol_id()
            .is_none()
    };
    let callee = callee.without_parentheses();
    let target_name = if let Expression::Identifier(id) = callee {
        if id.name != REGEXP_CONSTRUCTOR {
            return Err(ReadMiss::Pattern);
        }
        id
    } else {
        let member = callee.as_member_expression().ok_or(ReadMiss::Pattern)?;
        let Expression::Identifier(id) = member.object() else {
            return Err(ReadMiss::Pattern);
        };
        if member.static_property_name() != Some(REGEXP_CONSTRUCTOR)
            || !words::GLOBAL_OBJECTS.contains(&id.name.as_str())
        {
            return Err(ReadMiss::Pattern);
        }
        id
    };
    if !global(target_name) {
        return Err(ReadMiss::Pattern);
    }
    let resolve = |arg: &'a Argument<'a>| {
        target(
            semantic,
            AstKind::from_expression(arg.as_expression().ok_or(ReadMiss::Pattern)?),
        )
        .map(|destination| destination.kind)
    };
    let (body, body_kind, pattern_span_offset) = match args.first().map(resolve) {
        Some(Ok(value)) if decoded(value).is_ok() => (
            value.span().source_text(source),
            RegexBody::Static,
            value.span().start,
        ),
        None => (words::OMITTED_BODY, RegexBody::Static, 0),
        Some(_) => (words::OMITTED_BODY, RegexBody::Dynamic, 0),
    };
    let (flags, carrier, flags_span_offset) = if let Some(arg) = args.get(1) {
        let value = resolve(arg)?;
        (
            decoded(value)?,
            RegexCarrier::WithFlags(value.span().source_text(source)),
            value.span().start,
        )
    } else {
        (EMPTY, RegexCarrier::Constructor, 0)
    };
    Ok(RegexInput {
        body,
        flags,
        carrier,
        body_kind,
        options: Options {
            pattern_span_offset,
            flags_span_offset,
        },
    })
}

/// Expose initializer coordinates separately from alias depth and cooked text.
fn destination(kind: AstKind<'_>, depth: Magnitude) -> Result<SyntaxValue, ReadMiss> {
    if depth == 0 {
        return Err(ReadMiss::Binding);
    }
    if let AstKind::IdentifierReference(id) = kind {
        return Ok(text(id.name.as_str()));
    }
    if let AstKind::NewExpression(call) = kind {
        let Expression::Identifier(name) = &call.callee else {
            return Err(ReadMiss::Binding);
        };
        return Ok(SyntaxValue::Text(format!("new {}", name.name)));
    }
    let key = if matches!(kind, AstKind::StringLiteral(_)) {
        <&str>::from(BindingWord::String)
    } else if matches!(kind, AstKind::TemplateLiteral(_)) {
        <&str>::from(BindingWord::Template)
    } else {
        return Err(ReadMiss::Binding);
    };
    Ok(SyntaxValue::Items(Box::new([SyntaxItem {
        span: bytes(kind.span()),
        key: SyntaxItemKey::Text(key.into()),
    }])))
}
/// Borrow the body and flags of a regex literal.
pub(super) fn literal(source: &Spelling, span: Span) -> Result<RegexInput<'_>, ReadMiss> {
    let (body, flags) = span
        .source_text(source)
        .strip_prefix('/')
        .ok_or(ReadMiss::Pattern)?
        .rsplit_once('/')
        .ok_or(ReadMiss::Pattern)?;
    let Ok(size) = u32::try_from(flags.len()) else {
        return Err(ReadMiss::Pattern);
    };
    Ok(RegexInput {
        body,
        flags,
        carrier: RegexCarrier::Literal,
        body_kind: RegexBody::Static,
        options: Options {
            pattern_span_offset: span.start + 1,
            flags_span_offset: span.end - size,
        },
    })
}

/// All declaration sites in native order.
fn declarations(semantic: &Semantic<'_>, symbol: SymbolId) -> SyntaxValue {
    let scopes = semantic.scoping();
    let primary = scopes.symbol_span(symbol);
    let declarations = std::iter::once(primary).chain(
        scopes
            .symbol_redeclarations(symbol)
            .iter()
            .map(|declaration| declaration.span)
            .filter(|span| *span != primary),
    );
    SyntaxValue::Items(
        declarations
            .map(|span| SyntaxItem {
                span: bytes(span),
                key: SyntaxItemKey::Text(
                    if span == primary {
                        <&str>::from(BindingWord::Primary)
                    } else {
                        <&str>::from(BindingWord::Additional)
                    }
                    .into(),
                ),
            })
            .collect(),
    )
}
