//! The fillers of the `walk` use case: every catalog relation TypeScript fills, coverage metadata,
//! independent lazy materialization of `oxc_semantic` bindings, CFG, and regex patterns, notes
//! serialization, and vocabulary.

use super::readers::source_location::composition::SourceLocationItem;
use super::use_case::{EmbeddedReaders, ScriptSelection, WalkNotes, WalkPorts};
use crate::domain::fields::interface::Fields;
use crate::domain::file_view::types::{
    PassState, TypeScriptFile, TypeScriptWalk, TypeScriptWalkFile,
};
use crate::domain::patterns::interface::DetectCarriers;
use crate::domain::patterns::types::CarrierPresence;
use crate::domain::syntax::interface::Syntax;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::{FlowInput, FlowScope, SyntaxSource};
use ryo_language::{
    AbsenceCause, Coverage, Demand, Dictionary, FieldNames, FileCompleteness, FileTree, Fill,
    FillCompleteness, Fillers, FixedNames, Instruments, KindBits, NameText, NoSyntaxRenderer,
    Relation, RelationsItem, Rows, SyntaxCompleteness, TextCarriage, TreeText as _, WalkVocabulary,
};

use crate::domain::language::interface::LanguageServicePort;
use crate::domain::syntax::types::Scripting;
use crate::types::TypescriptPoint;
use ryo_language::{ByteSlice, PointName, Recognition, SourcePath, WalkError};

/// Recognize native scripts and select the dialect for native and embedded sources.
pub(crate) struct ScriptSelectionService<I, L, E> {
    /// The walk recorder, independent of the embedded reader implementation.
    instruments: I,
    /// Native file and dialect recognition.
    language: L,
    /// Host files supported by the provider.
    embedded: E,
}

impl<I: Instruments, L, E> ScriptSelectionService<I, L, E> {
    /// Bind native and embedded recognition to the worker's recorder.
    pub(crate) const fn new(instruments: I, language: L, embedded: E) -> Self {
        Self {
            instruments,
            language,
            embedded,
        }
    }
}

impl<I: Instruments, L: LanguageServicePort + Send + Sync + 'static, E: EmbeddedReaders>
    ScriptSelection for ScriptSelectionService<I, L, E>
{
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if self.language.recognizes(path) == Recognition::Reads
            || self.embedded.claims(path) == Recognition::Reads
        {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }

    fn select(&self, path: SourcePath<'_>, source: ByteSlice<'_>) -> Result<Scripting, WalkError> {
        let mark = self
            .instruments
            .enter(PointName::from(TypescriptPoint::WalkRecognize));
        let stretches = self.embedded.stretches(path, source);
        self.instruments.leave(mark, &[]);
        if let Some(blocks) = stretches.as_deref()
            && self.language.recognized(path, Some(blocks)) != Recognition::Reads
        {
            return Err(WalkError::Unsupported);
        }
        Ok(self.language.reading_of(path, source, stretches.as_deref()))
    }
}

impl<S, N, I: Instruments, C: DetectCarriers> TypeScriptWalkFile<'_, S, S::Scratch, N, I, C>
where
    S: SyntaxOutboundPort<I>,
{
    /// Lazily populates `self.semantics_buf` via `with_cfg(false)` without building CFG or a second arena.
    fn ensure_semantics(&mut self) {
        if self.semantics_ready == PassState::Unloaded {
            self.syntax.read_semantics(
                SyntaxSource(<&[u8]>::from(self.script)),
                self.dialect,
                self.table,
                self.syntax_scratch,
                self.semantics_buf,
            );
            self.semantics_ready = PassState::Loaded;
        }
    }

    /// Lazily populates `self.flow_buf.blocks` and `edges` without a second arena, piggybacking semantics.
    fn ensure_flow_graph(&mut self) {
        if self.flow_graph_ready == PassState::Unloaded {
            let piggyback = self.semantics_ready == PassState::Unloaded;
            let semantics_out = piggyback.then_some(&mut *self.semantics_buf);
            self.syntax.read_flow(
                FlowInput {
                    text: SyntaxSource(<&[u8]>::from(self.script)),
                    dialect: self.dialect,
                    scope: FlowScope::GraphOnly,
                },
                self.table,
                self.syntax_scratch,
                self.flow_buf,
                semantics_out,
            );
            self.flow_graph_ready = PassState::Loaded;
            if piggyback {
                self.semantics_ready = PassState::Loaded;
            }
        }
    }

    /// Lazily populates `self.flow_buf.steps` and `members`, piggybacking graph and semantics if unloaded.
    fn ensure_flow_nodes(&mut self) {
        if self.flow_nodes_ready == PassState::Unloaded {
            let include_graph = self.flow_graph_ready == PassState::Unloaded;
            let scope = if include_graph {
                FlowScope::Full
            } else {
                FlowScope::NodesOnly
            };
            let piggyback = self.semantics_ready == PassState::Unloaded;
            let semantics_out = piggyback.then_some(&mut *self.semantics_buf);
            self.syntax.read_flow(
                FlowInput {
                    text: SyntaxSource(<&[u8]>::from(self.script)),
                    dialect: self.dialect,
                    scope,
                },
                self.table,
                self.syntax_scratch,
                self.flow_buf,
                semantics_out,
            );
            self.flow_nodes_ready = PassState::Loaded;
            if include_graph {
                self.flow_graph_ready = PassState::Loaded;
            }
            if piggyback {
                self.semantics_ready = PassState::Loaded;
            }
        }
    }

    /// Lazily populates `self.patterns_buf` at most once per visited file, invoking `ensure_semantics`
    /// only when a `RegExp(...)` constructor call exists in the file.
    fn ensure_patterns(&mut self) {
        if self.patterns_ready == PassState::Unloaded {
            if self
                .carriers
                .has_regexp_constructor(self.table, self.script, self.decoded)
                == CarrierPresence::Present
            {
                self.ensure_semantics();
            }
            let semantics = match self.semantics_ready {
                PassState::Loaded => Some(&*self.semantics_buf),
                PassState::Unloaded => None,
            };
            self.syntax.read_patterns(
                SyntaxSource(<&[u8]>::from(self.script)),
                self.table,
                self.decoded,
                semantics,
                self.patterns_buf,
            );
            self.patterns_ready = PassState::Loaded;
        }
    }

    /// Ensures `semantics_buf` is populated and borrows a `TypeScriptFile` exposing `semantics`.
    fn with_semantics<R>(&mut self, run: impl FnOnce(&mut TypeScriptFile<'_, I>) -> R) -> R {
        self.ensure_semantics();
        let mut view = TypeScriptFile {
            table: self.table,
            source: self.source,
            file: self.file,
            model: self.model,
            semantics: Some(&*self.semantics_buf),
            flow: None,
            patterns: None,
            decoded: self.decoded,
        };
        run(&mut view)
    }

    /// Ensures CFG blocks and edges are populated and borrows a `TypeScriptFile` exposing `flow`.
    fn with_flow_graph<R>(&mut self, run: impl FnOnce(&mut TypeScriptFile<'_, I>) -> R) -> R {
        self.ensure_flow_graph();
        with_flow_view(self, run)
    }

    /// Ensures node-positioned CFG steps and memberships are populated and borrows a `TypeScriptFile`.
    fn with_flow_nodes<R>(&mut self, run: impl FnOnce(&mut TypeScriptFile<'_, I>) -> R) -> R {
        self.ensure_flow_nodes();
        with_flow_view(self, run)
    }

    /// Ensures `patterns_buf` is populated and borrows a `TypeScriptFile` exposing `patterns`.
    fn with_patterns<R>(&mut self, run: impl FnOnce(&mut TypeScriptFile<'_, I>) -> R) -> R {
        self.ensure_patterns();
        let mut view = TypeScriptFile {
            table: self.table,
            source: self.source,
            file: self.file,
            model: self.model,
            semantics: None,
            flow: None,
            patterns: Some(&*self.patterns_buf),
            decoded: self.decoded,
        };
        run(&mut view)
    }

    /// Ensures `patterns_buf` only when the file carries regexes, then borrows a `TypeScriptFile`.
    fn with_source_location<R>(&mut self, run: impl FnOnce(&mut TypeScriptFile<'_, I>) -> R) -> R {
        if self
            .carriers
            .has_pattern_carriers(self.table, self.script, self.decoded)
            == CarrierPresence::Present
        {
            self.ensure_patterns();
        }
        let patterns = match self.patterns_ready {
            PassState::Loaded => Some(&*self.patterns_buf),
            PassState::Unloaded => None,
        };
        let mut view = TypeScriptFile {
            table: self.table,
            source: self.source,
            file: self.file,
            model: self.model,
            semantics: None,
            flow: None,
            patterns,
            decoded: self.decoded,
        };
        run(&mut view)
    }
}

/// Borrows a pure syntax-only `TypeScriptFile` view without triggering any lazy pass.
fn with_syntax_only<S, P, N, R, I, C>(
    file: &mut TypeScriptWalkFile<'_, S, P, N, I, C>,
    run: impl FnOnce(&mut TypeScriptFile<'_, I>) -> R,
) -> R
where
    I: Instruments,
{
    let mut view = TypeScriptFile {
        table: file.table,
        source: file.source,
        file: file.file,
        model: file.model,
        semantics: None,
        flow: None,
        patterns: None,
        decoded: file.decoded,
    };
    run(&mut view)
}

/// Borrows a `TypeScriptFile` exposing `file.flow_buf`.
fn with_flow_view<S, P, N, R, I, C>(
    file: &mut TypeScriptWalkFile<'_, S, P, N, I, C>,
    run: impl FnOnce(&mut TypeScriptFile<'_, I>) -> R,
) -> R
where
    I: Instruments,
{
    let mut view = TypeScriptFile {
        table: file.table,
        source: file.source,
        file: file.file,
        model: file.model,
        semantics: None,
        flow: Some(&*file.flow_buf),
        patterns: None,
        decoded: file.decoded,
    };
    run(&mut view)
}

use ryo_language::require_fill_rows;

/// Use the same catalog for the worker bounds and the relation methods.
macro_rules! relations {
    ($expand:ident) => {
        $expand! {
            FillRows, with_syntax_only {
            comment: Comment => crate::domain::relations::collections::relations::comment::item::CommentItem<I>;
            numeric_literal: NumericLiteral => crate::domain::relations::collections::relations::numeric_literal::item::NumericLiteralItem<I>;
            string_literal: StringLiteral => crate::domain::relations::collections::relations::string_literal::item::StringLiteralItem<I>;
            parameter: Parameter => crate::domain::relations::collections::relations::parameter::item::ParameterItem<I>;
            call_argument: CallArgument => crate::domain::relations::collections::relations::call_argument::item::CallArgumentItem<I>;
            function: Function => crate::domain::relations::collections::relations::function::item::FunctionItem<I>;
            compiler_feature: CompilerFeature => crate::domain::relations::collections::relations::compiler_feature::item::CompilerFeatureItem<I>;
            decorates: Decorates => crate::domain::relations::collections::relations::decorates::item::DecoratesItem<I>;
            static_import: StaticImport => crate::domain::relations::collections::relations::static_import::item::StaticImportItem<I>;
            defines: Defines => crate::domain::relations::collections::relations::defines::item::DefinesItem<I>;
            reference: Reference => crate::domain::relations::collections::relations::reference::item::ReferenceItem<I>;
            scope: Scope => crate::domain::relations::collections::relations::scope::item::ScopeItem<I>;
            annotates: Annotates => crate::domain::relations::collections::relations::annotates::item::AnnotatesItem<I>;
            assigns: Assigns => crate::domain::relations::collections::relations::assigns::item::AssignsItem<I>;
            directive: Directive => crate::domain::relations::collections::relations::directive::item::DirectiveItem<I>;
            static_call: StaticCall => crate::domain::relations::collections::relations::static_call::item::StaticCallItem<I>;
            visibility: Visibility => crate::domain::relations::collections::relations::visibility::item::VisibilityItem<I>;
            inherits: Inherits => crate::domain::relations::collections::relations::inherits::item::InheritsItem<I>;
            expression_shape: ExpressionShape => crate::domain::relations::collections::relations::expression_shape::item::ExpressionShapeItem<I>;
            }
            FillRows, TypeScriptWalkFile::with_semantics {
            resolves: Resolves => crate::domain::relations::collections::relations::resolves::item::ResolvesItem<I>;
            binding_read: BindingRead => crate::domain::relations::collections::relations::binding_read::item::BindingReadItem<I>;
            binding_use: BindingUse => crate::domain::relations::collections::relations::binding_use::item::BindingUseItem<I>;
            syntax_error: SyntaxError => crate::domain::relations::collections::relations::syntax_error::item::SyntaxErrorItem<I>;
            }
            FillRows, TypeScriptWalkFile::with_flow_graph {
            flow_block: FlowBlock => crate::domain::relations::collections::relations::flow_block::item::FlowBlockItem<I>;
            flow_edge: FlowEdge => crate::domain::relations::collections::relations::flow_edge::item::FlowEdgeItem<I>;
            }
            FillRows, TypeScriptWalkFile::with_flow_nodes {
            flow_member: FlowMember => crate::domain::relations::collections::relations::flow_member::item::FlowMemberItem<I>;
            flow_step: FlowStep => crate::domain::relations::collections::relations::flow_step::item::FlowStepItem<I>;
            }
            FillRows, TypeScriptWalkFile::with_patterns {
            pattern_syntax: PatternSyntax => crate::domain::relations::collections::relations::pattern_syntax::item::PatternSyntaxItem<I>;
            pattern_child: PatternChild => crate::domain::relations::collections::relations::pattern_child::item::PatternChildItem<I>;
            pattern_parse: PatternParse => crate::domain::relations::collections::relations::pattern_parse::item::PatternParseItem<I>;
            }
            FillRows, TypeScriptWalkFile::with_source_location {
            source_location: SourceLocation => SourceLocationItem<I>;
            }
        }
    };
}
relations!(require_fill_rows);

/// Generates whole-relation filler methods delegating through `FillDispatch::filled`.
macro_rules! written {
    ($( $reader:ident, $with:path { $( $module:ident: $relation:ident => $item:path; )* } )*) => {
        $(
        $(
            fn $module(
                &self,
                file: &mut Self::File<'_>,
                words: &mut Dictionary<I>,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                let instruments = &self.ports.instruments;
                let start = instruments.enter(ryo_language::PointName::from(concat!(
                    module_path!(), stringify!(::), stringify!($module)
                )));
                let fills = &self.ports.fills;
                let answer = $with(file, |target| {
                    fills.filled::<$item>(target, words, demand, rows)
                });
                instruments.leave(start, &[]);
                answer
            }
        )*)*
    };
}

/// Generates absent filler methods returning `Fill::Absent`.
macro_rules! absent {
    ($( $module:ident: $relation:ident => $cause:ident; )*) => {
        $(
            fn $module(
                &self,
                _file: &mut Self::File<'_>,
                _words: &mut Dictionary<I>,
                _demand: &Demand,
                _rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                Fill::Absent(AbsenceCause::$cause)
            }
        )*
    };
}

/// Relations TypeScript does not fill in `Fillers`.
macro_rules! each_absent {
    ($callback:path) => {
        $callback! {
            analyzed_source: AnalyzedSource => NotYetRead;
            annotation_evaluation: AnnotationEvaluation => NoSuchConstruct;
            attribute_path: AttributePath => NoSuchConstruct;
            binding_event: BindingEvent => NotYetRead;
            binding_resolution: BindingResolution => NotYetRead;
            binding_shadow: BindingShadow => NotYetRead;
            brace_format_field: BraceFormatField => NotYetRead;
            brace_format_parse: BraceFormatParse => NotYetRead;
            bytes_literal: BytesLiteral => NotYetRead;
            constant_key: ConstantKey => NotYetRead;
            document_link: DocumentLink => NotYetRead;
            embedded_expression: EmbeddedExpression => NotYetRead;
            entry: Entry => NotAKeyedDocument;
            expression_type: ExpressionType => NotYetRead;
            file_package: FilePackage => NotYetRead;
            filesystem_executable: FilesystemExecutable => NotYetRead;
            filesystem_file: FilesystemFile => NotYetRead;
            filesystem_line: FilesystemLine => NotYetRead;
            filesystem_line_count: FilesystemLineCount => NotYetRead;
            filesystem_read_failure: FilesystemReadFailure => NotYetRead;
            format_field: FormatField => NotYetRead;
            format_parse: FormatParse => NotYetRead;
            format_specification: FormatSpecification => NotYetRead;
            function_terminal: FunctionTerminal => NotYetRead;
            identifier: Identifier => NotYetRead;
            impl_block: ImplBlock => NotYetRead;
            implicit_symbol: ImplicitSymbol => NotYetRead;
            interpolated_string_literal: InterpolatedStringLiteral => NotYetRead;
            language_target: LanguageTarget => NotYetRead;
            literal_expression_parse: LiteralExpressionParse => NotYetRead;
            literal_properties: LiteralProperties => NotYetRead;
            lookup_scope: LookupScope => NotYetRead;
            manifest_diagnostic: ManifestDiagnostic => NotYetRead;
            mapping: Mapping => NotAKeyedDocument;
            module_identity: ModuleIdentity => NotYetRead;
            package_dependency: PackageDependency => NotYetRead;
            project_namespace_membership: ProjectNamespaceMembership => NotYetRead;
            prose: Prose => NotADocument;
            qualified_name: QualifiedName => NotYetRead;
            raw_format_field: RawFormatField => NotYetRead;
            raw_format_segment: RawFormatSegment => NotYetRead;
            sequence_element: SequenceElement => NotAKeyedDocument;
            source_dependency: SourceDependency => NotYetRead;
            standard_library_import: StandardLibraryImport => NotYetRead;
            token_link: TokenLink => NotYetRead;
            type_bound: TypeBound => NotYetRead;
            workspace_member: WorkspaceMember => NotYetRead;
        }
    };
}

/// Static coverage answer for every catalog relation.
const fn coverage_of(relation: Relation) -> Coverage {
    match relation {
        Relation::AnalyzedSource
        | Relation::FilePackage
        | Relation::FilesystemExecutable
        | Relation::FilesystemFile
        | Relation::FilesystemLine
        | Relation::FilesystemLineCount
        | Relation::FilesystemReadFailure
        | Relation::ManifestDiagnostic
        | Relation::ModuleIdentity
        | Relation::PackageDependency
        | Relation::ProjectNamespaceMembership
        | Relation::SourceDependency
        | Relation::WorkspaceMember => Coverage::Elsewhere,

        Relation::Annotates
        | Relation::Assigns
        | Relation::BindingRead
        | Relation::BindingUse
        | Relation::CallArgument
        | Relation::Comment
        | Relation::CompilerFeature
        | Relation::Decorates
        | Relation::Defines
        | Relation::Directive
        | Relation::ExpressionShape
        | Relation::FlowBlock
        | Relation::FlowEdge
        | Relation::FlowMember
        | Relation::FlowStep
        | Relation::Function
        | Relation::Inherits
        | Relation::NumericLiteral
        | Relation::Parameter
        | Relation::PatternChild
        | Relation::PatternParse
        | Relation::PatternSyntax
        | Relation::Reference
        | Relation::Resolves
        | Relation::Scope
        | Relation::SemanticChild
        | Relation::SemanticSyntax
        | Relation::SourceLocation
        | Relation::StaticCall
        | Relation::StaticImport
        | Relation::StringLiteral
        | Relation::SyntaxChild
        | Relation::SyntaxError
        | Relation::SyntaxTree
        | Relation::Visibility => Coverage::Answers,

        Relation::AnnotationEvaluation | Relation::AttributePath => {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }

        Relation::Entry | Relation::Mapping | Relation::SequenceElement => {
            Coverage::Absent(AbsenceCause::NotAKeyedDocument)
        }

        Relation::Prose => Coverage::Absent(AbsenceCause::NotADocument),

        Relation::BindingEvent
        | Relation::BindingResolution
        | Relation::BindingShadow
        | Relation::BraceFormatField
        | Relation::BraceFormatParse
        | Relation::BytesLiteral
        | Relation::ConstantKey
        | Relation::DocumentLink
        | Relation::EmbeddedExpression
        | Relation::ExpressionType
        | Relation::FormatField
        | Relation::FormatParse
        | Relation::FormatSpecification
        | Relation::FunctionTerminal
        | Relation::Identifier
        | Relation::ImplBlock
        | Relation::ImplicitSymbol
        | Relation::InterpolatedStringLiteral
        | Relation::LanguageTarget
        | Relation::LiteralExpressionParse
        | Relation::LiteralProperties
        | Relation::LookupScope
        | Relation::QualifiedName
        | Relation::RawFormatField
        | Relation::RawFormatSegment
        | Relation::StandardLibraryImport
        | Relation::TokenLink
        | Relation::TypeBound => Coverage::Absent(AbsenceCause::NotYetRead),
    }
}

/// Shared completeness calculation from a finalized `FileTree`.
fn completeness_of(table: &FileTree<impl Instruments>) -> FileCompleteness {
    let whole = if usize::from(table.syntax_error_count()) == 0 {
        SyntaxCompleteness::Complete
    } else {
        SyntaxCompleteness::Incomplete
    };
    FileCompleteness {
        syntax: whole,
        lexical: whole,
    }
}

/// Shared fill-completeness calculation from a finalized `FileTree`.
fn fills_are_complete_of(table: &FileTree<impl Instruments>) -> FillCompleteness {
    if usize::from(table.syntax_error_count()) == 0 {
        FillCompleteness::Complete
    } else {
        FillCompleteness::Incomplete
    }
}

/// Shared vocabulary declaration for TypeScript.
fn vocabulary_of(kinds: ryo_language::WalkKinds, fields: FieldNames) -> WalkVocabulary {
    WalkVocabulary {
        kinds,
        fields,
        fixed: FixedNames(Vec::<NameText<'static>>::new()),
    }
}

impl<S, E, N, I, V, F, M, D, W, C, G> Fillers
    for TypeScriptWalk<WalkPorts<S, E, N, I, V, F, M, D, W, C, G>>
where
    C: DetectCarriers + Send + Sync + 'static,
    G: Syntax + Send + Sync + 'static,
    W: Fields + Send + Sync + 'static,
    D: ProviderRelations<I> + Send + Sync + 'static,
    S: SyntaxOutboundPort<I> + 'static,
    E: ScriptSelection,
    N: NotesOutboundPort + 'static,
    V: Send + Sync + 'static,
    F: crate::domain::fact_notes::interface::FactNotes + Send + Sync + 'static,
    M: Send + Sync + 'static,
    I: Instruments,
{
    type Instruments = I;
    type File<'f>
        = TypeScriptWalkFile<'f, S, S::Scratch, WalkNotes<N, F>, I, C>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;
    fn renderer(&self) -> &Self::Renderer {
        &NoSyntaxRenderer
    }

    relations!(written);
    each_absent!(absent);

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        completeness_of(file.table)
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        coverage_of(relation)
    }

    fn fills_are_complete(&self, file: &Self::File<'_>) -> FillCompleteness {
        fills_are_complete_of(file.table)
    }

    fn named<Sink>(&self) -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }

    fn notes(&self) -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::FromFile(|file, out| {
            let notes = file.notes;
            with_syntax_only(file, |view| {
                let note = notes.facts.noted(view);
                notes.codec.write(&note, out);
            });
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        self.ports.grammar.spells(kind)
    }

    fn vocabulary(&self) -> WalkVocabulary {
        vocabulary_of(self.ports.grammar.names(), self.ports.fields.names())
    }
}
