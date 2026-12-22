//! Walk native source into the engine's node table: parse it, run the walker over its tree, report what the library and the
//! language said of the file, and lend the walked tree while the parse lives.
use super::super::constants::{
    INVALID_UTF8, NOT_UTF8, PARSER_ERROR, RETAINED_WALK_NODE_CAP, UNSUPPORTED_SYNTAX,
};
use super::super::types::{
    ByteIndex, FutureAnnotations, FutureDirectives, ParserRefusal, Readable, WalkInput,
};
use super::annotation::AnnotationCheckServicePort as _;
use super::declaration::DeclarationCheckServicePort as _;
use super::embedded::EmbeddedWriterServicePort as _;
use super::future::FutureImportsCheckServicePort as _;
use super::lexical;
use super::lexical::LexicalRecoveryServicePort as _;
use super::options as options_service;
use super::options::ModuleOptionsServicePort as _;
use super::scopes::ModuleScopeServicePort as _;
use super::writer::ModuleWriterServicePort as _;
use super::{RuffPasses, RuffReader};
use crate::domain::language::types::PythonSourceKind;
use crate::domain::model::types::TextBuffer;
use crate::domain::model::types::{AnnotatedDeclarations, BindingAnnotationTiming};
use crate::domain::model_lexical::types::TypedTree;
use crate::domain::model_view::types::Built;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::{HostPositions, StringSite};
use crate::domain::node::types::{WalkBuffers, WalkedAst, WalkedAstView, Wholeness};
use crate::domain::node_fields::interface::NodeFieldsServicePort;
use crate::domain::string_annotations::interface::StringAnnotationsServicePort;
use crate::domain::string_annotations::types::FormSource;
use crate::types::PythonPoint;
use ruff_python_ast::{Mod, ModExpression};
use ruff_python_parser::Parsed;
use ruff_text_size::TextRange;
use ryo_language::Count;
use ryo_language::DiagnosticMetadata;
use ryo_language::DiagnosticPhase;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeImpact;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::author::types::{ByteSlice, InvalidSequences, ValidatedSource};
use ryo_language::connection::types::FieldRequest;
use ryo_language::{CountName, MeasurementCount};
use std::borrow::Cow;

/// The impact of a refusal of the parser's: the tokens are whole when the lexer read every one.
const fn parse_impact(lexical: SyntaxCompleteness) -> TreeImpact {
    match lexical {
        SyntaxCompleteness::Complete => TreeImpact::LexicallyComplete,
        SyntaxCompleteness::Incomplete => TreeImpact::Incomplete,
    }
}

/// Clears `buf` and retains its allocation only if capacity stays within `RETAINED_WALK_NODE_CAP`.
pub(in super::super) fn return_bounded<T>(mut buf: Vec<T>) -> Vec<T> {
    if buf.capacity() > RETAINED_WALK_NODE_CAP {
        Vec::new()
    } else {
        buf.clear();
        buf
    }
}

impl<
    I: Instruments,
    N: NodeFieldsServicePort,
    G: NodeServicePort,
    T: TreeRead,
    H: StringAnnotationsServicePort,
> RuffReader<'_, RuffPasses<I, N, G>, T, H>
{
    /// Keep Ruff's parse alive through the module and all its embedded annotations.
    pub(in super::super) fn walked(&mut self, input: &WalkInput<'_>) -> WalkedAst {
        let buffers = std::mem::take(&mut self.state.scratch.walk);
        let decoded = lexical::readable(&input.text);
        let parsed = self.parse_module(&decoded, input.source_kind);
        let mut ast = self.walk_module(input, buffers, &decoded, parsed);
        ast.recovered = match decoded.0 {
            Cow::Borrowed(_) => None,
            Cow::Owned(recovered) => Some(TextBuffer(recovered)),
        };
        ast
    }

    /// Select hosts using the semantic view of the enclosing expressions.
    fn type_hosts(
        &mut self,
        typed: TypedTree<'_, '_>,
        imports: &[Position],
        strings: &[StringSite],
        hosts: &mut HostPositions,
    ) {
        let scratch = &mut *self.state.scratch;
        let built = &mut *self.state.built;
        *built = Built::default();
        let strings_examined = u64::try_from(strings.len()).unwrap_or(u64::MAX);
        let model_mark = self
            .config
            .instruments
            .enter(PointName::from(PythonPoint::WalkModel));
        self.annotations
            .form_imports(typed, imports, &mut scratch.forms);
        self.annotations.type_strings(
            &mut FormSource {
                tree: typed,
                imports: &scratch.forms,
                model: &mut scratch.model,
                built,
                path: &mut scratch.path,
            },
            strings,
            hosts,
        );
        self.config.instruments.leave(
            model_mark,
            &[MeasurementCount {
                name: CountName::from(crate::domain::language::constants::COUNT_STRINGS),
                value: strings_examined.into(),
            }],
        );
    }

    /// One thing said of the file, recorded in the table.
    fn report(&mut self, metadata: DiagnosticMetadata, said: NameText<'_>, at: TextRange) {
        self.builder.diagnose_with_metadata(
            Offset::from(at.start().to_u32()),
            Offset::from(at.end().to_u32()),
            said,
            metadata,
        );
    }

    /// Reports each interval of bytes that is not UTF-8, where the parser received replacement text; answers how many there are.
    fn report_invalid_utf8(&mut self, source: &ValidatedSource<'_>) -> Count {
        let mut count = 0_usize;
        for span in InvalidSequences::from(source) {
            self.builder.diagnose_with_metadata(
                lexical::offset(ByteIndex(span.start)),
                lexical::offset(ByteIndex(span.end)),
                NameText::from(NOT_UTF8),
                DiagnosticMetadata {
                    phase: DiagnosticPhase::Parse,
                    impact: TreeImpact::Incomplete,
                    code: INVALID_UTF8,
                },
            );
            count += 1;
        }
        Count::from(count)
    }

    /// Emits parser, unsupported-syntax, semantic, and walker-refusal diagnostics into the bound table.
    fn emit_diagnostics(
        &mut self,
        source_kind: PythonSourceKind,

        parsed: &Parsed<Mod>,
        future: FutureDirectives,
        refused: &[ParserRefusal],
        lexical: SyntaxCompleteness,
    ) {
        for error in parsed.errors() {
            let message = error.error.to_string();
            self.report(
                DiagnosticMetadata {
                    phase: DiagnosticPhase::Parse,
                    impact: parse_impact(lexical),
                    code: PARSER_ERROR,
                },
                NameText::from(message.as_str()),
                error.location,
            );
        }
        for error in parsed.unsupported_syntax_errors() {
            let message = error.to_string();
            self.report(
                DiagnosticMetadata {
                    phase: DiagnosticPhase::Validation,
                    impact: TreeImpact::Preserved,
                    code: UNSUPPORTED_SYNTAX,
                },
                NameText::from(message.as_str()),
                error.range,
            );
        }
        let mut semantic = Vec::new();
        if parsed.errors().is_empty()
            && let Mod::Module(module) = parsed.syntax()
        {
            let target =
                options_service::options(source_kind, self.config.settings.target_version())
                    .target_version();
            let scope = self.module_scope(module);
            semantic = self.declarations(module, scope);
            semantic.extend(self.annotations(module, target, future.annotations));
        }
        semantic.extend(future.errors);
        for error in semantic {
            self.report(
                DiagnosticMetadata {
                    phase: error.phase,
                    impact: error.impact,
                    code: error.code,
                },
                NameText::from(error.message.0.as_str()),
                error.range,
            );
        }
        for refusal in refused {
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
            self.report(
                metadata,
                NameText::from(refusal.said.0.as_str()),
                refusal.at,
            );
        }
    }

    /// Each round selects the next hosts before growing the tree. Keep only the current
    /// round's borrowed literals while writing, releasing the semantic index first.
    fn embedded(
        &mut self,
        module: &Mod,
        annotations: BindingAnnotationTiming,
        declarations: AnnotatedDeclarations,
        buffers: &mut WalkBuffers,
        source: NameText<'_>,
        emit_fields: FieldRequest,
    ) -> Vec<ModExpression> {
        let mut embedded = Vec::new();
        let mut origins = Vec::new();
        while !buffers.strings.is_empty() {
            let index = self.config.nodes.index_ast(WalkedAstView {
                module: Some(module),
                embedded: &embedded,
                node_count: Count::from(buffers.parents.len()),
            });
            let typed = TypedTree {
                segments: &buffers.segments,
                parents: &buffers.parents,
                ends: &buffers.ends,
                nodes: &index.nodes,
                annotations,
                declarations,
            };
            self.type_hosts(
                typed,
                &buffers.imports,
                &buffers.strings,
                &mut buffers.hosts,
            );
            buffers.strings.clear();
            let hosts: Vec<_> = buffers
                .hosts
                .0
                .iter()
                .filter_map(|&host| self.string_host(typed, &origins, source, host))
                .collect();
            drop(index);
            if hosts.is_empty() {
                break;
            }
            let round = self.write_round(buffers, &hosts, &mut origins, emit_fields);
            embedded.extend(round);
        }
        embedded
    }

    /// Computes syntax and lexical completeness after walking `parsed`.
    fn wholeness_of(
        &self,
        parsed: &Parsed<Mod>,
        text: ByteSlice<'_>,
        utf8: Flag,
        refused: &[ParserRefusal],
        unreadable: Count,
    ) -> Wholeness {
        let has_impacting_refusal = refused
            .iter()
            .any(|refusal| refusal.metadata.impact != TreeImpact::Preserved);
        let lexical = if !parsed.errors().is_empty() || has_impacting_refusal {
            if utf8 == Flag::Raised && self.complete(parsed, text).0 {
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
            if parsed.errors().is_empty() && !has_impacting_refusal && usize::from(unreadable) == 0
            {
                SyntaxCompleteness::Complete
            } else {
                SyntaxCompleteness::Incomplete
            };
        Wholeness { syntax, lexical }
    }

    /// Walks an already-parsed module into the bound table and emits diagnostics, returning the collected
    /// metadata without retaining any borrow on `parsed`.
    fn walk_module(
        &mut self,
        input: &WalkInput<'_>,
        mut buffers: WalkBuffers,
        source: &Readable<'_>,
        parsed: Parsed<Mod>,
    ) -> WalkedAst {
        let source = &source.0;
        let source_kind = input.source_kind;
        let text = ByteSlice::from(&input.text);
        let utf8 = matches!(source, Cow::Borrowed(_));
        self.builder
            .set_syntax_acceptance(if utf8 && parsed.errors().is_empty() {
                SyntaxAcceptance::Accepted
            } else {
                SyntaxAcceptance::Rejected
            });
        let future = if parsed.errors().is_empty()
            && let Mod::Module(module) = parsed.syntax()
        {
            self.directives(module)
        } else {
            FutureDirectives {
                annotations: FutureAnnotations(false),
                errors: Vec::new(),
            }
        };
        let future_annotations = future.annotations;
        let refused = self.write_module(&parsed, input, future_annotations, &mut buffers);
        let unreadable = if utf8 {
            Count::from(0_usize)
        } else {
            self.report_invalid_utf8(&input.text)
        };
        let utf8_flag = if utf8 { Flag::Raised } else { Flag::Lowered };
        let completeness = self.wholeness_of(&parsed, text, utf8_flag, &refused, unreadable);
        self.emit_diagnostics(source_kind, &parsed, future, &refused, completeness.lexical);
        let annotations = if super::future::annotations_deferred(future_annotations, source_kind)
            == Flag::Raised
        {
            BindingAnnotationTiming::Deferred
        } else {
            BindingAnnotationTiming::Immediate
        };
        // Release Ruff's module token stream before opening any annotation.
        let module = parsed.into_syntax();
        let declarations = super::future::annotated_declarations(source_kind);
        let embedded = self.embedded(
            &module,
            annotations,
            declarations,
            &mut buffers,
            NameText::from(source.as_ref()),
            input.emit_fields,
        );
        let ast = WalkedAst {
            module: Some(module),
            embedded,
            node_count: Count::from(buffers.parents.len()),
            parents: std::mem::take(&mut buffers.parents),
            ends: std::mem::take(&mut buffers.ends),
            segments: std::mem::take(&mut buffers.segments),
            annotations,
            declarations,
            completeness,
            recovered: None,
        };
        buffers.strings = return_bounded(buffers.strings);
        buffers.imports = return_bounded(buffers.imports);
        buffers.ordinals = return_bounded(buffers.ordinals);
        buffers.hosts.0 = return_bounded(buffers.hosts.0);
        self.state.scratch.walk = buffers;
        ast
    }
}

/// Parse the entire module before processing its embedded expressions.
trait ModuleWalkServicePort {
    /// Parse under the selected target version.
    fn parse_module(&self, source: &Readable<'_>, kind: PythonSourceKind) -> Parsed<Mod>;
}
impl<
    I: Instruments,
    N: NodeFieldsServicePort,
    G: NodeServicePort,
    T: TreeRead,
    H: StringAnnotationsServicePort,
> ModuleWalkServicePort for RuffReader<'_, RuffPasses<I, N, G>, T, H>
{
    /// Parses the complete module under the configured target version.
    fn parse_module(&self, source: &Readable<'_>, kind: PythonSourceKind) -> Parsed<Mod> {
        let mark = self.config.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RuffPasses.parse_module)
        )));
        let result = ruff_python_parser::parse_unchecked(&source.0, self.module_options(kind));
        self.config.instruments.leave(mark, &[]);
        result
    }
}
