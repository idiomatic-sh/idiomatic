//! The `walk` use case: implements `ryo_language::walk::interface::WalkUseCase`, says which files
//! are HTML, drives the syntax port into the `FileTreeWriter`, and lends the walked file to the
//! caller's `FileVisit`.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{HtmlFile, HtmlScratch, HtmlWalk};
use crate::domain::language::constants::SKIPS;
use crate::domain::language::service::reads;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::SyntaxSource;
use crate::types::HtmlPoint;
use ryo_language::walk::interface::{WalkScratch, WalkUseCase};
use ryo_language::{
    Connection as _, ConnectionService, Count, Expansions, FileFacts, FileRelation, FileTreeWriter,
    FileVisit, Instruments, OptionalCapability, ParseConfigurationIdentity, PointName, ProjectUse,
    Recognition, Relation, SkippedDirectory, SourcePath, SourceWords, UnknownName, WalkError,
    WalkRequest,
};
use strum::EnumCount as _;

/// Collaborators injected into the HTML walk use case.
#[derive(Debug)]
pub(crate) struct WalkPorts<S, I> {
    /// Syntax parser adapter.
    pub(crate) syntax: S,
    /// Measuring kit injected at link time.
    pub(crate) instruments: I,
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

impl<S, I> WalkUseCase for HtmlWalk<WalkPorts<S, I>>
where
    S: SyntaxPort + 'static,
    I: Instruments,
{
    type Scratch = HtmlScratch;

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
        reads(path)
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
        tree: &mut FileTreeWriter<'_>,
        scratch: &mut HtmlScratch,
        visit: &mut impl FileVisit,
    ) -> Result<(), WalkError> {
        let bytes = <&[u8]>::from(request.source);
        {
            let start = self
                .ports
                .instruments
                .enter(PointName::from(HtmlPoint::WalkSyntax));
            let syntax_result = self
                .ports
                .syntax
                .read(SyntaxSource(bytes), request.path, tree);
            self.ports.instruments.leave(start, &[]);
            syntax_result?;
        }
        let finished_tree = {
            let start = self
                .ports
                .instruments
                .enter(PointName::from(HtmlPoint::WalkFinished));
            let built = ryo_language::finished(tree);
            self.ports.instruments.leave(start, &[]);
            built
        };
        let mut file = HtmlFile {
            tree: finished_tree,
            source: request.source,
            file: request.file,
            line_starts: &mut scratch.line_starts,
            text_scratch: &mut scratch.text_scratch,
        };
        let mut source =
            ConnectionService.file_source::<Self, I>(&mut file, &self.ports.instruments);
        visit.visit(FileFacts {
            tree: finished_tree,
            source: request.source,
            file: request.file,
            path: request.path,
            facts: &mut source,
        });
        Ok(())
    }
}
