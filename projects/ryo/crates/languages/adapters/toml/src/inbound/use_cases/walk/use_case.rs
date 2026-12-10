//! The `walk` use case: implements `ryo_language::walk::interface::WalkUseCase`, says which files
//! are TOML, has the syntax port walk a file into the engine's `FileTreeWriter`, and lends the engine
//! the file over the language's fillers while the parse lives.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{Modelled, TomlFile, TomlScratch, TomlSyntax, TomlWalk};
use crate::domain::language::constants::SKIPS;
use crate::domain::language::service::reads;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::{DecodeRequest, SyntaxSource};
use crate::types::TomlPoint;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    Connection as _, ConnectionService, Count, Expansions, FileFacts, FileRelation, FileTreeWriter,
    FileVisit, Instruments, LanguageNaming, OptionalCapability, ParseConfigurationIdentity,
    PointName, ProjectUse, Recognition, Relation, RelationNeeds, SkippedDirectory, SourcePath,
    SourceWords, UnknownName, WalkError, WalkRequest,
};
use strum::EnumCount as _;

/// Collaborators injected into the TOML walk use case.
#[derive(Debug)]
pub(crate) struct WalkPorts<S, I> {
    /// Syntax parser adapter.
    pub(crate) syntax: S,
    /// Measuring kit injected at link time.
    pub(crate) instruments: I,
}

impl<S, I> WalkUseCase for TomlWalk<WalkPorts<S, I>>
where
    S: SyntaxPort + 'static,
    I: Instruments,
{
    type Scratch = TomlScratch;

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
            // The engine's reader of a tree covers every element, those a parser embeds too: it answers source-location.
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
        needs: RelationNeeds<'_>,
        tree: &mut FileTreeWriter<'_>,
        scratch: &mut TomlScratch,
        visit: &mut impl FileVisit,
    ) -> Result<(), WalkError> {
        if self.recognizes(request.path, request.naming) != Recognition::Reads {
            return Err(WalkError::Unsupported);
        }
        // These relations expose decoded scalar values or depend on decoded keys.
        let values = if needs.0.iter().any(|relation| {
            matches!(
                relation,
                Relation::StringLiteral
                    | Relation::Mapping
                    | Relation::Entry
                    | Relation::SequenceElement
            )
        }) {
            DecodeRequest::ScalarsAndKeys
        } else {
            DecodeRequest::KeysOnly
        };
        let bytes: &[u8] = request.source.into();
        scratch.decodings.places.clear();
        scratch.decodings.text.0.clear();
        {
            let start = self
                .ports
                .instruments
                .enter(PointName::from(TomlPoint::WalkSyntax));
            let syntax_result = self.ports.syntax.read(
                SyntaxSource(bytes),
                values,
                &mut scratch.decodings,
                &mut scratch.parser,
                tree,
            );
            self.ports.instruments.leave(start, &[]);
            syntax_result?;
        }
        let finished_tree = {
            let start = self
                .ports
                .instruments
                .enter(PointName::from(TomlPoint::WalkFinished));
            let built = ryo_language::finished(tree);
            self.ports.instruments.leave(start, &[]);
            built
        };
        let mut file = TomlFile {
            syntax: TomlSyntax {
                table: finished_tree,
                text: request.source,
                file: request.file,
                decodings: &scratch.decodings,
            },
            model: &mut scratch.model,
            line_starts: &mut scratch.line_starts,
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
