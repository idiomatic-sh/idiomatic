//! Answer deduplicated file-relative reads after the last grammar event.
use super::super::constants as words;
use super::NativeReader;

use super::{Leaves, Visitors};
use crate::domain::bindings::constants as bindings;
use crate::domain::patterns::constants::{MALFORMED, PARSED};
use oxc_allocator::Allocator;
use oxc_ast::{AstKind, ast::Comment};
use oxc_cfg::{EdgeType, EvalConstConditionResult, InstructionKind, graph::visit::EdgeRef as _};
use oxc_regular_expression::{
    LiteralParser, Options,
    visit::{RegExpAstKind, Visit},
};
use oxc_semantic::{AstNode, Semantic, SemanticBuilder, SymbolId};
use oxc_span::{GetSpan as _, Span};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    CommentDemand, FactRequest, FactValue, FileFacts, RawComment, SyntaxItem, SyntaxValue,
};
use ryo_language::{ByteSpan, Flag, Instruments, SyntaxProperty as Property};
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
/// Subscription to graph reachability.
type Requested = bool;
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
        if comments == CommentDemand::Requested {
            self.instruments.measure_leaf(
                concat!(module_path!(), stringify!(.comments)).into(),
                || {
                    facts
                        .comments
                        .extend(program.comments.iter().map(|it| raw_comment(it, source)));
                },
            );
        }
        if facts.requests.is_empty() {
            return Ok(());
        }
        let mut patterns = BTreeMap::<ByteSpan, Vec<&mut FactRequest>>::new();
        let mut reads = BTreeMap::<ByteSpan, Vec<&mut FactRequest>>::new();
        let mut cfg = false;
        let mut reach = false;
        for read in &mut facts.requests {
            match read.property {
                Property::PatternStatus
                | Property::PatternFlags
                | Property::PatternCharacter
                | Property::PatternClass => {
                    patterns.entry(read.span).or_default().push(read);
                    continue;
                }
                Property::FlowReachable | Property::FlowImplicitReturn | Property::FlowExit => {
                    cfg = true;
                    reach |= read.property == Property::FlowReachable;
                }
                Property::BindingId
                | Property::BindingKind
                | Property::BindingState
                | Property::BindingAccess
                | Property::BindingReads
                | Property::BindingWrites
                | Property::ScopeId => {}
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
                | Property::StringDecoded
                | Property::StringRaw
                | Property::StringEscaped
                | Property::DecorationTarget
                | Property::DecorationArguments
                | Property::DecorationItem => return Err(WalkError::Unsupported),
            }
            reads.entry(read.span).or_default().push(read);
        }
        for (span, group) in patterns {
            let spelling = source
                .get(
                    usize::try_from(u32::from(span.start)).map_err(|_error| WalkError::Library)?
                        ..usize::try_from(u32::from(span.end))
                            .map_err(|_error| WalkError::Library)?,
                )
                .ok_or(WalkError::Library)?;
            self.instruments.measure_leaf(
                concat!(module_path!(), stringify!(.), stringify!(pattern)).into(),
                || Self::pattern(self.arena, spelling, group),
            )?;
        }
        if reads.is_empty() {
            return Ok(());
        }
        let mark = self
            .instruments
            .enter(concat!(module_path!(), stringify!(.), stringify!(semantic)).into());
        let graph = cfg.then(|| {
            self.instruments
                .enter(concat!(module_path!(), stringify!(.), stringify!(cfg)).into())
        });
        let semantic = SemanticBuilder::new()
            .with_build_nodes(true)
            .with_cfg(cfg)
            .build(program)
            .semantic;
        if let Some(graph) = graph {
            self.instruments.leave(graph, &[]);
        }
        self.instruments.leave(mark, &[]);
        let live = reachable_blocks(&semantic, reach)?;
        fill(&semantic, &live, reads);
        Ok(())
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

/// Trace only requested reachability, including non-breaking loops.
fn reachable_blocks(semantic: &Semantic<'_>, reach: Requested) -> Result<Vec<Flag>, WalkError> {
    if !reach {
        return Ok(Vec::new());
    }
    let cfg = semantic.cfg().ok_or(WalkError::Library)?;
    let graph = cfg.graph();
    let nodes = semantic.nodes();
    let mut pending = vec![nodes.cfg_id(nodes.program().node_id.get())];
    let mut reached = vec![Flag::Lowered; graph.node_count()];
    let mut always_taken = BTreeSet::new();
    for block in graph.node_indices() {
        if let Some((_, end)) = cfg.is_infinite_loop_start(block, |instruction| {
            match (instruction.kind, instruction.node_id) {
                (InstructionKind::Condition, Some(id)) => {
                    if let AstKind::BooleanLiteral(it) = nodes.kind(id) {
                        EvalConstConditionResult::Eval(it.value)
                    } else {
                        EvalConstConditionResult::Fail
                    }
                }
                _ => EvalConstConditionResult::NotFound,
            }
        }) {
            let _inserted = always_taken.insert(end);
        }
        // Function bodies have independent entries, even after a terminating statement.
        pending.extend(
            graph
                .edges(block)
                .filter(|edge| matches!(edge.weight(), EdgeType::NewFunction))
                .map(|edge| edge.target()),
        );
    }
    while let Some(block) = pending.pop() {
        let flag = reached.get_mut(block.index()).ok_or(WalkError::Library)?;
        if *flag == Flag::Raised || cfg.basic_block(block).is_unreachable() {
            continue;
        }
        *flag = Flag::Raised;
        for edge in graph.edges(block) {
            // Exclude only the false branch. A break has its own jump to the successor.
            if matches!(edge.weight(), EdgeType::Unreachable)
                || (matches!(edge.weight(), EdgeType::Normal) && always_taken.contains(&block))
            {
                continue;
            }
            pending.push(edge.target());
        }
    }
    Ok(reached)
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

/// Join semantic nodes to the requested coordinates only.
fn fill(
    semantic: &Semantic<'_>,
    live: &[Flag],
    mut reads: BTreeMap<ByteSpan, Vec<&mut FactRequest>>,
) {
    let mut counts = AccessCounts::default();
    for node in semantic.nodes().iter() {
        let span = bytes(binding_span(semantic, node));
        if let Some(group) = reads.get_mut(&span) {
            for read in group {
                if matches!(read.value, FactValue::Pending)
                    && let Some(value) = answer(semantic, node, read.property, live, &mut counts)
                {
                    read.value = FactValue::Ready(value);
                }
            }
        }
    }
    for read in reads.into_values().flatten() {
        if matches!(read.value, FactValue::Pending) {
            read.value = FactValue::Ready(SyntaxValue::Absent);
        }
    }
}

/// A transparent parent and an identifier can have the same span.
fn answer(
    semantic: &Semantic<'_>,
    node: &AstNode<'_>,
    property: Property,
    live: &[Flag],
    counts: &mut AccessCounts,
) -> Option<SyntaxValue> {
    if property == Property::ScopeId {
        return Some(number(node.scope_id().raw().get()));
    }
    if matches!(
        property,
        Property::FlowReachable | Property::FlowImplicitReturn | Property::FlowExit
    ) {
        let block = semantic.nodes().cfg_id(node.id());
        if property == Property::FlowReachable {
            return Some(number(*live.get(block.index())? == Flag::Raised));
        }
        let instructions = semantic.cfg()?.basic_block(block).instructions();
        if property == Property::FlowImplicitReturn {
            return Some(number(
                instructions
                    .iter()
                    .any(|it| matches!(it.kind, InstructionKind::ImplicitReturn)),
            ));
        }
        let exit = instructions.iter().rev().find_map(|it| match it.kind {
            InstructionKind::ImplicitReturn => Some(words::IMPLICIT_RETURN),
            InstructionKind::Return(_) => Some(words::RETURN),
            InstructionKind::Throw => Some(words::THROW),
            InstructionKind::Break(_) => Some(words::BREAK),
            InstructionKind::Continue(_) => Some(words::CONTINUE),
            InstructionKind::Unreachable => Some(words::UNREACHABLE),
            InstructionKind::Statement
            | InstructionKind::Condition
            | InstructionKind::Iteration(_) => None,
        });
        return Some(text(exit.unwrap_or(words::FALLTHROUGH)));
    }
    let scopes = semantic.scoping();
    let (symbol, access) = if let AstKind::IdentifierReference(id) = node.kind() {
        let reference = scopes.get_reference(id.reference_id.get()?);
        if property == Property::BindingState && reference.symbol_id().is_none() {
            return Some(text(if bindings::BUILTINS.contains(&id.name.as_str()) {
                bindings::BUILTIN
            } else {
                bindings::UNBOUND
            }));
        }
        let access = match (reference.is_read(), reference.is_write()) {
            (true, true) => bindings::READ_WRITE,
            (false, true) => bindings::WRITE,
            (true, false) => words::READ,
            (false, false) => bindings::TYPE,
        };
        (reference.symbol_id(), access)
    } else if let AstKind::BindingIdentifier(id) = node.kind() {
        (id.symbol_id.get(), words::DECLARATION)
    } else {
        return None;
    };
    if property == Property::BindingAccess {
        return Some(text(access));
    }
    let symbol = symbol?;
    Some(match (property, scopes.symbol_flags(symbol)) {
        (Property::BindingId, _) => number(scopes.symbol_span(symbol).start),
        (Property::BindingKind, flags) => {
            text(match (semantic.symbol_declaration(symbol).kind(), flags) {
                (AstKind::VariableDeclarator(it), _) => it.kind.as_str(),
                (AstKind::FormalParameter(_) | AstKind::FormalParameterRest(_), _) => {
                    words::PARAMETER
                }
                (_, flags) if flags.is_function() => words::FUNCTION,
                (_, flags) if flags.is_import() => words::IMPORT,
                (_, flags) if flags.is_class() => words::CLASS,
                (_, flags) if flags.is_catch_variable() => words::CATCH,
                (_, flags) if flags.is_enum() => words::ENUM,
                (_, flags) if flags.is_interface() => words::INTERFACE,
                (_, flags) if flags.is_type() => bindings::TYPE,
                _ => words::VARIABLE,
            })
        }
        (Property::BindingState, _) => text(if scopes.symbol_redeclarations(symbol).is_empty() {
            bindings::UNIQUE_DECLARATION
        } else {
            bindings::ALTERNATIVE_DECLARATIONS
        }),
        (Property::BindingReads, _) => number(*counts.reads.entry(symbol).or_insert_with(|| {
            scopes
                .get_resolved_references(symbol)
                .map(|reference| i64::from(reference.is_read()))
                .sum()
        })),
        (Property::BindingWrites, _) => number(*counts.writes.entry(symbol).or_insert_with(|| {
            scopes
                .get_resolved_references(symbol)
                .map(|reference| i64::from(reference.is_write()))
                .sum()
        })),
        _ => return None,
    })
}

impl<'a> Visit<'a> for Leaves<'_> {
    fn enter_node(&mut self, kind: RegExpAstKind<'a>) {
        let span = kind.span();
        if let RegExpAstKind::Character(it) = kind
            && let Some(items) = &mut self.characters
        {
            let key = char::from_u32(it.value)
                .map_or_else(|| format!("\\u{:04X}", it.value), |ch| ch.to_string());
            items.push(SyntaxItem {
                span: bytes(span),
                key: key.into(),
            });
        }
        if let RegExpAstKind::CharacterClass(_) = kind
            && let Some(items) = &mut self.classes
        {
            items.push(SyntaxItem {
                span: bytes(span),
                key: span.source_text(self.source).into(),
            });
        }
    }
}

impl<'a> From<(&'a Spelling, Requested, Requested)> for Leaves<'a> {
    fn from((source, characters, classes): (&'a Spelling, Requested, Requested)) -> Self {
        Self {
            source,
            characters: characters.then(Vec::new),
            classes: classes.then(Vec::new),
        }
    }
}
impl<I, V, H> NativeReader<'_, '_, I, V, H> {
    /// Parse each requested carrier once even if several arms read its leaves.
    fn pattern(
        arena: &Allocator,
        source: &Spelling,
        group: Vec<&mut FactRequest>,
    ) -> Result<(), WalkError> {
        let Some((body, flags)) = source
            .strip_prefix('/')
            .and_then(|rest| rest.rsplit_once('/'))
        else {
            for read in group {
                read.value = FactValue::Ready(SyntaxValue::Absent);
            }
            return Ok(());
        };
        let wants = |property| group.iter().any(|read| read.property == property);
        let mut leaves = <Self as Visitors>::Pattern::from((
            source,
            wants(Property::PatternCharacter),
            wants(Property::PatternClass),
        ));
        let parsed = LiteralParser::new(
            arena,
            body,
            Some(flags),
            Options {
                pattern_span_offset: 1,
                flags_span_offset: u32::try_from(body.len())
                    .map_err(|_error| WalkError::Library)?
                    + 2,
            },
        )
        .parse();
        if let Ok(pattern) = &parsed
            && (leaves.characters.is_some() || leaves.classes.is_some())
        {
            leaves.visit_pattern(pattern);
        }
        for read in group {
            read.value = FactValue::Ready(match (read.property, parsed.is_ok()) {
                (Property::PatternStatus, valid) => text(if valid { PARSED } else { MALFORMED }),
                (Property::PatternFlags, _) => text(flags),
                (Property::PatternCharacter, _) => {
                    SyntaxValue::Items(leaves.characters.take().ok_or(WalkError::Library)?.into())
                }
                (Property::PatternClass, _) => {
                    SyntaxValue::Items(leaves.classes.take().ok_or(WalkError::Library)?.into())
                }
                _ => return Err(WalkError::Unsupported),
            });
        }
        Ok(())
    }
}
