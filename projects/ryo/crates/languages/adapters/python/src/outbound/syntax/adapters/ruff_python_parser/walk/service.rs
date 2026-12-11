//! Walk native source into the engine's node table: parse it, run the walker over its tree, report what the library and the
//! language said of the file, and lend the walked tree while the parse lives.
use super::super::constants::{INVALID_UTF8, NOT_UTF8, PARSER_ERROR, UNSUPPORTED_SYNTAX};
use super::super::declaration::service::semantic_syntax_errors;
use super::super::embedded::service::{
    embedded, embedded_with_hosts, plan_deferred_embeds, write_deferred_embeds,
};
use super::super::future::service::module_future_annotations;
use super::super::lexical::service::{complete, offset, readable};
use super::super::options::service::options;
use super::super::types::{ByteIndex, Depth, FutureAnnotations, Readable, TokenIndex, Walker};
use crate::domain::model::types::BindingAnnotationTiming;
use crate::domain::node::types::{WalkBuffers, Walked, WalkedTree, Wholeness};
use crate::outbound::syntax::types::{
    PythonSourceKind, ReportedSyntax, SyntaxRetention, SyntaxSource,
};
use crate::settings::parser_settings::value::PythonParserSettings;
use ruff_python_ast::Mod;
use ruff_python_ast::visitor::source_order::SourceOrderVisitor as _;
use ruff_python_parser::parse_unchecked;
use ruff_text_size::TextRange;
use ryo_language::{
    ByteSlice, Count, DiagnosticMetadata, DiagnosticPhase, FieldRequest, FileTreeWriter, NameText,
    Offset, Position, SyntaxAcceptance, SyntaxCompleteness, TreeImpact, TreeWrite as _,
};
use std::borrow::Cow;

/// One thing said of the file, recorded in the table.
fn report(
    builder: &mut FileTreeWriter<'_>,
    metadata: DiagnosticMetadata,
    said: NameText<'_>,
    at: TextRange,
) {
    builder.diagnose_with_metadata(
        Offset::from(at.start().to_u32()),
        Offset::from(at.end().to_u32()),
        said,
        metadata,
    );
}

/// Reports each interval of bytes that is not UTF-8, where the parser received replacement text; answers how many there are.
fn report_invalid_utf8(builder: &mut FileTreeWriter<'_>, source: ByteSlice<'_>) -> Count {
    let mut at = 0_usize;
    let mut found = 0_usize;
    for chunk in <&[u8]>::from(source).utf8_chunks() {
        at += chunk.valid().len();
        let bad = chunk.invalid().len();
        if bad > 0 {
            found = found.saturating_add(1_usize);
            builder.diagnose_with_metadata(
                offset(ByteIndex(at)),
                offset(ByteIndex(at + bad)),
                NameText::from(NOT_UTF8),
                DiagnosticMetadata {
                    phase: DiagnosticPhase::Parse,
                    impact: TreeImpact::Incomplete,
                    code: INVALID_UTF8,
                },
            );
        }
        at += bad;
    }
    Count::from(found)
}

/// The impact of a refusal of the parser's: the tokens are whole when the lexer read every one.
const fn parse_impact(lexical: SyntaxCompleteness) -> TreeImpact {
    match lexical {
        SyntaxCompleteness::Complete => TreeImpact::LexicallyComplete,
        SyntaxCompleteness::Incomplete => TreeImpact::Incomplete,
    }
}

/// Maximum per-node scratch vector capacity retained across files in `WalkBuffers` during
/// syntax-only walks (~64 KB per column) so giant files release temporary buffers before
/// `FileTree` finalization.
const RETAINED_WALK_NODE_CAP: usize = 16_384;

/// Immutable per-file inputs passed into `visit_parsed`.
pub(crate) struct WalkInput<'a> {
    /// Parser target settings.
    pub(crate) settings: PythonParserSettings,
    /// Raw source bytes.
    pub(crate) text: SyntaxSource<'a>,
    /// Python vs stub source kind.
    pub(crate) source_kind: PythonSourceKind,
    /// Diagnostic reporting level.
    pub(crate) reported: ReportedSyntax,
    /// Whether the caller requested grammar field codes on emitted tree elements.
    pub(crate) emit_fields: FieldRequest,
    /// Whether the caller needs the typed Ruff AST kept alive through `Walked::Whole`.
    pub(crate) retention: SyntaxRetention,
}

/// Result of a syntax-only main-module pass when all string annotations can be embedded after the
/// module AST is dropped.
struct DeferredPass {
    /// Planned simple string-annotation embeds to execute after dropping `Parsed<Mod>`.
    deferred: Vec<super::super::types::DeferredEmbed>,
    /// Computed syntax and lexical completeness.
    completeness: Wholeness,
    /// Module annotation timing.
    annotations: BindingAnnotationTiming,
    /// Module bare-declaration binding rule.
    declarations: crate::domain::model::types::AnnotatedDeclarations,
    /// Returned reusable walk buffers with oversized columns bounded.
    buffers: WalkBuffers,
}

/// Outcome of `visit_parsed_deferred`: either the caller's `Walked::Whole` was already invoked
/// (fallback or `KeepAst`), or the module AST can be dropped before executing `DeferredPass`.
enum PassOutcome {
    /// `Walked::Whole` has already run; return these reusable buffers.
    Finished(WalkBuffers),
    /// Drop the module AST, then run deferred embeds and invoke `Walked::Whole`.
    Deferred(DeferredPass),
}

/// Walks `input.text` into `builder`'s table, reports what was said of it in the order the language's reader reports it (bytes that are
/// no text, the library's errors, the language's own validation when `input.reported` asks for every report, then what `CPython`
/// refuses), embeds the expressions of the strings `read` says are type expressions, and hands `read` the walked tree while the parses
/// live (or drops the module AST before finalization when `input.retention` is `DropAstBeforeFinish`).
pub(crate) fn walked<F>(
    input: &WalkInput<'_>,
    builder: &mut FileTreeWriter<'_>,
    buffers: WalkBuffers,
    read: &mut F,
) -> WalkBuffers
where
    F: FnMut(Walked<'_, '_, '_>, &mut Vec<Position>),
{
    let Readable(source) = readable(input.text);
    let decoded = super::super::types::DecodedSource(source);
    let outcome = {
        let parsed = parse_unchecked(&decoded.0, options(input.source_kind, input.settings));
        visit_parsed_with_retention(input, builder, buffers, read, &decoded, &parsed)
    };
    match outcome {
        PassOutcome::Finished(returned) => returned,
        PassOutcome::Deferred(mut pass) => {
            if !pass.deferred.is_empty() {
                write_deferred_embeds(
                    builder,
                    NameText::from(decoded.0.as_ref()),
                    &pass.deferred,
                    &mut pass.buffers.open_ends,
                    input.emit_fields,
                );
            }
            drop(pass.deferred);
            let mut walked_tree = WalkedTree {
                nodes: Vec::new(),
                parents: Vec::new(),
                ends: Vec::new(),
                annotations: pass.annotations,
                declarations: pass.declarations,
                strings: Vec::new(),
                imports: Vec::new(),
                segments: Vec::new(),
                text: NameText::from(decoded.0.as_ref()),
                completeness: pass.completeness,
            };
            read(
                Walked::Whole(builder, &mut walked_tree),
                &mut pass.buffers.hosts,
            );
            pass.buffers
        }
    }
}

/// Emits parser, unsupported-syntax, semantic, and walker-refusal diagnostics into `builder`.
fn emit_diagnostics(
    input: &WalkInput<'_>,
    builder: &mut FileTreeWriter<'_>,
    parsed: &ruff_python_parser::Parsed<Mod>,
    future_annotations: FutureAnnotations,
    future_errors: Vec<super::super::types::SemanticSyntaxDiagnostic>,
    refused: &[super::super::types::ParserRefusal],
    lexical: SyntaxCompleteness,
) {
    let WalkInput {
        settings,
        source_kind,
        reported,
        ..
    } = *input;
    for error in parsed.errors() {
        let message = error.error.to_string();
        report(
            builder,
            DiagnosticMetadata {
                phase: DiagnosticPhase::Parse,
                impact: parse_impact(lexical),
                code: PARSER_ERROR,
            },
            NameText::from(message.as_str()),
            error.location,
        );
    }
    if reported == ReportedSyntax::Every {
        for error in parsed.unsupported_syntax_errors() {
            let message = error.to_string();
            report(
                builder,
                DiagnosticMetadata {
                    phase: DiagnosticPhase::Validation,
                    impact: TreeImpact::Preserved,
                    code: UNSUPPORTED_SYNTAX,
                },
                NameText::from(message.as_str()),
                error.range,
            );
        }
        let mut semantic = if parsed.errors().is_empty() {
            semantic_syntax_errors(
                parsed.syntax(),
                options(source_kind, settings).target_version(),
                future_annotations,
            )
        } else {
            Vec::new()
        };
        semantic.extend(future_errors);
        for error in semantic {
            report(
                builder,
                DiagnosticMetadata {
                    phase: error.phase,
                    impact: error.impact,
                    code: error.code,
                },
                NameText::from(error.message.0.as_str()),
                error.range,
            );
        }
    }
    for refusal in refused {
        let whole = refusal.metadata.impact == TreeImpact::Preserved;
        if whole && reported != ReportedSyntax::Every {
            continue;
        }
        let metadata = if refusal.metadata.impact == TreeImpact::Incomplete
            && refusal.metadata.phase == DiagnosticPhase::Parse
        {
            DiagnosticMetadata {
                phase: refusal.metadata.phase,
                impact: parse_impact(lexical),
                code: refusal.metadata.code,
            }
        } else {
            refusal.metadata
        };
        report(
            builder,
            metadata,
            NameText::from(refusal.said.0.as_str()),
            refusal.at,
        );
    }
}

/// Walker and carried scratch buffers returned from `module_walker`.
struct ModuleWalkSetup<'b, 'w, 't> {
    /// Configured AST walker for the module.
    walker: Walker<'b, 'w, 't>,
    /// Reusable embedded-site scratch buffer.
    segments: Vec<crate::domain::model_lexical::types::EmbeddedSite>,
    /// Reusable host-position scratch buffer.
    hosts: Vec<Position>,
}

/// Builds a `Walker` for the top-level module of `parsed`, reusing the capacities in `buffers`.
fn module_walker<'b, 'w, 't>(
    builder: &'b mut FileTreeWriter<'w>,
    parsed: &'t ruff_python_parser::Parsed<Mod>,
    input: &WalkInput<'_>,
    future_annotations: FutureAnnotations,
    mut buffers: WalkBuffers,
) -> ModuleWalkSetup<'b, 'w, 't> {
    buffers.parents.clear();
    buffers.ends.clear();
    buffers.strings.clear();
    buffers.imports.clear();
    buffers.segments.clear();
    buffers.open_ends.clear();
    buffers.hosts.clear();
    let initial_nodes = (parsed.tokens().len() * 3_usize / 4_usize).saturating_add(16_usize);
    let fields_capacity = if input.emit_fields == FieldRequest::Wanted {
        64_usize
    } else {
        0_usize
    };
    let walker = Walker {
        builder,
        tokens: parsed.tokens(),
        next: TokenIndex(0),
        written: Offset::from(0),
        ends: buffers.open_ends,
        strings: Vec::new(),
        parsed_tokens: parsed.tokens(),
        refused: Vec::new(),
        future_annotations,
        annotations_deferred: super::super::future::service::annotations_deferred(
            future_annotations,
            input.source_kind,
        ),
        declarations: super::super::future::service::annotated_declarations(input.source_kind),
        length: offset(ByteIndex(input.text.0.len())),
        nodes: Vec::with_capacity(initial_nodes),
        parents: buffers.parents,
        subtree_ends: buffers.ends,
        open: Vec::with_capacity(32),
        fields: Vec::with_capacity(fields_capacity),
        origin: Offset::from(0),
        host: None,
        annotating: Depth(0),
        literals: buffers.strings,
        imports: buffers.imports,
        emit_fields: input.emit_fields,
    };
    ModuleWalkSetup {
        walker,
        segments: buffers.segments,
        hosts: buffers.hosts,
    }
}

/// Computes syntax and lexical completeness after walking `parsed`.
fn wholeness_of(
    parsed: &ruff_python_parser::Parsed<Mod>,
    text: ByteSlice<'_>,
    utf8: ryo_language::Flag,
    refused: &[super::super::types::ParserRefusal],
    unreadable: Count,
) -> Wholeness {
    let has_impacting_refusal = refused
        .iter()
        .any(|refusal| refusal.metadata.impact != TreeImpact::Preserved);
    let lexical = if !parsed.errors().is_empty() || has_impacting_refusal {
        if utf8 == ryo_language::Flag::Raised && complete(parsed, text).0 {
            SyntaxCompleteness::Complete
        } else {
            SyntaxCompleteness::Incomplete
        }
    } else if usize::from(unreadable) > 0 {
        SyntaxCompleteness::Incomplete
    } else {
        SyntaxCompleteness::Complete
    };
    let syntax =
        if parsed.errors().is_empty() && !has_impacting_refusal && usize::from(unreadable) == 0 {
            SyntaxCompleteness::Complete
        } else {
            SyntaxCompleteness::Incomplete
        };
    Wholeness { syntax, lexical }
}

/// Bounds a reusable position buffer to `RETAINED_WALK_NODE_CAP` so giant files release temporary
/// columns before `FileTree` finalization.
fn bound_positions(mut buf: Vec<Position>) -> Vec<Position> {
    if buf.capacity() > RETAINED_WALK_NODE_CAP {
        Vec::new()
    } else {
        buf.clear();
        buf
    }
}

/// Packages planned deferred embeds with bounded reusable buffers for execution after dropping the
/// module AST.
fn build_deferred_pass(
    mut tree: WalkedTree<'_>,
    deferred: Vec<super::super::types::DeferredEmbed>,
    open_ends: Vec<Offset>,
    hosts: Vec<Position>,
) -> DeferredPass {
    let returned_buffers = WalkBuffers {
        parents: bound_positions(tree.parents),
        ends: bound_positions(tree.ends),
        strings: if tree.strings.capacity() > RETAINED_WALK_NODE_CAP {
            Vec::new()
        } else {
            tree.strings.clear();
            tree.strings
        },
        imports: bound_positions(tree.imports),
        segments: tree.segments,
        open_ends,
        hosts: bound_positions(hosts),
    };
    DeferredPass {
        deferred,
        completeness: tree.completeness,
        annotations: tree.annotations,
        declarations: tree.declarations,
        buffers: returned_buffers,
    }
}

/// Finishes a syntax-only or full-AST walk after main-module traversal and diagnostics.
fn finish_walked_tree<F>(
    input: &WalkInput<'_>,
    walked_builder: &mut FileTreeWriter<'_>,
    tree: WalkedTree<'_>,
    open_ends: Vec<Offset>,
    mut hosts: Vec<Position>,
    read: &mut F,
) -> PassOutcome
where
    F: FnMut(Walked<'_, '_, '_>, &mut Vec<Position>),
{
    if input.retention == SyntaxRetention::DropAstBeforeFinish {
        hosts.clear();
        read(Walked::Strings(&tree), &mut hosts);
        if let Some(deferred) = plan_deferred_embeds(&tree, &hosts) {
            return PassOutcome::Deferred(build_deferred_pass(tree, deferred, open_ends, hosts));
        }
        return PassOutcome::Finished(embedded_with_hosts(
            walked_builder,
            tree,
            open_ends,
            hosts,
            Vec::new(),
            input.emit_fields,
            read,
        ));
    }
    PassOutcome::Finished(embedded(
        walked_builder,
        tree,
        open_ends,
        hosts,
        Vec::new(),
        input.emit_fields,
        read,
    ))
}

/// Walk an already parsed module, optionally deferring simple string-annotation embeds and
/// `Walked::Whole` until after the caller drops `parsed`.
fn visit_parsed_with_retention<F>(
    input: &WalkInput<'_>,
    builder: &mut FileTreeWriter<'_>,
    buffers: WalkBuffers,
    read: &mut F,
    source: &super::super::types::DecodedSource<'_>,
    parsed: &ruff_python_parser::Parsed<Mod>,
) -> PassOutcome
where
    F: FnMut(Walked<'_, '_, '_>, &mut Vec<Position>),
{
    let source = &source.0;
    let WalkInput {
        text, source_kind, ..
    } = *input;
    let utf8 = matches!(source, Cow::Borrowed(_));
    builder.set_syntax_acceptance(if utf8 && parsed.errors().is_empty() {
        SyntaxAcceptance::Accepted
    } else {
        SyntaxAcceptance::Rejected
    });
    let mut future_errors = Vec::new();
    let future_annotations = if parsed.errors().is_empty()
        && let Mod::Module(module) = parsed.syntax()
    {
        module_future_annotations(module, &mut future_errors)
    } else {
        FutureAnnotations(false)
    };
    let ModuleWalkSetup {
        mut walker,
        segments,
        hosts,
    } = module_walker(builder, parsed, input, future_annotations, buffers);
    walker.visit_mod(parsed.syntax());
    let Walker {
        builder: walked_builder,
        ends: open_ends,
        nodes,
        parents,
        subtree_ends,
        refused,
        literals,
        imports,
        ..
    } = walker;
    let unreadable = if source.len() == text.0.len() && !utf8 {
        report_invalid_utf8(walked_builder, ByteSlice::from(text.0))
    } else {
        Count::from(0_usize)
    };
    let utf8_flag = if utf8 {
        ryo_language::Flag::Raised
    } else {
        ryo_language::Flag::Lowered
    };
    let completeness = wholeness_of(
        parsed,
        ByteSlice::from(text.0),
        utf8_flag,
        &refused,
        unreadable,
    );
    emit_diagnostics(
        input,
        walked_builder,
        parsed,
        future_annotations,
        future_errors,
        &refused,
        completeness.lexical,
    );
    let annotations =
        if super::super::future::service::annotations_deferred(future_annotations, source_kind)
            == ryo_language::Flag::Raised
        {
            BindingAnnotationTiming::Deferred
        } else {
            BindingAnnotationTiming::Immediate
        };
    let tree = WalkedTree {
        nodes,
        parents,
        ends: subtree_ends,
        annotations,
        declarations: super::super::future::service::annotated_declarations(source_kind),
        strings: literals,
        imports,
        segments,
        text: NameText::from(source.as_ref()),
        completeness,
    };
    finish_walked_tree(input, walked_builder, tree, open_ends, hosts, read)
}
