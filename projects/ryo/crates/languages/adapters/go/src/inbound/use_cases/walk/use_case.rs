//! The provider recognizes Go files. The walk use case builds the syntax tree
//! and lends the parsed file to `ParsedVisitServicePort`.
//! The walk reads `go.mod` directly and uses the syntax port for Go source files.

use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::{FileView, OpenFile as _};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{GoFile, GoFillScratch, GoWalk, GoWalkFile};
use crate::domain::language::constants::{COUNT_ELEMENTS, SKIPS, UNKNOWN_REASONS};
use crate::domain::language::types::GoFileKind;
use crate::domain::modfile::interface::Modfile as _;
use crate::domain::modfile::service::ModfileService;
use crate::domain::modfile::types::GoTreeWriter;
use crate::domain::nodes::types::Node;
use crate::domain::roles::{interface::ClassifyRoles as _, types::RoleClassifier};
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::tokens::types::Token;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::SyntaxSource;
use crate::types::GoPoint;
use ryo_language::walk::interface::{
    LanguageServicePort, WalkProviderServicePort, WalkScratch, WalkUseCase,
};
use ryo_language::{
    Count, CountName, Expansions, FieldRequest, FileRelation, FileTreeWriter, FillItem,
    Instruments, MeasurementCount, OptionalCapability, ParseConfigurationIdentity, ParsedFile,
    ParsedVisitServicePort, PointName, ProjectUse, Recognition, Relation, SkippedDirectory,
    SourcePath, SourceWords, UnknownName, WalkError, WalkRequest, count_from_le_bytes,
};
use strum::EnumCount as _;

/// Collaborators lent together when a walk is asked for project notes.
#[derive(Debug)]
pub(crate) struct WalkNotes<N, F> {
    /// Extract the imports from the file view.
    pub(crate) facts: F,
    /// Serialize those facts into the project note.
    pub(crate) codec: N,
}

/// Collaborators injected into the Go walk use case.
#[derive(Debug)]
pub(crate) struct WalkPorts<S, N, I, L, F, R>
where
    I: Instruments,
{
    /// Assigns grammar roles once the complete tree is available.
    pub(crate) fields: RoleClassifier<I>,
    /// Native file recognition, bound at provider construction.
    pub(crate) language: L,
    /// Parser for module manifests.
    pub(crate) modfile: ModfileService<I>,
    /// Finish the tree and borrow the per-file buffers.
    pub(crate) views: <FileViewService as FileView>::Opener<I>,
    /// Syntax parser adapter.
    pub(crate) syntax: S,
    /// Catalog readers selected at worker construction.
    pub(crate) readers: R,
    /// Per-file project note collaborators, composed once at link time.
    pub(crate) notes: WalkNotes<N, F>,
    /// Measuring kit injected at link time.
    pub(crate) instruments: I,
}

/// Per-worker scratch buffers kept from file to file by the Go walk.
#[derive(Debug, Default)]
pub(crate) struct GoScratch<S> {
    /// Syntax adapter reusable parser and intermediate buffers.
    pub(crate) syntax: S,
    /// Reusable fill buffers (`line_starts`, `dotted`).
    pub(crate) fill: GoFillScratch,
}

/// Maximum line-start offset capacity retained in `GoFillScratch` across files.
const SOFT_CAP_LINE_STARTS: usize = 4_096;

/// Maximum dotted-name assembly byte capacity retained in `GoFillScratch` across files (`4 KiB`).
const SOFT_CAP_DOTTED_BYTES: usize = 4 * 1024;

impl<S: WalkScratch> WalkScratch for GoScratch<S> {
    fn reset_after_file(&mut self) {
        let Self {
            syntax,
            fill: GoFillScratch {
                line_starts,
                dotted,
            },
        } = self;
        syntax.reset_after_file();
        line_starts.clear();
        if line_starts.capacity() > SOFT_CAP_LINE_STARTS {
            line_starts.shrink_to(SOFT_CAP_LINE_STARTS);
        }
        dotted.0.clear();
        if dotted.0.capacity() > SOFT_CAP_DOTTED_BYTES {
            dotted.0.shrink_to(SOFT_CAP_DOTTED_BYTES);
        }
    }
}

impl<S, N, I, L, F, R> WalkProviderServicePort for GoWalk<WalkPorts<S, N, I, L, F, R>>
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort + 'static,
    N: NotesPort + 'static,
    R: RelationReadersServicePort<I>,
    F: crate::domain::fact_notes::interface::FactNotesServicePort,
    I: Instruments,
{
    type Scratch = GoScratch<S::Scratch>;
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

    /// The engine's reader of an element table writes a row for every element, those of embedded trees too; Go has no embedded tree.
    fn includes_expansions(&self, relation: Relation) -> Expansions {
        if relation == Relation::SourceLocation {
            Expansions::Included
        } else {
            Expansions::Excluded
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
        UNKNOWN_REASONS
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

impl<S, N, I, L, F, R, V> WalkUseCase
    for WalkUseCaseImpl<'_, '_, GoWalk<WalkPorts<S, N, I, L, F, R>>, V>
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort + 'static,
    N: NotesPort + 'static,
    R: RelationReadersServicePort<I>,
    F: crate::domain::fact_notes::interface::FactNotesServicePort,
    I: Instruments,
    V: ParsedVisitServicePort<GoWalk<WalkPorts<S, N, I, L, F, R>>>,
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let provider = self.provider;
        let tree = &mut *self.tree;
        let scratch = &mut *self.scratch;
        let file_kind = GoFileKind::from(request.path);
        {
            let start = provider
                .ports
                .instruments
                .enter(PointName::from(GoPoint::Syntax));
            if file_kind == GoFileKind::Module {
                provider
                    .ports
                    .modfile
                    .read(request.source, &mut GoTreeWriter { builder: tree });
            } else {
                let bytes = <&[u8]>::from(request.source);
                provider
                    .ports
                    .syntax
                    .read(SyntaxSource(bytes), &mut scratch.syntax, tree);
            }
            provider.ports.instruments.leave(start, &[]);
        }
        // A role is read from the siblings, those after the element too: it is given once the tree is written.
        {
            let start = provider
                .ports
                .instruments
                .enter(PointName::from(GoPoint::Tree));
            let classified = if request.fields == FieldRequest::Wanted {
                provider
                    .ports
                    .fields
                    .classify(tree, request.source, request.file)
            } else {
                Count::from(0_usize)
            };
            provider.ports.instruments.leave(
                start,
                &[MeasurementCount {
                    name: CountName::from(COUNT_ELEMENTS),
                    value: u64::try_from(usize::from(classified))
                        .unwrap_or(u64::MAX)
                        .into(),
                }],
            );
        }
        let view = provider
            .ports
            .views
            .open(tree, &request, &mut scratch.fill, file_kind);
        let built = view.tree.table;
        let mut file = GoWalkFile {
            file: view,
            notes: &provider.ports.notes,
        };
        self.visit.visit(ParsedFile {
            tree: built,
            request,
            model: &mut file,
        });
        Ok(())
    }
}

/// Pair each catalog relation with its worker-owned reader.
macro_rules! readers {
    ($( $name:ident: $relation:ident; )*) => {
        /// Typed access to the configured readers.
        pub(crate) trait RelationReadersServicePort<I: Instruments>: Send + Sync + 'static {
            $(
                #[doc = concat!("Reader for ", stringify!($relation), ".")]
                fn $name(&self) -> &impl for<'a> FillItem<
                    Instruments = I,
                    Relation = ryo_language::$relation,
                    File<'a> = GoFile<'a, I>,
                >;
            )*
        }

        /// Readers constructed at the provider edge.
        pub(crate) struct RelationReaders<$($relation),*> {
            $(
                #[doc = concat!("Reader for ", stringify!($relation), ".")]
                pub(crate) $name: $relation,
            )*
        }

        impl<I, $($relation),*> RelationReadersServicePort<I> for RelationReaders<$($relation),*>
        where
            I: Instruments,
            $($relation: for<'a> FillItem<
                    Instruments = I,
                    Relation = ryo_language::$relation,
                    File<'a> = GoFile<'a, I>,
                > + Send + Sync + 'static),*
        {
            $(
                fn $name(&self) -> &impl for<'a> FillItem<
                    Instruments = I,
                    Relation = ryo_language::$relation,
                    File<'a> = GoFile<'a, I>,
                > {
                    &self.$name
                }
            )*
        }
    };
}

readers! {
    annotates: Annotates;
    assigns: Assigns;
    call_argument: CallArgument;
    comment: Comment;
    defines: Defines;
    directive: Directive;
    entry: Entry;
    function: Function;
    inherits: Inherits;
    mapping: Mapping;
    parameter: Parameter;
    reference: Reference;
    resolves: Resolves;
    scope: Scope;
    source_location: SourceLocation;
    static_call: StaticCall;
    static_import: StaticImport;
    string_literal: StringLiteral;
    syntax_error: SyntaxError;
}
