//! The `walk` use case: implements `ryo_language::walk::interface::WalkUseCase`, says which files
//! are JSON/JSONC, drives the syntax port directly into `FileTreeWriter`, and lends the walked
//! file to the caller's `ParsedVisit`.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::{JsonScratch, JsonWalk};
use crate::domain::language::constants::SKIPS;
use crate::domain::language::interface::LanguageServicePort;
use crate::domain::model::interface::Model;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::SyntaxSource;
use crate::types::JsonPoint;
use ryo_language::walk::interface::{WalkScratch, WalkUseCase};
use ryo_language::{
    Count, Expansions, FileRelation, FileTreeWriter, Instruments, OptionalCapability,
    ParseConfigurationIdentity, ParsedFile, ParsedVisit, PointName, ProjectUse, Recognition,
    Relation, SkippedDirectory, SourcePath, SourceWords, UnknownName, WalkError, WalkRequest,
};
use strum::EnumCount as _;

/// Collaborators injected into the JSON walk use case.
#[derive(Debug)]
pub(crate) struct WalkPorts<S, L, O, M, K> {
    /// Native file recognition, bound at provider construction.
    pub(crate) language: L,
    /// Vocabulary composed from the same grammar as the parser.
    pub(crate) vocabulary: K,
    /// Per-file model reset.
    pub(crate) model: M,
    /// Syntax parser adapter.
    pub(crate) syntax: S,
    /// Opens the finished file for relation reads.
    pub(crate) opener: O,
}

/// Maximum decoded-token map capacity retained in `JsonScratch` across files.
const SOFT_CAP_DECODINGS: usize = 2_048;

/// Maximum decoded-text byte capacity retained in `JsonScratch` across files (`16 KiB`).
const SOFT_CAP_DECODED_BYTES: usize = 16 * 1024;

/// Maximum model vector capacity retained in `JsonScratch` across files.
const SOFT_CAP_MODEL_ITEMS: usize = 4_096;

/// Maximum open-construct stack capacity retained in `JsonScratch` across files.
const SOFT_CAP_OPEN: usize = 512;

/// Clears `vec` and shrinks it back to `cap` when oversized.
#[inline]
fn clear_and_shrink_vec<T>(vec: &mut Vec<T>, cap: Count) {
    let limit = usize::from(cap);
    vec.clear();
    if vec.capacity() > limit {
        vec.shrink_to(limit);
    }
}

impl WalkScratch for JsonScratch {
    fn reset_after_file(&mut self) {
        self.decodings.places.clear();
        if self.decodings.places.capacity() > SOFT_CAP_DECODINGS {
            self.decodings.places.shrink_to(SOFT_CAP_DECODINGS);
        }
        self.decodings.text.0.clear();
        if self.decodings.text.0.capacity() > SOFT_CAP_DECODED_BYTES {
            self.decodings.text.0.shrink_to(SOFT_CAP_DECODED_BYTES);
        }
        clear_and_shrink_vec(&mut self.open, Count::from(SOFT_CAP_OPEN));
        clear_and_shrink_vec(&mut self.model.places, Count::from(SOFT_CAP_MODEL_ITEMS));
        clear_and_shrink_vec(
            &mut self.model.line_starts,
            Count::from(SOFT_CAP_MODEL_ITEMS),
        );
    }
}

impl<S, L: LanguageServicePort, O: FileView<Instruments = I>, M: Model, I, D, K> WalkUseCase
    for JsonWalk<WalkPorts<S, L, O, M, K>, I, D>
where
    Self: for<'f> ryo_language::Fillers<
            Instruments = I,
            File<'f> = crate::domain::file_view::types::JsonFile<'f, I>,
        >,
    S: SyntaxOutboundPort<I> + 'static,
    I: Instruments,
{
    type Scratch = JsonScratch;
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
        scratch: &mut JsonScratch,
        visit: &mut impl ParsedVisit<Self>,
    ) -> Result<(), WalkError> {
        let bytes: &[u8] = request.source.into();
        scratch.decodings.places.clear();
        scratch.decodings.text.0.clear();
        {
            let start = self
                .instruments
                .enter(PointName::from(JsonPoint::WalkSyntax));
            self.ports.syntax.read(
                SyntaxSource(bytes),
                self.ports.language.dialect(request.path),
                &mut scratch.decodings,
                &mut scratch.open,
                tree,
            );
            self.instruments.leave(start, &[]);
        }
        {
            let mut file = self.ports.opener.open(tree, &request, scratch);
            let finished_tree = file.syntax.table;
            visit.visit(ParsedFile {
                tree: finished_tree,
                source: request.source,
                file: request.file,
                path: request.path,
                state: &mut file,
            });
        }
        // Clear while the model still holds this visit's lazy indexes. The reader's
        // subsequent reset_after_file also trims any oversized scratch capacity.
        self.ports.model.clear(&mut scratch.model);
        Ok(())
    }
}
