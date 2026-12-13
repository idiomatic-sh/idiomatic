//! The `walk` use case: implements `ryo_language::walk::interface::WalkUseCase`, says which files
//! are Markdown, drives the syntax port into `FileTreeWriter`, and lends the walked file to the
//! caller's `ParsedVisit`.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::{MarkdownScratch, MarkdownWalk, PendingCarry};
use crate::domain::language::constants::SKIPS;
use crate::domain::language::interface::LanguageServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::SyntaxSource;
use crate::types::MarkdownPoint;
use ryo_language::walk::interface::{WalkScratch, WalkUseCase};
use ryo_language::{
    Count, Expansions, FileRelation, FileTreeWriter, Instruments, OptionalCapability,
    ParseConfigurationIdentity, ParsedFile, ParsedVisit, PointName, ProjectUse, Recognition,
    Relation, SkippedDirectory, SourcePath, SourceWords, UnknownName, WalkError, WalkRequest,
    count_from_le_bytes,
};
use strum::EnumCount as _;

/// Collaborators injected into the Markdown walk use case.
#[derive(Debug)]
pub(crate) struct WalkPorts<S, L, V, K> {
    /// Native file recognition, bound at provider construction.
    pub(crate) language: L,
    /// Vocabulary composed from the same grammar as the parser.
    pub(crate) vocabulary: K,
    /// Syntax parser adapter.
    pub(crate) syntax: S,
    /// Opens the completed file for relation dispatch.
    pub(crate) views: V,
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
        self.decodings.places.clear();
        if self.decodings.places.capacity() > SOFT_CAP_DECODINGS {
            self.decodings.places.shrink_to(SOFT_CAP_DECODINGS);
        }
        self.decodings.text.0.clear();
        if self.decodings.text.0.capacity() > SOFT_CAP_DECODED_BYTES {
            self.decodings.text.0.shrink_to(SOFT_CAP_DECODED_BYTES);
        }
        let stacks_cap = Count::from(SOFT_CAP_STACKS);
        clear_and_shrink_vec(&mut self.walk.open, stacks_cap);
        clear_and_shrink_vec(&mut self.walk.sections, stacks_cap);
        clear_and_shrink_vec(&mut self.walk.numbered_open, stacks_cap);
        clear_and_shrink_vec(&mut self.walk.definitions, stacks_cap);
        for buf in [
            &mut self.walk.definition_labels.0,
            &mut self.walk.pending_text.0,
            &mut self.text.0,
            &mut self.target_joined.0,
        ] {
            buf.clear();
            if buf.capacity() > SOFT_CAP_TEXT_BYTES {
                buf.shrink_to(SOFT_CAP_TEXT_BYTES);
            }
        }
        self.walk.pending_state = PendingCarry::Empty;
        clear_and_shrink_vec(&mut self.sections.0, stacks_cap);
        clear_and_shrink_vec(&mut self.target_parts, stacks_cap);
        clear_and_shrink_vec(&mut self.line_starts, Count::from(SOFT_CAP_LINE_STARTS));
    }
}

impl<S, L: LanguageServicePort, V: FileView<Instruments = I>, I, D, K> WalkUseCase
    for MarkdownWalk<WalkPorts<S, L, V, K>, I, D>
where
    Self: for<'f> ryo_language::Fillers<
            Instruments = I,
            File<'f> = crate::domain::file_view::types::MarkdownFile<'f, I>,
        >,
    S: SyntaxOutboundPort<I> + 'static,
    I: Instruments,
{
    type Scratch = MarkdownScratch;
    fn reset_after_file(&self, scratch: &mut Self::Scratch) {
        scratch.reset_after_file();
    }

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

    fn walk(
        &self,
        request: WalkRequest<'_>,
        tree: &mut FileTreeWriter<'_, I>,
        scratch: &mut MarkdownScratch,
        visit: &mut impl ParsedVisit<Self>,
    ) -> Result<(), WalkError> {
        scratch.decodings.places.clear();
        scratch.decodings.text.0.clear();
        let bytes: &[u8] = request.source.into();
        {
            let start = self
                .instruments
                .enter(PointName::from(MarkdownPoint::WalkSyntax));
            self.ports.syntax.read(
                SyntaxSource(bytes),
                &mut scratch.decodings,
                &mut scratch.walk,
                tree,
            );
            self.instruments.leave(start, &[]);
        }
        let mut file = self.ports.views.open(tree, &request, scratch);
        let table = file.syntax.table;
        visit.visit(ParsedFile {
            tree: table,
            source: request.source,
            file: request.file,
            path: request.path,
            state: &mut file,
        });
        Ok(())
    }
}
