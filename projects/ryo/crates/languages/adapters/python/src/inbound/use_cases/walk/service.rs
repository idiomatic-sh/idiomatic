//! The fillers of the `walk` use case: every catalog relation Python fills, coverage metadata,
//! named-relation dispatch (`indent-region`), scalar rendering, notes serialization, and vocabulary.

use crate::domain::indent_region::constants::INDENT_REGION;
use crate::domain::indent_region::interface::IndentRegion as _;
use crate::domain::labels::interface::{Labels as _, OrderedFieldNames as _};
use crate::domain::labels::service::LabelsService;
use crate::domain::model_lexical::types::TypedTree;
use crate::domain::model_view::interface::{BuildModel, PythonFill as _, SemanticsAccess};
use crate::domain::model_view::types::{ModelPart, ModelRead, ProviderWalk};
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;
use crate::domain::node::types::{SyntaxFile, Wholeness};
use crate::domain::relations::types::{PythonFile, PythonWalkFile};
use crate::domain::rendering::interface::Rendering as _;
use crate::types::PythonWalk;

use crate::domain::standard_library::interface::StandardLibrary as _;
use crate::domain::standard_library::service::StandardLibraryService;
use crate::domain::standard_library::types::{ModulePath, StandardLibraryMembership};
use crate::domain::syntax::service::{kind_names, kind_of};
use crate::domain::syntax::types::Kind;
use crate::inbound::use_cases::walk::readers::brace_format::composition::BraceFormatReader;
use crate::inbound::use_cases::walk::readers::format::composition::FormatReader;
use crate::inbound::use_cases::walk::readers::format_specification::composition::FormatSpecificationReader;
use crate::inbound::use_cases::walk::readers::literal_expression::composition::LiteralExpressionReader;
use crate::inbound::use_cases::walk::readers::raw_format::composition::{
    RawFieldReader, RawFormatReader,
};
use crate::inbound::use_cases::walk::use_case::{WalkNotes, WalkPorts, fixed_names};
use crate::outbound::brace_format::interface::BraceFormatPort;
use crate::outbound::format_syntax::interface::FormatSyntaxPort;
use crate::outbound::literal_expression::interface::LiteralExpressionPort;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::types::{PythonSemantics, SemanticProvider};
use ryo_language::{
    AbsenceCause, Connection as _, ConnectionService, Coverage, Demand, Dictionary,
    FileCompleteness, Fill, FillCompleteness, FillExtent, Fillers, Instruments, KindBits, Relation,
    RelationsItem, RenderOutcome, RenderRequest, Rows, SyntaxCompleteness, TextCarriage, WalkError,
    WalkVocabulary,
};

impl<I: Instruments, M: BuildModel<Instruments = I>, G> SemanticsAccess
    for PythonFile<'_, I, M, G>
{
    type Builder = M;
    fn semantics(&mut self, part: ModelPart) -> ModelRead<'_, I> {
        let tree = self.syntax.tree;
        Self::Builder::built(self.builder, self.model, &mut self.built, part, tree);
        ModelRead {
            model: self.model,
            table: self.syntax.table,
            tree,
            file: self.syntax.file,
            syntax: self.syntax.completeness.syntax,
        }
    }
}

/// Passes a `PythonFile` directly into `run` (for `PythonWalk<I>`).
fn with_direct<I, M, G, R>(
    file: &mut PythonFile<'_, I, M, G>,
    run: impl FnOnce(&mut PythonFile<'_, I, M, G>) -> R,
) -> R {
    run(file)
}

/// Materializes the lazy `TypedIndex` (once per file) and borrows a `PythonFile` view for `run`,
/// preserving `built` and `analysed` state transitions across filler calls.
fn with_python_file<N, B, F, L, I, M, G, R>(
    walk_file: &mut PythonWalkFile<'_, N, B, F, L, I, M, G>,
    run: impl FnOnce(&mut PythonFile<'_, I, M, G>) -> R,
) -> R {
    let index = walk_file
        .typed
        .get_or_init(|| NodeService.index_ast(walk_file.ast));
    let own = walk_file
        .ast
        .segments
        .first()
        .map_or(index.nodes.len(), |segment| {
            usize::try_from(u32::from(segment.first)).unwrap_or(usize::MAX)
        });
    let mut view = PythonFile {
        bindings: walk_file.bindings,
        lexical: walk_file.lexical,
        keyed: walk_file.keyed,
        builder: walk_file.builder,
        evaluations: walk_file.evaluations,
        terminals: walk_file.terminals,
        shapes: walk_file.shapes,
        keys: walk_file.keys,
        renderer: walk_file.renderer,
        types: walk_file.types,
        layout: walk_file.layout,
        indentation: walk_file.indentation,
        syntax: SyntaxFile {
            table: walk_file.table,
            nodes: index.nodes.get(..own).unwrap_or_default(),
            tree: TypedTree {
                segments: &walk_file.ast.segments,
                parents: &walk_file.ast.parents,
                ends: &walk_file.ast.ends,
                nodes: &index.nodes,
                annotations: walk_file.ast.annotations,
                declarations: walk_file.ast.declarations,
            },
            text: walk_file.ast.text,
            file: walk_file.file_id,
            completeness: walk_file.ast.completeness,
        },
        target: walk_file.target,
        model: walk_file.model,
        built: walk_file.built,
        analysed: walk_file.analysed,
        buffers: walk_file.buffers,
    };
    let result = run(&mut view);
    walk_file.built = view.built;
    walk_file.analysed = view.analysed;
    result
}

/// Generates whole-relation filler methods delegating through `ConnectionService.filled`.
macro_rules! written {
    ($with:path; $( $module:ident: $relation:ident => $item:path; )*) => {
        $(
            fn $module(
                &self,
                file: &mut Self::File<'_>,
                words: &mut Dictionary<I>,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                let instruments = &self.direct().instruments;
                let start = instruments.enter(ryo_language::PointName::from(concat!(
                    module_path!(), stringify!(::), stringify!($module)
                )));
                let answer = $with(file, |target| {
                    ConnectionService.filled::<$item>(instruments, target, words, demand, rows)
                });
                instruments.leave(start, &[]);
                answer
            }
        )*
    };
}

/// Generates keyed-relation filler methods delegating through `ConnectionService.filled_keyed`.
macro_rules! keyed {
    ($with:path; $( $module:ident: $relation:ident => $item:path; )*) => {
        $(
            fn $module(
                &self,
                file: &mut Self::File<'_>,
                words: &mut Dictionary<I>,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                let instruments = &self.direct().instruments;
                let start = instruments.enter(ryo_language::PointName::from(concat!(
                    module_path!(), stringify!(::), stringify!($module)
                )));
                let answer = $with(file, |target| {
                    ConnectionService.filled_keyed::<$item>(instruments, target, words, demand, rows)
                });
                instruments.leave(start, &[]);
                answer
            }
        )*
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

/// Relations Python does not fill in `Fillers` (manifest/filesystem are answered elsewhere).
macro_rules! each_absent {
    ($callback:path) => {
        $callback! {
            analyzed_source: AnalyzedSource => NotYetRead;
            attribute_path: AttributePath => NoSuchConstruct;
            directive: Directive => NoSuchConstruct;
            document_link: DocumentLink => NoSuchConstruct;
            entry: Entry => NotAKeyedDocument;
            file_package: FilePackage => NotYetRead;
            filesystem_executable: FilesystemExecutable => NotYetRead;
            filesystem_file: FilesystemFile => NotYetRead;
            filesystem_line: FilesystemLine => NotYetRead;
            filesystem_line_count: FilesystemLineCount => NotYetRead;
            filesystem_read_failure: FilesystemReadFailure => NotYetRead;
            flow_block: FlowBlock => NotYetRead;
            flow_edge: FlowEdge => NotYetRead;
            flow_member: FlowMember => NotYetRead;
            flow_step: FlowStep => NotYetRead;
            impl_block: ImplBlock => NoSuchConstruct;
            manifest_diagnostic: ManifestDiagnostic => NotYetRead;
            mapping: Mapping => NotAKeyedDocument;
            module_identity: ModuleIdentity => NotYetRead;
            package_dependency: PackageDependency => NotYetRead;
            pattern_child: PatternChild => NotYetRead;
            pattern_parse: PatternParse => NotYetRead;
            pattern_syntax: PatternSyntax => NotYetRead;
            project_namespace_membership: ProjectNamespaceMembership => NotYetRead;
            prose: Prose => NotADocument;
            sequence_element: SequenceElement => NotAKeyedDocument;
            source_dependency: SourceDependency => NotYetRead;
            type_bound: TypeBound => NoSuchConstruct;
            visibility: Visibility => NoSuchConstruct;
            workspace_member: WorkspaceMember => NotYetRead;
        }
    };
}

/// Static coverage answer for every catalog relation.
/// Shared coverage declaration for `PythonWalk`.
pub(super) const fn coverage_of(relation: Relation) -> Coverage {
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

        Relation::AttributePath
        | Relation::Directive
        | Relation::DocumentLink
        | Relation::ImplBlock
        | Relation::TypeBound
        | Relation::Visibility => Coverage::Absent(AbsenceCause::NoSuchConstruct),

        Relation::Entry | Relation::Mapping | Relation::SequenceElement => {
            Coverage::Absent(AbsenceCause::NotAKeyedDocument)
        }

        Relation::Prose => Coverage::Absent(AbsenceCause::NotADocument),

        Relation::FlowBlock
        | Relation::FlowEdge
        | Relation::FlowMember
        | Relation::FlowStep
        | Relation::PatternChild
        | Relation::PatternParse
        | Relation::PatternSyntax => Coverage::Absent(AbsenceCause::NotYetRead),

        Relation::Annotates
        | Relation::AnnotationEvaluation
        | Relation::Assigns
        | Relation::BindingEvent
        | Relation::BindingRead
        | Relation::BindingResolution
        | Relation::BindingShadow
        | Relation::BindingUse
        | Relation::BraceFormatField
        | Relation::BraceFormatParse
        | Relation::BytesLiteral
        | Relation::CallArgument
        | Relation::Comment
        | Relation::CompilerFeature
        | Relation::ConstantKey
        | Relation::Decorates
        | Relation::Defines
        | Relation::EmbeddedExpression
        | Relation::ExpressionShape
        | Relation::ExpressionType
        | Relation::FormatField
        | Relation::FormatParse
        | Relation::FormatSpecification
        | Relation::Function
        | Relation::FunctionTerminal
        | Relation::Identifier
        | Relation::ImplicitSymbol
        | Relation::Inherits
        | Relation::InterpolatedStringLiteral
        | Relation::LanguageTarget
        | Relation::LiteralExpressionParse
        | Relation::LiteralProperties
        | Relation::LookupScope
        | Relation::NumericLiteral
        | Relation::Parameter
        | Relation::QualifiedName
        | Relation::RawFormatField
        | Relation::RawFormatSegment
        | Relation::Reference
        | Relation::Resolves
        | Relation::Scope
        | Relation::SemanticChild
        | Relation::SemanticSyntax
        | Relation::SourceLocation
        | Relation::StandardLibraryImport
        | Relation::StaticCall
        | Relation::StaticImport
        | Relation::StringLiteral
        | Relation::SyntaxChild
        | Relation::SyntaxError
        | Relation::SyntaxTree
        | Relation::TokenLink => Coverage::Answers,
    }
}

/// Coverage for portless `PythonWalk<I>`, where the 8 port-backed relations fill `NotYetRead`.
const fn coverage_without_ports(relation: Relation) -> Coverage {
    if matches!(
        relation,
        Relation::BraceFormatField
            | Relation::BraceFormatParse
            | Relation::FormatField
            | Relation::FormatParse
            | Relation::FormatSpecification
            | Relation::LiteralExpressionParse
            | Relation::RawFormatField
            | Relation::RawFormatSegment
    ) {
        Coverage::Absent(AbsenceCause::NotYetRead)
    } else {
        coverage_of(relation)
    }
}

/// Shared completeness body.
pub(super) fn completeness_of(completeness: Wholeness) -> FileCompleteness {
    FileCompleteness {
        syntax: completeness.syntax,
        lexical: completeness.lexical,
    }
}

/// Shared fill-completeness body without eagerly building deferred semantic parts.
///
/// Strictly flow-independent: checks only syntax completeness and standard-library target verification.
/// Per-relation flow partiality (`FlowState::Incomplete`) is reported lazily via `rows.partial(...)`
/// when a flow-dependent relation is actually filled.
pub(super) fn fills_are_complete_of(
    completeness: Wholeness,
    target: crate::domain::standard_library::types::TargetVersion,
) -> FillCompleteness {
    let complete = completeness.syntax == SyntaxCompleteness::Complete
        && StandardLibraryService.contains(
            target,
            ModulePath(crate::domain::language::constants::STDLIB_PROBE_MODULE),
        ) != StandardLibraryMembership::UnverifiedRelease;
    if complete {
        FillCompleteness::Complete
    } else {
        FillCompleteness::Incomplete
    }
}

/// Shared token spelling carriage rule.
pub(super) fn spells_of(kind: KindBits) -> TextCarriage {
    use crate::domain::extras::types::Extra;
    match kind_of(kind) {
        Kind::Token(_) | Kind::Extra(Extra::Whitespace) => TextCarriage::Carries,
        Kind::Node(_)
        | Kind::Extra(
            Extra::Identifier
            | Extra::Decorator
            | Extra::ElifElseClause
            | Extra::CallArguments
            | Extra::ParameterWithDefault
            | Extra::TypeParams
            | Extra::PatternArguments
            | Extra::PatternKeyword
            | Extra::StringPart
            | Extra::BytesPart
            | Extra::FStringPart
            | Extra::TStringPart
            | Extra::IpyEscapeCommand,
        ) => TextCarriage::Omitted,
    }
}

/// Shared vocabulary declaration.
fn vocabulary_of(
    kinds: ryo_language::WalkKinds,
    fields: ryo_language::FieldNames,
) -> WalkVocabulary {
    WalkVocabulary {
        kinds,
        fields,
        fixed: fixed_names(),
    }
}

impl<I: Instruments> PythonWalk<I> {
    /// Direct readers also serve already indexed views.
    const fn direct(&self) -> &Self {
        self
    }
}
impl<S, N, I: Instruments, B, F, L, A, E> ProviderWalk<WalkPorts<S, N, I, B, F, L, A, E>> {
    /// Readers shared by lazy and direct views.
    const fn direct(&self) -> &PythonWalk<I> {
        &self.ports.direct
    }
}

/// Route direct projections through their worker-bound readers.
macro_rules! projected {
    ($with:path; $( $module:ident: $relation:ident; )*) => {
        $(
            fn $module(
                &self,
                file: &mut Self::File<'_>,
                words: &mut Dictionary<I>,
                demand: &Demand,
                rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                let worker = self.direct();
                let start = worker.instruments.enter(ryo_language::PointName::from(concat!(
                    module_path!(), stringify!(::), stringify!($module)
                )));
                $with(file, |target| worker.$module.fill(target, words, rows));
                worker.instruments.leave(start, &[]);
                Fill::Written(match demand {
                    Demand::Columns(_) | Demand::Exists => FillExtent::Asked,
                    Demand::Key { .. } => FillExtent::Whole,
                })
            }
        )*
    };
}

/// Expands all pure (non-port) filled, keyed, and absent methods for a `Fillers` implementation.
macro_rules! python_fillers_body {
    ($with:path,$kit:ident) => {
        projected! {
            $with;
            annotates: Annotates;
            assigns: Assigns;
            static_call: StaticCall;
            bytes_literal: BytesLiteral;
            call_argument: CallArgument;
            comment: Comment;
            decorates: Decorates;
            identifier: Identifier;
            interpolated_string_literal: InterpolatedStringLiteral;
            literal_properties: LiteralProperties;
            numeric_literal: NumericLiteral;
            parameter: Parameter;
            standard_library_import: StandardLibraryImport;
            static_import: StaticImport;
            string_literal: StringLiteral;
        }

        written! {
            $with;
            binding_event: BindingEvent => crate::domain::relations::collections::relations::binding_event::item::BindingEventItem<$kit>;
            binding_resolution: BindingResolution => crate::domain::relations::collections::relations::binding_resolution::item::BindingResolutionItem<$kit>;
            binding_use: BindingUse => crate::domain::relations::collections::relations::binding_use::item::BindingUseItem<$kit>;
            annotation_evaluation: AnnotationEvaluation => crate::domain::relations::collections::relations::annotation_evaluation::item::AnnotationEvaluationItem<$kit>;
            compiler_feature: CompilerFeature => crate::domain::relations::collections::relations::compiler_feature::item::CompilerFeatureItem<$kit>;
            defines: Defines => crate::domain::relations::collections::relations::defines::item::DefinesItem<$kit>;
            embedded_expression: EmbeddedExpression => crate::domain::relations::collections::relations::embedded_expression::item::EmbeddedExpressionItem<$kit>;
            function_terminal: FunctionTerminal => crate::domain::relations::collections::relations::function_terminal::item::FunctionTerminalItem<$kit>;
            implicit_symbol: ImplicitSymbol => crate::domain::relations::collections::relations::implicit_symbol::item::ImplicitSymbolItem<$kit>;
            language_target: LanguageTarget => crate::domain::relations::collections::relations::language_target::item::LanguageTargetItem<$kit>;
            qualified_name: QualifiedName => crate::domain::relations::collections::relations::qualified_name::item::QualifiedNameItem<$kit>;
            source_location: SourceLocation => crate::inbound::use_cases::walk::readers::source_location::composition::SourceLocationItem<$kit>;
            syntax_error: SyntaxError => crate::domain::relations::collections::relations::syntax_error::item::SyntaxErrorItem<$kit>;
        }

        keyed! {
            $with;
            binding_read: BindingRead => crate::domain::relations::collections::relations::binding_read::item::BindingReadItem<$kit>;
            binding_shadow: BindingShadow => crate::domain::relations::collections::relations::binding_shadow::item::BindingShadowItem<$kit>;
            constant_key: ConstantKey => crate::domain::relations::collections::relations::constant_key::item::ConstantKeyItem<$kit>;
            expression_shape: ExpressionShape => crate::domain::relations::collections::relations::expression_shape::item::ExpressionShapeItem<$kit>;
            expression_type: ExpressionType => crate::domain::relations::collections::relations::expression_type::item::ExpressionTypeItem<$kit>;
            function: Function => crate::domain::relations::collections::relations::function::item::FunctionItem<$kit>;
            inherits: Inherits => crate::domain::relations::collections::relations::inherits::item::InheritsItem<$kit>;
            lookup_scope: LookupScope => crate::domain::relations::collections::relations::lookup_scope::item::LookupScopeItem<$kit>;
            reference: Reference => crate::domain::relations::collections::relations::reference::item::ReferenceItem<$kit>;
            resolves: Resolves => crate::domain::relations::collections::relations::resolves::item::ResolvesItem<$kit>;
            scope: Scope => crate::domain::relations::collections::relations::scope::item::ScopeItem<$kit>;
            token_link: TokenLink => crate::inbound::use_cases::walk::readers::token_link::composition::TokenLinkItem<$kit>;
        }

        each_absent!(absent);
    };
}

impl<I: Instruments> ryo_language::SyntaxRenderer<PythonWalk<I>> for PythonWalk<I> {
    const SUPPORT: ryo_language::RenderSupport = ryo_language::RenderSupport::Supported;

    fn render(
        file: &mut PythonFile<
            '_,
            I,
            <PythonSemantics as SemanticProvider<I>>::Builder,
            <PythonSemantics as SemanticProvider<I>>::Nodes,
        >,
        request: RenderRequest<'_>,
        words: &mut Dictionary<I>,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(file.renderer.render_file(&file.syntax, &request, words))
    }
}

// The shared fills! expansion fixes the portless walk to PythonWalk<I>.
// Registered walks must lend the same builder and node reader types.
impl<I: Instruments> Fillers for PythonWalk<I> {
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.instruments
    }
    type File<'f>
        = PythonFile<
        'f,
        I,
        <PythonSemantics as SemanticProvider<I>>::Builder,
        <PythonSemantics as SemanticProvider<I>>::Nodes,
    >
    where
        Self: 'f;

    type Renderer = Self;

    python_fillers_body!(with_direct, I);

    absent! {
        brace_format_field: BraceFormatField => NotYetRead;
        brace_format_parse: BraceFormatParse => NotYetRead;
        format_field: FormatField => NotYetRead;
        format_parse: FormatParse => NotYetRead;
        format_specification: FormatSpecification => NotYetRead;
        literal_expression_parse: LiteralExpressionParse => NotYetRead;
        raw_format_field: RawFormatField => NotYetRead;
        raw_format_segment: RawFormatSegment => NotYetRead;
    }

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        completeness_of(file.syntax.completeness)
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        coverage_without_ports(relation)
    }

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        fills_are_complete_of(file.syntax.completeness, file.target)
    }

    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Provider(|file, request, out| {
            let mut results = Vec::with_capacity(request.relations.len());
            for (idx, relation) in request.relations.iter().enumerate() {
                if **relation == INDENT_REGION {
                    if let Some(sink) = out.get_mut(idx) {
                        results.push(Ok(file.indentation.fill(
                            &file.syntax,
                            &mut file.buffers.regions,
                            &mut file.buffers.open_regions,
                            request.words,
                            *sink,
                        )));
                    } else {
                        results.push(Err(WalkError::Unsupported));
                    }
                } else {
                    results.push(Err(WalkError::Unsupported));
                }
            }
            results
        })
    }

    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::Absent
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        spells_of(kind)
    }

    fn vocabulary(&self) -> WalkVocabulary {
        vocabulary_of(
            kind_names(&self.instruments),
            LabelsService.vocabulary(&self.instruments).names(),
        )
    }
}

impl<S, N, I, B, F, L, A, E>
    ryo_language::SyntaxRenderer<ProviderWalk<WalkPorts<S, N, I, B, F, L, A, E>>>
    for ProviderWalk<WalkPorts<S, N, I, B, F, L, A, E>>
where
    E: crate::domain::fact_notes::interface::FactNotesServicePort,
    A: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I> + 'static,
    N: NotesPort + 'static,
    I: Instruments,
    B: BraceFormatPort,
    F: FormatSyntaxPort,
    L: LiteralExpressionPort,
{
    const SUPPORT: ryo_language::RenderSupport = ryo_language::RenderSupport::Supported;

    fn render(
        file: &mut PythonWalkFile<
            '_,
            WalkNotes<N, E>,
            B,
            F,
            L,
            I,
            <PythonSemantics as SemanticProvider<I>>::Builder,
            <PythonSemantics as SemanticProvider<I>>::Nodes,
        >,
        request: RenderRequest<'_>,
        words: &mut Dictionary<I>,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(with_python_file(file, |target| {
            target.renderer.render_file(&target.syntax, &request, words)
        }))
    }
}

impl<S, N, I, B, F, L, A, E> Fillers for ProviderWalk<WalkPorts<S, N, I, B, F, L, A, E>>
where
    E: crate::domain::fact_notes::interface::FactNotesServicePort,
    A: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I> + 'static,
    N: NotesPort + 'static,
    I: Instruments,
    B: BraceFormatPort,
    F: FormatSyntaxPort,
    L: LiteralExpressionPort,
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.ports.instruments
    }
    type File<'f>
        = PythonWalkFile<
        'f,
        WalkNotes<N, E>,
        B,
        F,
        L,
        I,
        <PythonSemantics as SemanticProvider<I>>::Builder,
        <PythonSemantics as SemanticProvider<I>>::Nodes,
    >
    where
        Self: 'f;

    type Renderer = Self;

    python_fillers_body!(with_python_file, I);

    fn brace_format_parse(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::BraceFormatParse as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.brace_format;
        with_python_file(file, |target| {
            BraceFormatReader {
                port,
                nodes: &self.direct().nodes,
            }
            .fill_parse(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn brace_format_field(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::BraceFormatField as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.brace_format;
        with_python_file(file, |target| {
            BraceFormatReader {
                port,
                nodes: &self.direct().nodes,
            }
            .fill_field(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn format_parse(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::FormatParse as RelationsItem>::Row>,
    ) -> Fill {
        let reader = FormatReader::new(
            file.format_syntax,
            &self.ports.instruments,
            &self.direct().nodes,
        );
        with_python_file(file, |target| {
            reader.fill_parse(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn format_field(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::FormatField as RelationsItem>::Row>,
    ) -> Fill {
        let reader = FormatReader::new(
            file.format_syntax,
            &self.ports.instruments,
            &self.direct().nodes,
        );
        with_python_file(file, |target| {
            reader.fill_field(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn format_specification(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::FormatSpecification as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.brace_format;
        with_python_file(file, |target| {
            FormatSpecificationReader {
                nodes: &self.direct().nodes,
                port,
                writer: &self.ports.fstrings,
            }
            .fill_spec(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn literal_expression_parse(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::LiteralExpressionParse as RelationsItem>::Row>,
    ) -> Fill {
        let reader = LiteralExpressionReader::new(
            file.literal_expression,
            &self.ports.instruments,
            &self.direct().nodes,
            &self.direct().literals,
        );
        with_python_file(file, |target| {
            reader.fill_parse(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn raw_format_segment(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        demand: &Demand,
        rows: &mut impl Rows<<ryo_language::RawFormatSegment as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.format_syntax;
        with_python_file(file, |target| {
            RawFormatReader {
                port,
                nodes: &self.direct().nodes,
                literals: &self.direct().literals,
            }
            .fill_segment(target, words, demand, rows)
        })
    }

    fn raw_format_field(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary<I>,
        _demand: &Demand,
        rows: &mut impl Rows<<ryo_language::RawFormatField as RelationsItem>::Row>,
    ) -> Fill {
        let port = file.format_syntax;
        with_python_file(file, |target| {
            RawFieldReader {
                nodes: &self.direct().nodes,
                literals: &self.direct().literals,
                port,
                instruments: &self.ports.instruments,
            }
            .fill_field(target, words, rows);
        });
        Fill::Written(FillExtent::Whole)
    }

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        completeness_of(file.ast.completeness)
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        coverage_of(relation)
    }

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        fills_are_complete_of(file.ast.completeness, file.target)
    }

    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Provider(|file, request, out| {
            if !request.relations.iter().any(|rel| **rel == INDENT_REGION) {
                return request
                    .relations
                    .iter()
                    .map(|_| Err(WalkError::Unsupported))
                    .collect();
            }
            let indentation = file.indentation;
            with_python_file(file, |target| {
                let mut results = Vec::with_capacity(request.relations.len());
                for (idx, relation) in request.relations.iter().enumerate() {
                    if **relation == INDENT_REGION {
                        if let Some(sink) = out.get_mut(idx) {
                            results.push(Ok(indentation.fill(
                                &target.syntax,
                                &mut target.buffers.regions,
                                &mut target.buffers.open_regions,
                                request.words,
                                *sink,
                            )));
                        } else {
                            results.push(Err(WalkError::Unsupported));
                        }
                    } else {
                        results.push(Err(WalkError::Unsupported));
                    }
                }
                results
            })
        })
    }

    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::FromSource(|file, tree, bytes, out| {
            let notes = file.notes;
            with_python_file(file, |target| {
                let note = notes.facts.noted_walk(&target.syntax, tree, bytes);
                notes.codec.write(&note, out);
            });
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        spells_of(kind)
    }

    fn vocabulary(&self) -> WalkVocabulary {
        vocabulary_of(
            kind_names(&self.ports.instruments),
            LabelsService.vocabulary(&self.ports.instruments).names(),
        )
    }
}
