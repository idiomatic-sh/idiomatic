//! The `walk` use case: implements `ryo_language::walk::interface::WalkUseCase`, says which files
//! are TOML, has the syntax port walk a file into the engine's `FileTreeWriter`, and lends the engine
//! the file over the language's fillers while the parse lives.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::TomlScratch;
use crate::domain::language::constants::SKIPS;
use crate::domain::language::interface::LanguageServicePort;
use crate::domain::model::interface::Model;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::SyntaxSource;
use crate::types::TomlPoint;
use ryo_language::walk::interface::{WalkScratch, WalkUseCase};
use ryo_language::{
    Count, Expansions, FileRelation, FileTreeWriter, Instruments, OptionalCapability,
    ParseConfigurationIdentity, ParsedFile, ParsedVisit, PointName, ProjectUse, Recognition,
    Relation, SkippedDirectory, SourcePath, SourceWords, UnknownName, WalkError, WalkRequest,
};
use strum::EnumCount as _;

/// Walk over the provider's linked readers.
#[derive(Debug)]
pub(crate) struct TomlWalk<I, P> {
    /// The provider's measuring kit.
    pub(super) instruments: I,
    /// All selected collaborators.
    pub(super) ports: P,
}
impl<I: Instruments, P> TomlWalk<I, P> {
    /// Bind the provider dependencies for every visit.
    pub(crate) const fn new(instruments: I, ports: P) -> Self {
        Self { instruments, ports }
    }
}

/// Collaborators injected into the TOML walk use case.
#[derive(Debug)]
pub(crate) struct WalkPorts<S, L, V, M, D, K> {
    /// Relation dispatcher.
    pub(crate) fills: D,
    /// Vocabulary for this walk.
    pub(crate) vocabulary: K,
    /// Native file recognition, bound at provider construction.
    pub(crate) language: L,
    /// File completion.
    pub(crate) view: V,
    /// Releases document storage at the end of a visit.
    pub(crate) model: M,
    /// Syntax parser adapter.
    pub(crate) syntax: S,
}

/// Maximum decoded-token map and model capacity retained in `TomlScratch` across files.
const SOFT_CAP_ITEMS: usize = 2_048;

/// Maximum decoded-text byte capacity retained in `TomlScratch` across files (`16 KiB`).
const SOFT_CAP_DECODED_BYTES: usize = 16 * 1024;

/// Maximum line-start offset capacity retained in `TomlScratch` across files.
const SOFT_CAP_LINE_STARTS: usize = 4_096;

/// Maximum parser stack capacity retained in `TomlScratch` across files.
const SOFT_CAP_PARSER_STACK: usize = 512;

/// Maximum parser scratch text byte capacity retained in `TomlScratch` across files (`4 KiB`).
const SOFT_CAP_PARSER_TEXT_BYTES: usize = 4 * 1024;

/// Clears `vec` and shrinks it back to `cap` when oversized.
#[inline]
fn clear_and_shrink_vec<T>(vec: &mut Vec<T>, cap: Count) {
    let limit = usize::from(cap);
    vec.clear();
    if vec.capacity() > limit {
        vec.shrink_to(limit);
    }
}

impl WalkScratch for TomlScratch {
    fn reset_after_file(&mut self) {
        let items_cap = Count::from(SOFT_CAP_ITEMS);
        let stack_cap = Count::from(SOFT_CAP_PARSER_STACK);
        self.decodings.places.clear();
        if self.decodings.places.capacity() > SOFT_CAP_ITEMS {
            self.decodings.places.shrink_to(SOFT_CAP_ITEMS);
        }
        self.decodings.text.0.clear();
        if self.decodings.text.0.capacity() > SOFT_CAP_DECODED_BYTES {
            self.decodings.text.0.shrink_to(SOFT_CAP_DECODED_BYTES);
        }
        clear_and_shrink_vec(&mut self.model.mappings, items_cap);
        clear_and_shrink_vec(&mut self.model.entries, items_cap);
        clear_and_shrink_vec(&mut self.model.elements, items_cap);
        self.model.children.clear();
        if self.model.children.capacity() > SOFT_CAP_ITEMS {
            self.model.children.shrink_to(SOFT_CAP_ITEMS);
        }
        self.model.counts.clear();
        if self.model.counts.capacity() > SOFT_CAP_ITEMS {
            self.model.counts.shrink_to(SOFT_CAP_ITEMS);
        }
        clear_and_shrink_vec(&mut self.line_starts, Count::from(SOFT_CAP_LINE_STARTS));
        clear_and_shrink_vec(&mut self.parser.writer_open, stack_cap);
        clear_and_shrink_vec(&mut self.parser.held, stack_cap);
        clear_and_shrink_vec(&mut self.parser.numbered_open, stack_cap);
        for buf in [&mut self.parser.decode_buf.0, &mut self.parser.digit_buf.0] {
            buf.clear();
            if buf.capacity() > SOFT_CAP_PARSER_TEXT_BYTES {
                buf.shrink_to(SOFT_CAP_PARSER_TEXT_BYTES);
            }
        }
    }
}

impl<S, L, V, M, I, D, K> WalkUseCase for TomlWalk<I, WalkPorts<S, L, V, M, D, K>>
where
    Self: for<'f> ryo_language::Fillers<
            Instruments = I,
            File<'f> = crate::domain::file_view::types::TomlFile<'f, I>,
        >,
    V: FileView<Instruments = I> + 'static,
    L: LanguageServicePort + 'static,
    M: Model + 'static,
    S: SyntaxOutboundPort<I> + 'static,
    I: Instruments,
{
    type Scratch = TomlScratch;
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
        scratch: &mut TomlScratch,
        visit: &mut impl ParsedVisit<Self>,
    ) -> Result<(), WalkError> {
        let bytes: &[u8] = request.source.into();
        scratch.decodings.places.clear();
        scratch.decodings.text.0.clear();
        {
            let start = self
                .instruments
                .enter(PointName::from(TomlPoint::WalkSyntax));
            let syntax_result = self.ports.syntax.read(
                SyntaxSource(bytes),
                &mut scratch.decodings,
                &mut scratch.parser,
                tree,
            );
            self.instruments.leave(start, &[]);
            syntax_result?;
        }
        {
            let mut file = self.ports.view.open(tree, &request, scratch);
            let finished_tree = file.syntax.table;
            visit.visit(ParsedFile {
                tree: finished_tree,
                source: request.source,
                file: request.file,
                path: request.path,
                state: &mut file,
            });
        }
        // Release the document after the final fill, before the reader trims oversized buffers.
        self.ports.model.clear(&mut scratch.model);
        Ok(())
    }
}
