//! The `walk` use case: implements `ryo_language::walk::interface::WalkUseCase`, says which files
//! are JSON/JSONC, drives the syntax port directly into `FileTreeWriter`, and lends the walked
//! file to the caller's `FileVisit`.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{JsonFile, JsonScratch, JsonSyntax, JsonWalk, Modelled};
use crate::domain::language::constants::SKIPS;
use crate::domain::language::service::{dialect, reads};
use crate::domain::model::interface::Model as _;
use crate::domain::model::service::ModelService;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::SyntaxSource;
use crate::types::JsonPoint;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    Connection as _, ConnectionService, Count, Expansions, FileFacts, FileRelation, FileTreeWriter,
    FileVisit, Instruments, LanguageNaming, OptionalCapability, ParseConfigurationIdentity,
    PointName, ProjectUse, Recognition, Relation, RelationNeeds, SkippedDirectory, SourcePath,
    SourceWords, UnknownName, WalkError, WalkRequest,
};
use strum::EnumCount as _;

/// Collaborators injected into the JSON walk use case.
#[derive(Debug)]
pub(crate) struct WalkPorts<S, I> {
    /// Syntax parser adapter.
    pub(crate) syntax: S,
    /// Measuring kit injected at link time.
    pub(crate) instruments: I,
}

impl<S, I> WalkUseCase for JsonWalk<WalkPorts<S, I>>
where
    S: SyntaxPort + 'static,
    I: Instruments,
{
    type Scratch = JsonScratch;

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

    fn recognizes(&self, path: SourcePath<'_>, _naming: LanguageNaming) -> Recognition {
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
        _needs: RelationNeeds<'_>,
        tree: &mut FileTreeWriter<'_>,
        scratch: &mut JsonScratch,
        visit: &mut impl FileVisit,
    ) -> Result<(), WalkError> {
        if request.naming != LanguageNaming::Named && reads(request.path) != Recognition::Reads {
            return Err(WalkError::Unsupported);
        }
        let bytes: &[u8] = request.source.into();
        scratch.decodings.places.clear();
        scratch.decodings.text.0.clear();
        ModelService.clear(&mut scratch.model);
        {
            let start = self
                .ports
                .instruments
                .enter(PointName::from(JsonPoint::WalkSyntax));
            self.ports.syntax.read(
                SyntaxSource(bytes),
                dialect(request.path),
                &mut scratch.decodings,
                &mut scratch.open,
                tree,
            );
            self.ports.instruments.leave(start, &[]);
        }
        let finished_tree = {
            let start = self
                .ports
                .instruments
                .enter(PointName::from(JsonPoint::WalkFinished));
            let built = ryo_language::finished(tree);
            self.ports.instruments.leave(start, &[]);
            built
        };
        let mut file = JsonFile {
            syntax: JsonSyntax {
                table: finished_tree,
                text: request.source,
                file: request.file,
                decodings: &scratch.decodings,
            },
            model: &mut scratch.model,
            modelled: Modelled::Waiting,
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
