//! The provider recognizes HTML files. The walk use case builds the syntax tree
//! and lends the parsed file to `ParsedVisitServicePort`.
use super::readers::fills::interface::FillsServicePort;
use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::{FileViewReadServicePort as _, FileViewServicePort};
use crate::domain::file_view::types::{HtmlFile, HtmlScratch};
use crate::domain::language::constants::SKIPS;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::types::HtmlPoint;
use ryo_language::AbsenceCause;
use ryo_language::Count;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Expansions;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::KindBits;
use ryo_language::NameText;
use ryo_language::OptionalCapability;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort as Rows;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::TextCarriage;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::UnknownName;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::fillers::interface::FileNotes;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort;
use ryo_language::connection::concepts::fillers::interface::NamedFills;
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::ParseConfigurationIdentity;
use ryo_language::connection::concepts::vocabulary::types::SkippedDirectory;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FileCompleteness;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::Fill;
use ryo_language::connection::types::FillCompleteness;
use ryo_language::connection::types::ProjectUse;
use ryo_language::connection::types::Recognition;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as _;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort as SyntaxOutboundPort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as WalkUseCase;
use strum::EnumCount as _;

/// Collaborators injected into the HTML walk use case.
#[derive(Debug)]
pub(super) struct WalkPorts<S, I, L, R, F, G, B>
where
    I: Instruments,
{
    /// Reader-local buffer policy selected by the provider.
    pub(super) buffers: B,
    /// Native file recognition, bound at provider construction.
    pub(super) language: L,
    /// Syntax parser adapter.
    pub(super) syntax: S,
    /// Measuring kit injected at link time.
    pub(super) instruments: I,
    /// File views selected by the provider.
    pub(super) views: F,
    /// Vocabulary and storage conventions selected at worker creation.
    pub(super) grammar: G,
    /// Coverage and dispatch for the worker's typed relation readers.
    pub(super) fills: R,
}

/// Worker shared by the visits of one reader.
pub(super) struct WalkProviderService<P> {
    /// Parser, language policy, file views and fills selected at construction.
    ports: P,
}

impl<P> WalkProviderService<P> {
    /// Retain the selected worker dependencies across files.
    #[must_use = "the worker owns its bound ports"]
    pub(super) const fn new(ports: P) -> Self {
        Self { ports }
    }
}

impl<S, I, L, R, F, G, B, Q> WalkProviderServicePort
    for WalkProviderService<WalkPorts<S, I, L, R, F, G, B>>
where
    R: FillsServicePort<I>,
    F: FileViewServicePort<I> + Send + Sync + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    G: SyntaxServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I, Scratch = ()>,
    Q: BuffersServicePort,
    B: Fn(I, HtmlScratch) -> Q + Send + Sync + 'static,
    I: Instruments,
{
    type Scratch = Q;
    fn parser_scratch(&self) -> Self::Scratch {
        (self.ports.buffers)(
            self.ports.instruments.clone(),
            HtmlScratch {
                parser: self.ports.syntax.scratch(),
                ..HtmlScratch::default()
            },
        )
    }
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<'a, Tree, Self, V>;

    const KIND_COUNT: Count = Count(Node::COUNT + Token::COUNT + Extra::COUNT);

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from(NO_CONFIGURATION)
    }

    fn includes_expansions(&self, relation: Relation) -> Expansions {
        match relation {
            Relation::SourceLocation => Expansions::Included,
            Relation::AnalyzedSource
            | Relation::Annotates
            | Relation::AnnotationEvaluation
            | Relation::Assigns
            | Relation::AttributePath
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
            | Relation::Directive
            | Relation::DocumentLink
            | Relation::EmbeddedExpression
            | Relation::Entry
            | Relation::ExpressionShape
            | Relation::ExpressionType
            | Relation::FilePackage
            | Relation::FilesystemExecutable
            | Relation::FilesystemFile
            | Relation::FilesystemLine
            | Relation::FilesystemLineCount
            | Relation::FilesystemReadFailure
            | Relation::FlowBlock
            | Relation::FlowEdge
            | Relation::FlowMember
            | Relation::FlowStep
            | Relation::FormatField
            | Relation::FormatParse
            | Relation::FormatSpecification
            | Relation::Function
            | Relation::FunctionTerminal
            | Relation::Identifier
            | Relation::ImplBlock
            | Relation::ImplicitSymbol
            | Relation::Inherits
            | Relation::InterpolatedStringLiteral
            | Relation::LanguageTarget
            | Relation::LiteralExpressionParse
            | Relation::LiteralProperties
            | Relation::LookupScope
            | Relation::ManifestDiagnostic
            | Relation::Mapping
            | Relation::ModuleIdentity
            | Relation::NumericLiteral
            | Relation::PackageDependency
            | Relation::Parameter
            | Relation::PatternChild
            | Relation::PatternParse
            | Relation::PatternSyntax
            | Relation::ProjectNamespaceMembership
            | Relation::Prose
            | Relation::QualifiedName
            | Relation::RawFormatField
            | Relation::RawFormatSegment
            | Relation::Reference
            | Relation::Resolves
            | Relation::Scope
            | Relation::SemanticChild
            | Relation::SemanticSyntax
            | Relation::SequenceElement
            | Relation::SourceDependency
            | Relation::StandardLibraryImport
            | Relation::StaticCall
            | Relation::StaticImport
            | Relation::StringLiteral
            | Relation::SyntaxChild
            | Relation::SyntaxError
            | Relation::SyntaxTree
            | Relation::TokenLink
            | Relation::TypeBound
            | Relation::Visibility
            | Relation::WorkspaceMember => Expansions::Excluded,
        }
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }

    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        self.ports.language.recognizes(path)
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        SKIPS
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

/// Walks a file with the provider and the caller's borrowed state.
pub(super) struct WalkUseCaseImpl<'a, Tree: TreeRead, W: WalkProviderServicePort, V> {
    /// Language services shared across files.
    provider: &'a W,
    /// Destination for the file's syntax tree.
    tree: &'a mut Tree,
    /// Reusable per-file working storage.
    scratch: &'a mut W::Scratch,
    /// Consumer of the completed tree and parsed model.
    visit: &'a mut V,
}

impl<'a, Tree: TreeRead, W: WalkProviderServicePort, V>
    From<(&'a W, &'a mut Tree, &'a mut W::Scratch, &'a mut V)> for WalkUseCaseImpl<'a, Tree, W, V>
{
    fn from(
        (provider, tree, scratch, visit): (&'a W, &'a mut Tree, &'a mut W::Scratch, &'a mut V),
    ) -> Self {
        Self {
            provider,
            tree,
            scratch,
            visit,
        }
    }
}

impl<S, I, L, R, F, G, B, Q, V, Tree> WalkUseCase
    for WalkUseCaseImpl<'_, Tree, WalkProviderService<WalkPorts<S, I, L, R, F, G, B>>, V>
where
    Tree: TreeRead,
    R: FillsServicePort<I>,
    F: FileViewServicePort<I> + Send + Sync + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    G: SyntaxServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I, Scratch = ()>,
    Q: BuffersServicePort,
    B: Fn(I, HtmlScratch) -> Q + Send + Sync + 'static,
    I: Instruments,
    V: ParsedVisitServicePort<WalkProviderService<WalkPorts<S, I, L, R, F, G, B>>>,
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let provider = self.provider;
        let tree = &mut *self.tree;
        let scratch = self.scratch.state();
        {
            let start = provider
                .ports
                .instruments
                .enter(PointName::from(HtmlPoint::WalkSyntax));
            let syntax_result =
                S::Reader::from((&provider.ports.syntax, tree, &mut scratch.parser)).read(&request);
            provider.ports.instruments.leave(start, &[]);
            syntax_result?;
        }
        let (finished_tree, mut file) = {
            let _finish = provider
                .ports
                .instruments
                .span(PointName::from(HtmlPoint::WalkFinished));
            let table = tree.finished().as_ref();
            (
                table,
                F::Reader::from((&provider.ports.views, scratch)).open(table, &request),
            )
        };
        self.visit.visit(ParsedFile {
            tree: finished_tree,
            request,
            model: &mut file,
        });
        Ok(())
    }
}

/// Forward supported catalog requests through the typed readers selected for this worker.
macro_rules! forward {
    ($( $module:ident: $relation:ident; )*) => {
        $(
            fn $module(
                &self,
                file: &mut Self::File<'_>,
                words: &mut ryo_language::Dictionary,
                demand: &ryo_language::Demand,
                rows: &mut impl Rows<<ryo_language::$relation as ryo_language::RelationsItem>::Row>,
            ) -> Fill {
                self.ports.fills.$module(file, words, demand, rows)
            }
        )*
    };
}

/// Generates absent `Fillers` methods returning the relation's static `AbsenceCause`.
macro_rules! absent {
    ($( $module:ident: $relation:ident => $cause:ident; )*) => {
        $(
            fn $module(
                &self,
                _file: &mut Self::File<'_>,
                _words: &mut Dictionary,
                _demand: &Demand,
                _rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                Fill::Absent(AbsenceCause::$cause)
            }
        )*
    };
}

impl<S, I, L, R, F, G, B, Q> FillersServicePort
    for WalkProviderService<WalkPorts<S, I, L, R, F, G, B>>
where
    I: Instruments,
    S: SyntaxOutboundPort<I, Scratch = ()>,
    Q: BuffersServicePort,
    B: Fn(I, HtmlScratch) -> Q + Send + Sync + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    G: SyntaxServicePort + Send + Sync + 'static,
    R: FillsServicePort<I>,
    F: FileViewServicePort<I> + Send + Sync + 'static,
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.ports.instruments
    }
    type File<'f>
        = HtmlFile<'f>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;

    each_reader!(forward);

    absent! {
        analyzed_source: AnalyzedSource => NoManifests;
        annotates: Annotates => NoSuchConstruct;
        annotation_evaluation: AnnotationEvaluation => NotYetRead;
        assigns: Assigns => NoSuchConstruct;
        attribute_path: AttributePath => NotYetRead;
        binding_event: BindingEvent => NotYetRead;
        binding_read: BindingRead => NotYetRead;
        binding_resolution: BindingResolution => NotYetRead;
        binding_shadow: BindingShadow => NotYetRead;
        binding_use: BindingUse => NotYetRead;
        brace_format_field: BraceFormatField => NotYetRead;
        brace_format_parse: BraceFormatParse => NotYetRead;
        bytes_literal: BytesLiteral => NotYetRead;
        call_argument: CallArgument => NoSuchConstruct;
        compiler_feature: CompilerFeature => NotYetRead;
        constant_key: ConstantKey => NotYetRead;
        decorates: Decorates => NoSuchConstruct;
        directive: Directive => NoSuchConstruct;
        document_link: DocumentLink => NotYetRead;
        embedded_expression: EmbeddedExpression => NotYetRead;
        entry: Entry => NoSuchConstruct;
        expression_shape: ExpressionShape => NotYetRead;
        expression_type: ExpressionType => NotYetRead;
        file_package: FilePackage => NoManifests;
        filesystem_executable: FilesystemExecutable => NotYetRead;
        filesystem_file: FilesystemFile => NotYetRead;
        filesystem_line: FilesystemLine => NotYetRead;
        filesystem_line_count: FilesystemLineCount => NotYetRead;
        filesystem_read_failure: FilesystemReadFailure => NotYetRead;
        flow_block: FlowBlock => NotYetRead;
        flow_edge: FlowEdge => NotYetRead;
        flow_member: FlowMember => NotYetRead;
        flow_step: FlowStep => NotYetRead;
        format_field: FormatField => NotYetRead;
        format_parse: FormatParse => NotYetRead;
        format_specification: FormatSpecification => NotYetRead;
        function: Function => NoSuchConstruct;
        function_terminal: FunctionTerminal => NotYetRead;
        identifier: Identifier => NotYetRead;
        impl_block: ImplBlock => NotYetRead;
        implicit_symbol: ImplicitSymbol => NotYetRead;
        inherits: Inherits => NoSuchConstruct;
        interpolated_string_literal: InterpolatedStringLiteral => NotYetRead;
        language_target: LanguageTarget => NotYetRead;
        literal_expression_parse: LiteralExpressionParse => NotYetRead;
        literal_properties: LiteralProperties => NotYetRead;
        lookup_scope: LookupScope => NotYetRead;
        manifest_diagnostic: ManifestDiagnostic => NoManifests;
        mapping: Mapping => NoSuchConstruct;
        module_identity: ModuleIdentity => NoManifests;
        numeric_literal: NumericLiteral => NotYetRead;
        package_dependency: PackageDependency => NoManifests;
        parameter: Parameter => NoSuchConstruct;
        pattern_child: PatternChild => NotYetRead;
        pattern_parse: PatternParse => NotYetRead;
        pattern_syntax: PatternSyntax => NotYetRead;
        project_namespace_membership: ProjectNamespaceMembership => NoManifests;
        qualified_name: QualifiedName => NotYetRead;
        raw_format_field: RawFormatField => NotYetRead;
        raw_format_segment: RawFormatSegment => NotYetRead;
        resolves: Resolves => NoSuchConstruct;
        sequence_element: SequenceElement => NoSuchConstruct;
        source_dependency: SourceDependency => NoManifests;
        standard_library_import: StandardLibraryImport => NotYetRead;
        static_call: StaticCall => NoSuchConstruct;
        static_import: StaticImport => NoSuchConstruct;
        token_link: TokenLink => NotYetRead;
        type_bound: TypeBound => NotYetRead;
        visibility: Visibility => NoSuchConstruct;
        workspace_member: WorkspaceMember => NoManifests;
    }

    fn completeness(&self, file: &Self::File<'_>) -> FileCompleteness {
        // Every diagnostic of the parser says its syntax was recovered, and a recovered tree leaves its token stream in part too.
        let wholeness = if usize::from(FileSummary::from(file.tree).errors) == 0 {
            SyntaxCompleteness::Complete
        } else {
            SyntaxCompleteness::Incomplete
        };
        FileCompleteness {
            syntax: wholeness,
            lexical: wholeness,
        }
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        self.ports.fills.coverage(relation)
    }

    fn fills_are_complete(&self, file: &Self::File<'_>) -> FillCompleteness {
        if self.completeness(file).syntax == SyntaxCompleteness::Complete {
            FillCompleteness::Complete
        } else {
            FillCompleteness::Incomplete
        }
    }

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    fn notes(&self) -> FileNotes<Self> {
        FileNotes::Absent
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        // The tokens and extras of the file, and the properties the tree holds as leaves of their own: each has its text for a word.
        match syntax_types::kind_of(kind) {
            Kind::Token(_)
            | Kind::Extra(_)
            | Kind::Node(
                Node::Name
                | Node::Namespace
                | Node::Prefix
                | Node::Value
                | Node::PublicId
                | Node::SystemId
                | Node::DocumentMode,
            ) => TextCarriage::Carries,
            Kind::Node(
                Node::SourceFile
                | Node::Document
                | Node::DocumentType
                | Node::Element
                | Node::Attribute
                | Node::Text
                | Node::Comment
                | Node::DocumentFragment,
            ) => TextCarriage::Omitted,
        }
    }

    fn vocabulary(&self) -> WalkVocabulary {
        self.ports.grammar.vocabulary()
    }
}
