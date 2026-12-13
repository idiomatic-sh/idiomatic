//! The `walk` use case: implements `ryo_language::walk::interface::WalkUseCase`, says which files
//! are HTML, drives the syntax port into the `FileTreeWriter`, and lends the walked file to the
//! caller's `ParsedVisit`.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::HtmlScratch;
use crate::domain::language::constants::SKIPS;
use crate::domain::language::interface::LanguageServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::SyntaxSource;
use crate::types::HtmlPoint;
use ryo_language::walk::interface::{WalkScratch, WalkUseCase};
use ryo_language::{
    Count, Expansions, FileRelation, FileTreeWriter, Instruments, OptionalCapability,
    ParseConfigurationIdentity, ParsedFile, ParsedVisit, PointName, ProjectUse, Recognition,
    Relation, SkippedDirectory, SourcePath, SourceWords, UnknownName, WalkError, WalkRequest,
};
use strum::EnumCount as _;

/// HTML walk with the ports and relation dispatcher selected during registration.
#[derive(Debug)]
pub(crate) struct HtmlWalk<P, I, D> {
    /// Dispatch for the relation items of this worker.
    pub(crate) fills: D,
    /// The ports the walk calls.
    pub(crate) ports: P,
    /// Measures syntax reads, vocabulary construction, and relation dispatch.
    pub(crate) instruments: I,
}

/// Collaborators injected into the HTML walk use case.
#[derive(Debug)]
pub(crate) struct WalkPorts<S, L, O, K> {
    /// Vocabulary bound to this worker.
    pub(crate) vocabulary: K,
    /// Native file recognition, bound at provider construction.
    pub(crate) language: L,
    /// Syntax parser adapter.
    pub(crate) syntax: S,
    /// Opens a finished DOM for the visitor.
    pub(crate) views: O,
}

/// Maximum line-start offset capacity retained in `HtmlScratch` across files.
const SOFT_CAP_LINE_STARTS: usize = 4_096;

/// Maximum text scratch byte capacity retained in `HtmlScratch` across files (`16 KiB`).
const SOFT_CAP_TEXT_BYTES: usize = 16 * 1024;

impl WalkScratch for HtmlScratch {
    fn reset_after_file(&mut self) {
        let Self {
            line_starts,
            text_scratch,
        } = self;
        line_starts.clear();
        if line_starts.capacity() > SOFT_CAP_LINE_STARTS {
            line_starts.shrink_to(SOFT_CAP_LINE_STARTS);
        }
        text_scratch.0.clear();
        if text_scratch.0.capacity() > SOFT_CAP_TEXT_BYTES {
            text_scratch.0.shrink_to(SOFT_CAP_TEXT_BYTES);
        }
    }
}

impl<S, L: LanguageServicePort, O: FileView<Instruments = I>, I, D, K> WalkUseCase
    for HtmlWalk<WalkPorts<S, L, O, K>, I, D>
where
    Self: for<'f> ryo_language::Fillers<
            Instruments = I,
            File<'f> = crate::domain::file_view::types::HtmlFile<'f, I>,
        >,
    S: SyntaxOutboundPort + 'static,
    I: Instruments,
{
    type Scratch = HtmlScratch;
    fn reset_after_file(&self, scratch: &mut Self::Scratch) {
        scratch.reset_after_file();
    }

    const KIND_COUNT: Count = ryo_language::count_from_le_bytes(
        (Node::COUNT + Token::COUNT + Extra::COUNT).to_le_bytes(),
    );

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

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }

    fn walk(
        &self,
        request: WalkRequest<'_>,
        tree: &mut FileTreeWriter<'_, I>,
        scratch: &mut HtmlScratch,
        visit: &mut impl ParsedVisit<Self>,
    ) -> Result<(), WalkError> {
        let bytes = <&[u8]>::from(request.source);
        {
            let start = self
                .instruments
                .enter(PointName::from(HtmlPoint::WalkSyntax));
            let syntax_result = self
                .ports
                .syntax
                .read(SyntaxSource(bytes), request.path, tree);
            self.instruments.leave(start, &[]);
            syntax_result?;
        }
        let mut file = self.ports.views.open(tree, &request, scratch);
        let finished_tree = file.tree;
        visit.visit(ParsedFile {
            tree: finished_tree,
            source: request.source,
            file: request.file,
            path: request.path,
            state: &mut file,
        });
        Ok(())
    }
}
