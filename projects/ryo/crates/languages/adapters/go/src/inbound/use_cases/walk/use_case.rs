//! The `walk` use case: implements `ryo_language::walk::interface::WalkUseCase`, says which files
//! are Go, has the syntax port walk a file into the file tree writer (a module's `go.mod` is read by
//! the language itself), classifies written field roles, and lends the file to `FileVisit`.

use crate::domain::extras::types::Extra;
use crate::domain::fact_notes::interface::FactNotes;
use crate::domain::field_classification::interface::FieldClassification;
use crate::domain::file_view::interface::OpenFile;
use crate::domain::file_view::types::{GoFillScratch, GoWalk, GoWalkFile};
use crate::domain::language::constants::{COUNT_ELEMENTS, SKIPS, UNKNOWN_REASONS};
use crate::domain::language::interface::Language;
use crate::domain::language::types::GoFileKind;
use crate::domain::modfile::interface::Modfile;
use crate::domain::modfile::types::GoTreeWriter;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::NO_CONFIGURATION;
use crate::domain::tokens::types::Token;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::SyntaxSource;
use crate::types::GoPoint;
use ryo_language::walk::interface::{WalkScratch, WalkUseCase};
use ryo_language::{
    Connection, Count, CountName, Expansions, FieldRequest, FileFacts, FileRelation,
    FileTreeWriter, FileVisit, Instruments, MeasurementCount, OptionalCapability,
    ParseConfigurationIdentity, PointName, ProjectUse, Recognition, Relation, SkippedDirectory,
    SourcePath, SourceWords, UnknownName, WalkError, WalkRequest, count_from_le_bytes,
};
use strum::EnumCount as _;

/// Collaborators lent together when a walk is asked for project notes.
#[derive(Debug)]
pub(crate) struct WalkNotes<N, A> {
    /// Extract the imports from the file view.
    pub(crate) facts: A,
    /// Serialize those facts into the project note.
    pub(crate) codec: N,
}

/// Collaborators injected into the Go walk use case.
#[derive(Debug)]
pub(crate) struct WalkPorts<S, N, I, F, L, M, V, A, C>
where
    I: Instruments,
{
    /// Lend the completed file to the visitor.
    pub(crate) connection: C,
    /// Assigns grammar roles once the complete tree is available.
    pub(crate) fields: F,
    /// Native file recognition, bound at provider construction.
    pub(crate) language: L,
    /// Parser for module manifests.
    pub(crate) modfile: M,
    /// Finish the tree and borrow the per-file buffers.
    pub(crate) views: V,
    /// Syntax parser adapter.
    pub(crate) syntax: S,
    /// Per-file project note collaborators, composed once at link time.
    pub(crate) notes: WalkNotes<N, A>,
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

impl<S, N, I, F, L, M, V, A, C> WalkUseCase for GoWalk<WalkPorts<S, N, I, F, L, M, V, A, C>>
where
    S: SyntaxPort + 'static,
    F: FieldClassification + Send + Sync + 'static,
    L: Language + Send + Sync + 'static,
    M: Modfile + Send + Sync + 'static,
    V: OpenFile<I> + Send + Sync + 'static,
    A: FactNotes + Send + Sync + 'static,
    C: Connection + Send + Sync + 'static,
    N: NotesPort + 'static,
    I: Instruments,
{
    type Scratch = GoScratch<S::Scratch>;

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

    fn walk(
        &self,
        request: WalkRequest<'_>,
        tree: &mut FileTreeWriter<'_, I>,
        scratch: &mut Self::Scratch,
        visit: &mut impl FileVisit<Instruments = I>,
    ) -> Result<(), WalkError> {
        let file_kind = self.ports.language.file_of(request.path);
        {
            let start = self
                .ports
                .instruments
                .enter(PointName::from(GoPoint::WalkSyntax));
            if file_kind == GoFileKind::Module {
                self.ports
                    .modfile
                    .read(request.source, &mut GoTreeWriter { builder: tree });
            } else {
                let bytes = <&[u8]>::from(request.source);
                self.ports
                    .syntax
                    .read(SyntaxSource(bytes), &mut scratch.syntax, tree);
            }
            self.ports.instruments.leave(start, &[]);
        }
        // A role is read from the siblings, those after the element too: it is given once the tree is written.
        {
            let start = self
                .ports
                .instruments
                .enter(PointName::from(GoPoint::WalkTree));
            let classified = if request.fields == FieldRequest::Wanted {
                self.ports
                    .fields
                    .classify(tree, request.source, request.file)
            } else {
                Count::from(0_usize)
            };
            self.ports.instruments.leave(
                start,
                &[MeasurementCount {
                    name: CountName::from(COUNT_ELEMENTS),
                    value: u64::try_from(usize::from(classified))
                        .unwrap_or(u64::MAX)
                        .into(),
                }],
            );
        }
        let view = self
            .ports
            .views
            .open(tree, &request, &mut scratch.fill, file_kind);
        let built = view.tree.table;
        let mut file = GoWalkFile {
            file: view,
            notes: &self.ports.notes,
        };
        let mut fact_source = self
            .ports
            .connection
            .file_source::<Self, I>(&mut file, &self.ports.instruments);
        visit.visit(FileFacts {
            tree: built,
            source: request.source,
            file: request.file,
            path: request.path,
            facts: &mut fact_source,
        });
        Ok(())
    }
}
