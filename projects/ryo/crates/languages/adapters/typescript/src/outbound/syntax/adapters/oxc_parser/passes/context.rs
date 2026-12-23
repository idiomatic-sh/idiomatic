//! Answer deduplicated file-relative reads after the last grammar event.
use super::super::constants as words;

use super::super::types::FactMiss;
use super::flow::{self, GraphDemand};
use super::{LiteralReader, NativeReader, PatternBody, PatternCarrier, PatternInput, Visitors};

use super::flow::GraphServicePort as _;
use super::pattern_facts::PatternFactsServicePort as _;
use crate::domain::bindings::constants as bindings;
use crate::domain::packages::constants::EMPTY;
use crate::domain::patterns::constants::REGEXP_CONSTRUCTOR;
use oxc_ast::ast::{Argument, BindingPattern, Expression};
use oxc_ast::{AstKind, ast::Comment};
use oxc_ast_visit::Visit;
use oxc_regular_expression::Options;
use oxc_semantic::{AstNode, Semantic, SymbolId};
use oxc_span::{GetSpan as _, Span};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, BindingState};
use ryo_language::walk::concepts::syntax_stream::schema::{
    CommentDemand, FactRequest, FactValue, FileFacts, RawComment, SyntaxItem, SyntaxItemKey,
    SyntaxValue,
};
use ryo_language::walk::concepts::syntax_stream::schema::{DiagnosticDemand, FileAnalysis};
use ryo_language::{ByteSpan, Count, Flag, Instruments, SyntaxProperty as Property};
use std::collections::{BTreeMap, BTreeSet};

/// Only requests surviving the engine guards reach this pass.
pub(in super::super) trait ContextServicePort {
    /// Complete every pending answer while the program is borrowed.
    fn resolve(&self, facts: &mut FileFacts, comments: CommentDemand) -> Result<(), WalkError>;
}

/// Integer range of a catalog cell.
type Magnitude = i64;
/// Borrowed fact spelling.
type Spelling = str;

/// Convert native coordinates without changing their origin.
fn bytes(span: Span) -> ByteSpan {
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

impl<I: Instruments, V, H> ContextServicePort for NativeReader<'_, '_, I, V, H> {
    fn resolve(&self, facts: &mut FileFacts, comments: CommentDemand) -> Result<(), WalkError> {
        let program = &self.parsed.program;
        let source = program.source_text;
        if comments == CommentDemand::Requested && !program.comments.is_empty() {
            self.instruments.measure_leaf(
                concat!(module_path!(), stringify!(.), stringify!(comments)).into(),
                || {
                    facts
                        .comments
                        .extend(program.comments.iter().map(|it| raw_comment(it, source)));
                },
            );
        }
        if facts.requests.is_empty() && facts.diagnose == DiagnosticDemand::FactsOnly {
            return Ok(());
        }

        let reads = facts.requests.as_mut_slice();
        let mut bindings = facts.diagnose == DiagnosticDemand::Include;
        let mut cfg = false;
        let mut reach = false;
        for read in reads.iter() {
            match read.property {
                Property::PatternStatus
                | Property::PatternFlags
                | Property::PatternCharacter
                | Property::PatternClass
                | Property::PatternReference
                | Property::PatternIssue
                | Property::PatternSequence
                | Property::StringEscaped
                | Property::StringDecoded => {}
                Property::FlowPath | Property::FlowReachable | Property::FlowImplicitReturn => {
                    cfg = true;
                    reach |= read.property == Property::FlowReachable;
                }
                Property::BindingId
                | Property::BindingKind
                | Property::BindingState
                | Property::BindingAccess
                | Property::BindingReads
                | Property::BindingDeclaration
                | Property::BindingValueReads
                | Property::BindingDepth
                | Property::BindingWrites
                | Property::BindingTarget
                | Property::ScopeId => bindings = true,
                Property::ExpressionKey
                | Property::ExpressionPure
                | Property::NumericRadix
                | Property::NumericValue
                | Property::NumericDigits
                | Property::NumericSuffix
                | Property::NumericFloat
                | Property::NumericWidth
                | Property::RangeStart
                | Property::NumericOrder
                | Property::RangeEnd
                | Property::NumericFractionLength
                | Property::NumericIntegerLength
                | Property::NumericFractionGroup
                | Property::NumericIntegerGroup
                | Property::NumericExact
                | Property::StaticName
                | Property::StringRaw
                | Property::DecorationTarget
                | Property::DecorationArguments
                | Property::DecorationItem => return Err(WalkError::Unsupported),
            }
        }

        if !bindings && !cfg {
            self.literals(reads);
            if reads
                .iter()
                .all(|read| !matches!(read.value, FactValue::Pending))
            {
                return Ok(());
            }
        }
        facts.analysis = if cfg {
            FileAnalysis::ControlFlow
        } else {
            FileAnalysis::Semantic
        };
        self.resolve_graph(
            facts.diagnose,
            &mut facts.diagnostics,
            &mut facts.flow,
            reads,
            if reach {
                GraphDemand::Reachability
            } else if cfg {
                GraphDemand::ControlFlow
            } else {
                GraphDemand::Bindings
            },
        )
    }
}

/// Keep the parser span, and exclude delimiters and the CR of a CRLF ending.
fn raw_comment(comment: &Comment, source: &Spelling) -> RawComment {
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
struct AccessCounts {
    /// Read references.
    reads: BTreeMap<SymbolId, Magnitude>,
    /// Write references.
    writes: BTreeMap<SymbolId, Magnitude>,
}

/// Match the extended spans used for typed and optional parameters in the grammar.
fn binding_span(semantic: &Semantic<'_>, node: &AstNode<'_>) -> Span {
    let mut span = node.span();
    if let AstKind::BindingIdentifier(_) = node.kind() {
        let parent = semantic.nodes().parent_kind(node.id());
        if let AstKind::VariableDeclarator(it) = parent
            && let Some(ty) = &it.type_annotation
        {
            span.end = ty.span.end;
        }
        if let AstKind::FormalParameter(it) = parent {
            if it.optional {
                span.end = if it.initializer.is_some() {
                    span.end + 1
                } else {
                    it.span.end
                };
            }
            if let Some(ty) = &it.type_annotation {
                span.end = ty.span.end;
            }
        }
    }
    span
}

/// Native nodes can revisit a span in any order. Borrow its contiguous run
/// directly from the engine's (span, property) ordering.
fn span_group_mut(reads: &mut [FactRequest], span: ByteSpan) -> &mut [FactRequest] {
    let first = reads.partition_point(|read| read.span < span);
    let (_, tail) = reads.split_at_mut(first);
    let length = tail.partition_point(|read| read.span == span);
    tail.split_at_mut(length).0
}

impl<I: Instruments, V, H> NativeReader<'_, '_, I, V, H> {
    /// Resolve literal requests without allocating a symbol or scope table.
    fn literals(&self, reads: &mut [FactRequest]) {
        let program = &self.parsed.program;
        let source = program.source_text;
        let mut collect = |kind: AstKind<'_>| {
            if !matches!(
                kind,
                AstKind::RegExpLiteral(_)
                    | AstKind::StringLiteral(_)
                    | AstKind::TemplateLiteral(_)
                    | AstKind::NumericLiteral(_)
                    | AstKind::BigIntLiteral(_)
                    | AstKind::BooleanLiteral(_)
                    | AstKind::NullLiteral(_)
            ) {
                return;
            }
            let span = kind.span();
            let group = span_group_mut(reads, bytes(span));
            if group.is_empty() {
                return;
            }

            if matches!(kind, AstKind::RegExpLiteral(_))
                && let Ok(input) = literal(source, span)
            {
                self.instruments.measure_leaf(
                    concat!(module_path!(), stringify!(.), stringify!(pattern)).into(),
                    || {
                        self.pattern(source, span, &input, group);
                    },
                );
            }
            for read in group.iter_mut() {
                if matches!(read.value, FactValue::Pending) {
                    let value = if read.property == Property::StringDecoded {
                        decoded(kind).map(text)
                    } else if read.property == Property::StringEscaped {
                        decoded(kind).map(|_| number(span.source_text(source).contains('\\')))
                    } else {
                        Err(FactMiss::Property)
                    };
                    read.value = FactValue::Ready(value.unwrap_or(SyntaxValue::Absent));
                }
            }
        };
        <Self as Visitors>::Literals::from(&mut collect).visit_program(program);
    }
    /// Join semantic nodes to the requested coordinates only.
    pub(super) fn fill(
        &self,
        semantic: &Semantic<'_>,
        live: &[Flag],
        reads: &mut [FactRequest],
    ) -> Vec<Count> {
        let mut entries = Vec::new();
        let mut counts = AccessCounts::default();
        for node in semantic.nodes().iter() {
            let span = bytes(binding_span(semantic, node));
            let group = span_group_mut(reads, span);
            if !group.is_empty() {
                if group.iter().any(|read| {
                    matches!(read.value, FactValue::Pending)
                        && matches!(
                            read.property,
                            Property::PatternFlags
                                | Property::PatternStatus
                                | Property::PatternIssue
                                | Property::PatternReference
                                | Property::PatternCharacter
                                | Property::PatternClass
                                | Property::PatternSequence
                        )
                }) && let Ok(BindingDestination { kind, .. }) = target(semantic, node.kind())
                    && let Ok(carrier) = carrier(semantic, kind)
                {
                    self.instruments.measure_leaf(
                        concat!(module_path!(), stringify!(.), stringify!(pattern)).into(),
                        || {
                            self.pattern(semantic.source_text(), node.span(), &carrier, group);
                        },
                    );
                }
                for read in group.iter_mut() {
                    if matches!(read.value, FactValue::Pending)
                        && let Ok(value) = answer(semantic, node, read.property, live, &mut counts)
                    {
                        if read.property == Property::FlowPath {
                            entries.push(semantic.nodes().cfg_id(node.id()).index().into());
                        }
                        read.value = FactValue::Ready(value);
                    }
                }
            }
        }
        for read in reads {
            if matches!(read.value, FactValue::Pending) {
                read.value = FactValue::Ready(SyntaxValue::Absent);
            }
        }
        entries
    }
}
/// A transparent parent and an identifier can have the same span.
fn answer(
    semantic: &Semantic<'_>,
    node: &AstNode<'_>,
    property: Property,
    live: &[Flag],
    counts: &mut AccessCounts,
) -> Result<SyntaxValue, FactMiss> {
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
                .ok_or(FactMiss::Property);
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
    if matches!(
        property,
        Property::FlowPath | Property::FlowReachable | Property::FlowImplicitReturn
    ) {
        return flow::answer(semantic, node, property, live);
    }
    binding(semantic, node, property, counts)
}

/// Read one declaration or use from the symbol table.
fn binding(
    semantic: &Semantic<'_>,
    node: &AstNode<'_>,
    property: Property,
    counts: &mut AccessCounts,
) -> Result<SyntaxValue, FactMiss> {
    let scopes = semantic.scoping();
    let (symbol, access) = if let AstKind::IdentifierReference(id) = node.kind() {
        let reference = scopes.get_reference(id.reference_id.get().ok_or(FactMiss::Binding)?);
        if property == Property::BindingState && reference.symbol_id().is_none() {
            return Ok(SyntaxValue::BindingState(
                if bindings::BUILTINS.contains(&id.name.as_str()) {
                    BindingState::Builtin
                } else {
                    BindingState::Unbound
                },
            ));
        }
        let access = match (reference.is_read(), reference.is_write()) {
            (true, true) => BindingAccess::ReadWrite,
            (false, true) => BindingAccess::Write,
            (true, false) => BindingAccess::Read,
            (false, false) => BindingAccess::Type,
        };
        (reference.symbol_id(), access)
    } else if let AstKind::BindingIdentifier(id) = node.kind() {
        (id.symbol_id.get(), BindingAccess::Declaration)
    } else {
        return Err(FactMiss::Binding);
    };
    if property == Property::BindingAccess {
        return Ok(SyntaxValue::BindingAccess(access));
    }
    let symbol = symbol.ok_or(FactMiss::Binding)?;
    Ok(match (property, scopes.symbol_flags(symbol)) {
        (Property::BindingDeclaration, _) => {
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
                                words::PRIMARY
                            } else {
                                words::ADDITIONAL
                            }
                            .into(),
                        ),
                    })
                    .collect(),
            )
        }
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
                (AstKind::ImportNamespaceSpecifier(_), _) => words::NAMESPACE,
                (AstKind::FormalParameter(_) | AstKind::FormalParameterRest(_), _) => {
                    words::PARAMETER
                }
                (_, flags) if flags.is_function() => words::FUNCTION,
                (AstKind::TSImportEqualsDeclaration(_), _) => words::IMPORT_EQUALS,
                (_, flags) if flags.is_import() => words::IMPORT,
                (_, flags) if flags.is_class() => words::CLASS,
                (_, flags) if flags.is_catch_variable() => words::CATCH,
                (_, flags) if flags.is_enum() => words::ENUM,
                (_, flags) if flags.is_interface() => words::INTERFACE,
                (_, flags) if flags.is_type() => bindings::TYPE,
                _ => words::VARIABLE,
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
        _ => return Err(FactMiss::Binding),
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
) -> Result<BindingDestination<'a>, FactMiss> {
    let scopes = semantic.scoping();
    let mut seen = BTreeSet::new();
    let mut depth = 0;
    while let AstKind::IdentifierReference(id) = kind {
        let Some(symbol) = scopes
            .get_reference(id.reference_id.get().ok_or(FactMiss::Binding)?)
            .symbol_id()
        else {
            break;
        };
        if !seen.insert(symbol)
            || !scopes.symbol_redeclarations(symbol).is_empty()
            || scopes.symbol_is_mutated(symbol)
        {
            return Err(FactMiss::Binding);
        }
        let AstKind::VariableDeclarator(decl) = semantic.symbol_declaration(symbol).kind() else {
            return Err(FactMiss::Binding);
        };
        if !matches!(decl.id, BindingPattern::BindingIdentifier(_)) {
            return Err(FactMiss::Binding);
        }
        let init = decl.init.as_ref().ok_or(FactMiss::Binding)?;
        if decl.span.end != init.span().end {
            return Err(FactMiss::Binding);
        }
        kind = AstKind::from_expression(init);
        depth += 1;
    }
    Ok(BindingDestination { kind, depth })
}

/// Static string content after language escape processing.
fn decoded(kind: AstKind<'_>) -> Result<&Spelling, FactMiss> {
    if let AstKind::StringLiteral(it) = kind {
        return Ok(it.value.as_str());
    }
    let AstKind::TemplateLiteral(it) = kind else {
        return Err(FactMiss::Dynamic);
    };
    if !it.is_no_substitution_template() {
        return Err(FactMiss::Dynamic);
    }
    let cooked = it
        .quasis
        .first()
        .and_then(|quasi| quasi.value.cooked.as_ref())
        .ok_or(FactMiss::Dynamic)?;
    Ok(cooked.as_str())
}

/// Identify native carriers before allocating any parser storage.
fn carrier<'a>(semantic: &Semantic<'a>, kind: AstKind<'a>) -> Result<PatternInput<'a>, FactMiss> {
    let source = semantic.source_text();
    if let AstKind::RegExpLiteral(it) = kind {
        return literal(source, it.span);
    }
    let (callee, args) = if let AstKind::CallExpression(it) = kind {
        (&it.callee, &it.arguments)
    } else if let AstKind::NewExpression(it) = kind {
        (&it.callee, &it.arguments)
    } else {
        return Err(FactMiss::Pattern);
    };
    if !matches!(callee,Expression::Identifier(id) if id.name==REGEXP_CONSTRUCTOR)
        && !callee.as_member_expression().is_some_and(|member|member.static_property_name()==Some(REGEXP_CONSTRUCTOR)&&matches!(member.object(),Expression::Identifier(id) if matches!(id.name.as_str(),words::GLOBAL_THIS|words::GLOBAL|words::WINDOW))) {
        return Err(FactMiss::Pattern);
    }
    let resolve = |arg: &'a Argument<'a>| {
        target(
            semantic,
            AstKind::from_expression(arg.as_expression().ok_or(FactMiss::Pattern)?),
        )
        .map(|destination| destination.kind)
    };
    let body = args.first().and_then(|arg| match resolve(arg) {
        Ok(it) if decoded(it).is_ok() => Some(it),
        _ => None,
    });
    let flags = if let Some(arg) = args.get(1) {
        Some(resolve(arg)?)
    } else {
        None
    };
    Ok(PatternInput {
        body: body.map_or(words::EMPTY_PATTERN, |it| it.span().source_text(source)),
        flags: if let Some(it) = flags {
            decoded(it)?
        } else {
            EMPTY
        },
        carrier: flags.map_or(PatternCarrier::Constructor, |it| {
            PatternCarrier::WithFlags(it.span().source_text(source))
        }),
        body_kind: if body.is_some() || args.is_empty() {
            PatternBody::Static
        } else {
            PatternBody::Dynamic
        },
        options: Options {
            pattern_span_offset: body.map_or(0, |it| it.span().start),
            flags_span_offset: flags.map_or(0, |it| it.span().start),
        },
    })
}

/// Expose initializer coordinates separately from alias depth and cooked text.
fn destination(kind: AstKind<'_>, depth: Magnitude) -> Result<SyntaxValue, FactMiss> {
    if depth == 0 {
        return Err(FactMiss::Binding);
    }
    if let AstKind::IdentifierReference(id) = kind {
        return Ok(text(id.name.as_str()));
    }
    if let AstKind::NewExpression(call) = kind {
        let Expression::Identifier(name) = &call.callee else {
            return Err(FactMiss::Binding);
        };
        return Ok(SyntaxValue::Text(format!("new {}", name.name)));
    }
    let key = if matches!(kind, AstKind::StringLiteral(_)) {
        words::STRING_TARGET
    } else if matches!(kind, AstKind::TemplateLiteral(_)) {
        words::TEMPLATE_TARGET
    } else {
        return Err(FactMiss::Binding);
    };
    Ok(SyntaxValue::Items(Box::new([SyntaxItem {
        span: bytes(kind.span()),
        key: SyntaxItemKey::Text(key.into()),
    }])))
}
/// Borrow the body and flags of a regex literal.
fn literal(source: &Spelling, span: Span) -> Result<PatternInput<'_>, FactMiss> {
    let (body, flags) = span
        .source_text(source)
        .strip_prefix('/')
        .ok_or(FactMiss::Pattern)?
        .rsplit_once('/')
        .ok_or(FactMiss::Pattern)?;
    let Ok(size) = u32::try_from(flags.len()) else {
        return Err(FactMiss::Pattern);
    };
    Ok(PatternInput {
        body,
        flags,
        carrier: PatternCarrier::Literal,
        body_kind: PatternBody::Static,
        options: Options {
            pattern_span_offset: span.start + 1,
            flags_span_offset: span.end - size,
        },
    })
}

impl<'ast, F: FnMut(AstKind<'ast>)> Visit<'ast> for LiteralReader<'_, F> {
    fn enter_node(&mut self, kind: AstKind<'ast>) {
        (self.0)(kind);
    }
}
