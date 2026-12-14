//! The provider recognizes JSON and JSONC files. The walk use case builds the syntax tree
//! and lends the parsed file to `FileVisit`.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::OpenFile as _;
use crate::domain::file_view::types::{JsonScratch, JsonWalk};
use crate::domain::language::constants::SKIPS;
use crate::domain::model::interface::Model as _;
use crate::domain::model::service::ModelService;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::SyntaxSource;
use crate::types::JsonPoint;
use ryo_language::walk::interface::{
    LanguageServicePort, WalkProviderServicePort, WalkScratch, WalkUseCase,
};
use ryo_language::{
    Connection as _, ConnectionService, Count, Expansions, FileFacts, FileRelation, FileTreeWriter,
    FileVisit, Instruments, OptionalCapability, ParseConfigurationIdentity, PointName, ProjectUse,
    Recognition, Relation, SkippedDirectory, SourcePath, SourceWords, UnknownName, WalkError,
    WalkRequest,
};
use strum::EnumCount as _;

/// Collaborators injected into the JSON walk use case.
#[derive(Debug)]
pub(crate) struct WalkPorts<S, I, L>
where
    I: Instruments,
{
    /// Native file recognition, bound at provider construction.
    pub(crate) language: L,
    /// Per-file model reset.
    pub(crate) model: ModelService<I>,
    /// Syntax parser adapter.
    pub(crate) syntax: S,
    /// Measuring kit injected at link time.
    pub(crate) instruments: I,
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

impl<S, I, L> WalkProviderServicePort for JsonWalk<WalkPorts<S, I, L>, I>
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxPort<I> + 'static,
    I: Instruments,
{
    type Scratch = JsonScratch;
    type UseCase<'a, 'tree: 'a, V: FileVisit<Instruments = Self::Instruments> + 'a> =
        WalkUseCaseImpl<'a, 'tree, Self, V>;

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
}

/// Walks a file with the provider and the caller's borrowed state.
pub(crate) struct WalkUseCaseImpl<'a, 'tree, W: WalkProviderServicePort, V> {
    /// Language services shared across files.
    provider: &'a W,
    /// Destination for the file's syntax tree.
    tree: &'a mut FileTreeWriter<'tree, W::Instruments>,
    /// Reusable per-file working storage.
    scratch: &'a mut W::Scratch,
    /// Consumer of the completed tree and its facts.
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

impl<S, I, L, V> WalkUseCase for WalkUseCaseImpl<'_, '_, JsonWalk<WalkPorts<S, I, L>, I>, V>
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxPort<I> + 'static,
    I: Instruments,
    V: FileVisit<Instruments = I>,
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let provider = self.provider;
        let tree = &mut *self.tree;
        let scratch = &mut *self.scratch;
        let bytes: &[u8] = request.source.into();
        scratch.decodings.places.clear();
        scratch.decodings.text.0.clear();
        {
            let start = provider
                .ports
                .instruments
                .enter(PointName::from(JsonPoint::WalkSyntax));
            provider.ports.syntax.read(
                SyntaxSource(bytes),
                crate::domain::syntax::types::Dialect::from(request.path),
                &mut scratch.decodings,
                &mut scratch.open,
                tree,
            );
            provider.ports.instruments.leave(start, &[]);
        }
        {
            let mut file = provider.views.open(tree, &request, scratch);
            let finished_tree = file.syntax.table;
            let mut source = ConnectionService.file_source::<JsonWalk<WalkPorts<S, I, L>, I>, I>(
                &mut file,
                &provider.ports.instruments,
            );
            self.visit.visit(FileFacts {
                tree: finished_tree,
                source: request.source,
                file: request.file,
                path: request.path,
                facts: &mut source,
            });
        }
        // Clear while the model still holds this visit's lazy indexes. The reader's
        // subsequent reset_after_file also trims any oversized scratch capacity.
        provider.ports.model.clear(&mut scratch.model);
        Ok(())
    }
}
