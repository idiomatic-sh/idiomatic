//! The provider recognizes Markdown files. The walk use case builds the syntax tree
//! and lends the parsed file to `ParsedVisitServicePort`.

use super::readers::fills::interface::FillsServicePort;
use crate::domain::extras::types::Extra;

use crate::domain::file_view::interface::FileViewReadServicePort as _;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::file_view::types::{MarkdownFile, MarkdownScratch, PendingCarry};
use crate::domain::language::constants::SKIPS;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::syntax::service::{field_name, fields, kind_names, kind_of};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::types::MarkdownPoint;
use ryo_language::walk::interface::LanguageServicePort;
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort as _};
use ryo_language::walk::interface::{WalkProviderServicePort, WalkScratch, WalkUseCase};
use ryo_language::{
    AbsenceCause, Coverage, Demand, Dictionary, FieldNames, FileCompleteness, Fill,
    FillCompleteness, Fillers, FixedNames, KindBits, NoSyntaxRenderer, RelationsItem, Rows,
    SyntaxCompleteness, TextCarriage, TreeText as _, WalkVocabulary,
};
use ryo_language::{
    Count, Expansions, FileRelation, FileTreeWriter, Instruments, OptionalCapability,
    ParseConfigurationIdentity, ParsedFile, ParsedVisitServicePort, PointName, ProjectUse,
    Recognition, Relation, SkippedDirectory, SourcePath, SourceWords, UnknownName, WalkError,
    WalkRequest, count_from_le_bytes,
};
use strum::EnumCount as _;

/// Collaborators injected into the Markdown walk use case.
#[derive(Debug)]
pub(super) struct WalkPorts<S, I, L, F, R>
where
    I: Instruments,
{
    /// Native file recognition, bound at provider construction.
    pub(super) language: L,
    /// Syntax parser adapter.
    pub(super) syntax: S,
    /// Measuring kit injected at link time.
    pub(super) instruments: I,
    /// File views selected by the provider.
    pub(super) views: F,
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

/// Maximum decoded-token map capacity retained in `MarkdownScratch` across files.
const SOFT_CAP_DECODINGS: usize = 2_048;

/// Maximum decoded-text byte capacity retained in `MarkdownScratch` across files (`16 KiB`).
const SOFT_CAP_DECODED_BYTES: usize = 16 * 1024;

/// Maximum line-start offset capacity retained in `MarkdownScratch` across files.
const SOFT_CAP_LINE_STARTS: usize = 4_096;

/// Maximum section and stack vector capacity retained in `MarkdownScratch` across files.
const SOFT_CAP_STACKS: usize = 512;

/// Maximum scratch text byte capacity retained in `MarkdownScratch` across files (`4 KiB`).
const SOFT_CAP_TEXT_BYTES: usize = 4 * 1024;

/// Clears `vec` and shrinks it back to `cap` when oversized.
#[inline]
fn clear_and_shrink_vec<T>(vec: &mut Vec<T>, cap: Count) {
    let limit = usize::from(cap);
    vec.clear();
    if vec.capacity() > limit {
        vec.shrink_to(limit);
    }
}

impl WalkScratch for MarkdownScratch {
    fn reset_after_file(&mut self) {
        self.parser.decodings.places.clear();
        if self.parser.decodings.places.capacity() > SOFT_CAP_DECODINGS {
            self.parser.decodings.places.shrink_to(SOFT_CAP_DECODINGS);
        }
        self.parser.decodings.text.0.clear();
        if self.parser.decodings.text.0.capacity() > SOFT_CAP_DECODED_BYTES {
            self.parser
                .decodings
                .text
                .0
                .shrink_to(SOFT_CAP_DECODED_BYTES);
        }
        let stacks_cap = Count::from(SOFT_CAP_STACKS);
        clear_and_shrink_vec(&mut self.parser.walk.open, stacks_cap);
        clear_and_shrink_vec(&mut self.parser.walk.sections, stacks_cap);
        clear_and_shrink_vec(&mut self.parser.walk.numbered_open, stacks_cap);
        clear_and_shrink_vec(&mut self.parser.walk.definitions, stacks_cap);
        for buf in [
            &mut self.parser.walk.definition_labels.0,
            &mut self.parser.walk.pending_text.0,
            &mut self.text.0,
            &mut self.target_joined.0,
        ] {
            buf.clear();
            if buf.capacity() > SOFT_CAP_TEXT_BYTES {
                buf.shrink_to(SOFT_CAP_TEXT_BYTES);
            }
        }
        self.parser.walk.pending_state = PendingCarry::Empty;
        clear_and_shrink_vec(&mut self.sections.0, stacks_cap);
        clear_and_shrink_vec(&mut self.target_parts, stacks_cap);
        clear_and_shrink_vec(&mut self.line_starts, Count::from(SOFT_CAP_LINE_STARTS));
    }
}

impl<S, I, L, F, R> WalkProviderServicePort for WalkProviderService<WalkPorts<S, I, L, F, R>>
where
    F: FileViewServicePort<I>,
    R: FillsServicePort<I>,
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch> + 'static,
    I: Instruments,
{
    type Scratch = MarkdownScratch;
    type UseCase<'a, 'tree: 'a, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<'a, 'tree, Self, V>;

    const KIND_COUNT: Count =
        count_from_le_bytes((Node::COUNT + Token::COUNT + Extra::COUNT).to_le_bytes());

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from(NO_CONFIGURATION)
    }

    fn includes_expansions(&self, relation: Relation) -> Expansions {
        // The engine's reader of a file tree covers every element, including embedded ones: it answers source-location.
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

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

/// Walks a file with the provider and the caller's borrowed state.
pub(super) struct WalkUseCaseImpl<'a, 'tree, W: WalkProviderServicePort, V> {
    /// Language services shared across files.
    provider: &'a W,
    /// Destination for the file's syntax tree.
    tree: &'a mut FileTreeWriter<'tree, W::Instruments>,
    /// Reusable per-file working storage.
    scratch: &'a mut W::Scratch,
    /// Consumer of the completed tree and parsed model.
    visit: &'a mut V,
}

impl<'a, 'tree, W: WalkProviderServicePort, V>
    From<(
        &'a W,
        &'a mut FileTreeWriter<'tree, W::Instruments>,
        &'a mut W::Scratch,
        &'a mut V,
    )> for WalkUseCaseImpl<'a, 'tree, W, V>
{
    fn from(
        (provider, tree, scratch, visit): (
            &'a W,
            &'a mut FileTreeWriter<'tree, W::Instruments>,
            &'a mut W::Scratch,
            &'a mut V,
        ),
    ) -> Self {
        Self {
            provider,
            tree,
            scratch,
            visit,
        }
    }
}

impl<S, I, L, F, R, V> WalkUseCase
    for WalkUseCaseImpl<'_, '_, WalkProviderService<WalkPorts<S, I, L, F, R>>, V>
where
    F: FileViewServicePort<I>,
    R: FillsServicePort<I>,
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch> + 'static,
    I: Instruments,
    V: ParsedVisitServicePort<WalkProviderService<WalkPorts<S, I, L, F, R>>>,
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let provider = self.provider;
        let tree = &mut *self.tree;
        let scratch = &mut *self.scratch;
        {
            let start = provider
                .ports
                .instruments
                .enter(PointName::from(MarkdownPoint::WalkSyntax));
            let answer = S::Reader::from((&provider.ports.syntax, &mut *tree, &mut scratch.parser))
                .read(&request);
            provider.ports.instruments.leave(start, &[]);
            answer?;
        }
        let mut file = {
            let _finish = provider
                .ports
                .instruments
                .span(PointName::from(MarkdownPoint::WalkFinished));
            F::Reader::from((&provider.ports.views, scratch))
                .open(ryo_language::finished(tree), &request)
        };
        let table = file.syntax.table;
        self.visit.visit(ParsedFile {
            tree: table,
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
                words: &mut ryo_language::Dictionary<I>,
                demand: &ryo_language::Demand,
                rows: &mut impl ryo_language::Rows<<ryo_language::$relation as ryo_language::RelationsItem>::Row>,
            ) -> ryo_language::Fill {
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
                _words: &mut Dictionary<I>,
                _demand: &Demand,
                _rows: &mut impl Rows<<ryo_language::$relation as RelationsItem>::Row>,
            ) -> Fill {
                Fill::Absent(AbsenceCause::$cause)
            }
        )*
    };
}

impl<S, I, L, F, R> Fillers for WalkProviderService<WalkPorts<S, I, L, F, R>>
where
    I: Instruments,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch> + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    F: FileViewServicePort<I>,
    R: FillsServicePort<I>,
{
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.ports.instruments
    }
    type File<'f>
        = MarkdownFile<'f, I>
    where
        Self: 'f;

    type Renderer = NoSyntaxRenderer;

    each_reader!(forward);

    absent! {
        analyzed_source: AnalyzedSource => NotYetRead;
        annotates: Annotates => NoSuchConstruct;
        annotation_evaluation: AnnotationEvaluation => NotYetRead;
        assigns: Assigns => NoSuchConstruct;
        attribute_path: AttributePath => NoSuchConstruct;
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
        manifest_diagnostic: ManifestDiagnostic => NotYetRead;
        mapping: Mapping => NoSuchConstruct;
        module_identity: ModuleIdentity => NotYetRead;
        numeric_literal: NumericLiteral => NotYetRead;
        package_dependency: PackageDependency => NotYetRead;
        parameter: Parameter => NoSuchConstruct;
        pattern_child: PatternChild => NotYetRead;
        pattern_parse: PatternParse => NotYetRead;
        pattern_syntax: PatternSyntax => NotYetRead;
        project_namespace_membership: ProjectNamespaceMembership => NotYetRead;
        qualified_name: QualifiedName => NoSuchConstruct;
        raw_format_field: RawFormatField => NotYetRead;
        raw_format_segment: RawFormatSegment => NotYetRead;
        resolves: Resolves => NoSuchConstruct;
        sequence_element: SequenceElement => NoSuchConstruct;
        source_dependency: SourceDependency => NotYetRead;
        standard_library_import: StandardLibraryImport => NotYetRead;
        static_call: StaticCall => NoSuchConstruct;
        static_import: StaticImport => NoSuchConstruct;
        token_link: TokenLink => NotYetRead;
        type_bound: TypeBound => NotYetRead;
        visibility: Visibility => NoSuchConstruct;
        workspace_member: WorkspaceMember => NotYetRead;
    }

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        let whole = if usize::from(file.syntax.table.syntax_error_count()) == 0 {
            SyntaxCompleteness::Complete
        } else {
            SyntaxCompleteness::Incomplete
        };
        FileCompleteness {
            syntax: whole,
            lexical: whole,
        }
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        self.ports.fills.coverage(relation)
    }

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        if Self::completeness(file).syntax == SyntaxCompleteness::Complete {
            FillCompleteness::Complete
        } else {
            FillCompleteness::Incomplete
        }
    }

    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }

    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::Absent
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        if matches!(
            kind_of(kind),
            Kind::Token(_)
                | Kind::Extra(
                    Extra::Markup
                        | Extra::TaskChecked
                        | Extra::TaskUnchecked
                        | Extra::InlineMath
                        | Extra::Math
                )
                | Kind::Node(
                    Node::Text
                        | Node::Html
                        | Node::InlineCode
                        | Node::Definition
                        | Node::Break
                        | Node::ThematicBreak
                        | Node::FootnoteReference
                )
        ) {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            kinds: kind_names(&self.ports.instruments),
            fields: FieldNames(fields().map(field_name).collect()),
            fixed: FixedNames(Vec::new()),
        }
    }
}
