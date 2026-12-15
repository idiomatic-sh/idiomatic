//! Local `WalkProviderServicePort`, `Fillers`, `LanguageConnection`, and `FileProject` doubles.

use crate::screen_fixture::DEMO_IDENTIFIERS;
use instrumentation::Instruments;
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase};
use ryo_language::{
    AbsenceCause, Bytes, Cells as _, CellsService, Coverage, Demand, Dictionary, Expansions,
    FieldNames, FileColumns, FileCompleteness, FilePath, FileProject, FileRelation, Fill,
    FillCompleteness, Fillers, FixedNames, Function, FunctionRow, IdentifierTest as _, KindBits,
    LanguageBuild, LanguageConnection, ManifestName, Missing, NameText, NumberedWalk,
    ObservedEntries, ObservedEntryState, Offset, OptionalCapability, ParseConfigurationIdentity,
    Position, PrimaryFileRole, ProjectEngine, ProjectEntries, ProjectError, ProjectFileRows,
    ProjectRequest, ProjectSearchScope, ProjectUse, Recognition, Relation, ReportText, Resolved,
    Rows, SkippedDirectory, SourcePath, SourceWords, Symbol, SyntaxCompleteness, TextBytes,
    TextCarriage, UnknownName, WalkError, WalkKinds, WalkRequest, WalkVocabulary,
};
use ryo_relations::{
    DescriptionService, catalog::types::Provenance, cells::types::FileId,
    description::interface::Description as _, description::types::LanguageName,
};
use ryo_symbols::intern::interface::InternServicePort as Words;
use ryo_table::table::types::{ByteSpan, Count};
use ryo_tree::tree_read::types::FieldCode;
use std::path::Path;

/// Grammar kind for the file root.
pub(crate) const KIND_ROOT: u16 = 1;
/// Grammar kind for a function token.
pub(crate) const KIND_FUNC: u16 = 2;
/// Grammar kind for a call token.
pub(crate) const KIND_CALL: u16 = 3;
/// Field code for token name.
pub(crate) const FIELD_NAME: u16 = 1;

/// Local language walk double supporting complete, syntax-recovered, partial, duplicate, and faulted files.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DemoWalk<I, D>(I, D);

/// Creates a demo walk for each scan worker with the shared instrument type.
pub(crate) struct DemoWalkFactory<I, D>(pub(crate) I, pub(crate) D);

impl<I: Instruments, D: Words> ryo_language::WalkFactoryServicePort for DemoWalkFactory<I, D> {
    type Worker = DemoWalk<I, D>;

    fn worker(&self) -> Self::Worker {
        DemoWalk(self.0.clone(), self.1.clone())
    }
}

/// Per-file state lent to `DemoWalk`'s fillers.
pub(crate) struct DemoFileState<'f> {
    tree: &'f FileColumns,
    file: FileId,
    source: &'f [u8],
    path: &'f str,
}

/// Filler writing `FunctionRow`s from `KIND_FUNC` tokens, plus scenario overrides by path.
struct DemoFunctionItem<'a, I, D> {
    dictionaries: &'a D,
    instruments: &'a I,
}

ryo_language::fills! {
    DemoFunctionItem<'_, I,D:Words> => Function, file<'f>(<DemoWalk<I,D> as Fillers>::File<'f>) |file, words, rows, _kit, owner| {
        if file.path == "src/fault_span.ext" {
            let sym = Symbol::from(u32::from(owner.dictionaries.intern(words,TextBytes::from(&b"bad_span"[..]))));
            rows.write(FunctionRow {
                id: CellsService.node_id(file.file, Position::from(1_u32)),
                name: sym,
                file: file.file,
                span: ByteSpan { start: Offset::from(0_u32), end: Offset::from(9_999_u32) },
            });
            return;
        }
        if file.path == "src/fault_file.ext" {
            let sym = Symbol::from(u32::from(owner.dictionaries.intern(words,TextBytes::from(&b"bad_file"[..]))));
            rows.write(FunctionRow {
                id: CellsService.node_id(file.file, Position::from(1_u32)),
                name: sym,
                file: FileId::from(999_u32),
                span: ryo_language::Element::from((file.tree,Position::from(1_u32))).span,
            });
            return;
        }
        if file.path == "src/dup_funcs.ext" {
            let pos = Position::from(1_u32);
            let (id, span) = (CellsService.node_id(file.file, pos), ryo_language::Element::from((file.tree,pos)).span);
            for label in [&b"first_fn"[..], &b"second_fn"[..]] {
                let sym = Symbol::from(u32::from(owner.dictionaries.intern(words,TextBytes::from(label))));
                rows.write(FunctionRow { id, name: sym, file: file.file, span });
            }
            return;
        }
        // This fixture has a single root and no embedded trees.
        let summary=ryo_language::FileSummary::from(file.tree);
        for idx in usize::from(summary.nodes)..usize::from(summary.elements) {
            let at = Position::from(u32::try_from(idx).unwrap_or(u32::MAX));
            if ryo_language::Element::from((file.tree,at)).kind == KindBits::from(KIND_FUNC)
            {
                let span = ryo_language::Element::from((file.tree,at)).span;
                let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
                let end = usize::try_from(u32::from(span.end)).unwrap_or(start);
                let text = file.source.get(start..end).unwrap_or(&[]);
                let sym = Symbol::from(u32::from(owner.dictionaries.intern(words,TextBytes::from(text))));
                rows.write(FunctionRow {
                    id: CellsService.node_id(file.file, at),
                    name: sym,
                    file: file.file,
                    span,
                });
            }
        }
        if file.path == "src/partial_fill.ext" {
            rows.partial(ReportText::from("incomplete function fill"), Missing::Any);
        }
    }
}

macro_rules! all_but_demo_entry {
    (function $row:ident) => {};
    ($module:ident $row:ident) => {
        ryo_language::no_fillers!(@entry $module $row);
    };
}
macro_rules! all_but_demo {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( all_but_demo_entry!($module $row); )* )*
    };
}

impl<I: Instruments, D: Words> Fillers for DemoWalk<I, D> {
    type Instruments = I;
    fn instruments(&self) -> &Self::Instruments {
        &self.0
    }
    type File<'f> = DemoFileState<'f>;
    type Renderer = ryo_language::NoSyntaxRenderer;
    ryo_language::each_relation!(all_but_demo);

    fn function(
        &self,
        file: &mut Self::File<'_>,
        words: &mut Dictionary,
        demand: &Demand,
        rows: &mut impl Rows<FunctionRow>,
    ) -> Fill {
        ryo_language::FillDispatch::filled(
            &DemoFunctionItem {
                dictionaries: &self.1,
                instruments: &self.0,
            },
            file,
            words,
            demand,
            rows,
        )
    }

    fn completeness(file: &Self::File<'_>) -> FileCompleteness {
        let syntax = if file.path == "src/syntax_err.ext" {
            SyntaxCompleteness::Incomplete
        } else {
            SyntaxCompleteness::Complete
        };
        FileCompleteness {
            syntax,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::Function
            || DescriptionService.provenance_of(relation) == Provenance::Engine
        {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }

    fn fills_are_complete(file: &Self::File<'_>) -> FillCompleteness {
        if file.path == "src/partial_fill.ext" {
            FillCompleteness::Incomplete
        } else {
            FillCompleteness::Complete
        }
    }

    fn named<Sink>() -> ryo_language::NamedFills<Self, Sink>
    where
        Sink: ryo_language::TableFill + ?Sized,
    {
        ryo_language::NamedFills::Unsupported
    }

    fn notes() -> ryo_language::FileNotes<Self> {
        ryo_language::FileNotes::FromFile(|_, out| {
            *out = Bytes::from(b"demo-notes".to_vec());
        })
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        if kind == KindBits::from(KIND_FUNC) || kind == KindBits::from(KIND_CALL) {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            kinds: WalkKinds(vec![
                NameText::from("blank"),
                NameText::from("root"),
                NameText::from("function"),
                NameText::from("call"),
            ]),
            fields: FieldNames(vec![NameText::from(""), NameText::from("name")]),
            fixed: FixedNames(vec![NameText::from("fn")]),
        }
    }
}

/// Borrows the provider, tree writer, scratch and visitor for one file.
pub(crate) struct WalkUseCaseImpl<T>(
    /// Dependencies supplied by the walk factory.
    T,
);

impl<T> From<T> for WalkUseCaseImpl<T> {
    fn from(dependencies: T) -> Self {
        Self(dependencies)
    }
}

impl<I: Instruments, D: Words> WalkProviderServicePort for DemoWalk<I, D> {
    type Scratch = ();
    type UseCase<
        'a,
        Tree: ryo_language::TreeRead,
        V: ryo_language::ParsedVisitServicePort<Self> + 'a,
    > = WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;
    const KIND_COUNT: Count = Count(4_usize);

    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::literal(b"demo-walk-v1")
    }
    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }
    fn recognizes(&self, _path: SourcePath<'_>) -> Recognition {
        Recognition::Reads
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }
    fn source_words(&self) -> SourceWords {
        SourceWords::Declared {
            identifier: |texts, out| DEMO_IDENTIFIERS.classify(texts, out),
            columns: &[],
        }
    }
    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }
    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

impl<
    I: Instruments,
    D: Words,
    Tree: ryo_language::TreeRead,
    V: ryo_language::ParsedVisitServicePort<DemoWalk<I, D>>,
> WalkUseCase for WalkUseCaseImpl<(&DemoWalk<I, D>, &mut Tree, &mut (), &mut V)>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (_, tree, (), visit) = &mut self.0;
        let raw: &[u8] = request.source.into();
        let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
        tree.enter_node(
            KindBits::from(KIND_ROOT),
            FieldCode::NO_FIELD,
            Offset::from(0_u32),
        );
        let mut idx = 0_usize;
        while idx < raw.len() {
            while idx < raw.len() && raw[idx].is_ascii_whitespace() {
                idx += 1_usize;
            }
            let start = idx;
            while idx < raw.len() && !raw[idx].is_ascii_whitespace() {
                idx += 1_usize;
            }
            if start < idx {
                let (kind, field) = if raw[start..idx].starts_with(b"call_") {
                    (KIND_CALL, FieldCode::NO_FIELD)
                } else {
                    (KIND_FUNC, FieldCode::from(FIELD_NAME))
                };
                tree.token(
                    KindBits::from(kind),
                    field,
                    Offset::from(u32::try_from(start).unwrap_or(u32::MAX)),
                    Offset::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                );
            }
        }
        tree.leave_node(end);
        let finished = tree.finished().as_ref();
        let mut state = DemoFileState {
            tree: finished,
            file: request.file,
            source: raw,
            path: request.path.as_ref(),
        };
        visit.visit(ryo_language::ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}

/// No-op `ProjectEngine` paired with `DemoWalk` inside `LanguageConnection`.
struct NoopProjectEngine;

impl ProjectEngine for NoopProjectEngine {
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn per_file_support(&self) -> ryo_language::PerFileSupport {
        ryo_language::PerFileSupport::Unsupported
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        &[]
    }
    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
    }
    fn file_rows(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut ryo_language::Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }
    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }
    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }
    fn project(
        &self,
        _request: &ProjectRequest<'_>,
        _symbols: &mut ryo_language::Symbols,
        _out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }
    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

/// Builds a `LanguageConnection` backed by `DemoWalk`.
pub(crate) fn demo_connection<I>(name: &str, kit: I) -> LanguageConnection
where
    I: Instruments,
{
    let trees = ryo_tree::factory::new(
        kit.clone(),
        ryo_table::table::interface::TableServicePort::row_lookup(ryo_table::factory::new(
            kit.clone(),
            ryo_table::row_lookup::types::IndexSpare::default(),
        )),
    );
    let mut registrar =
        ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService, trees.clone());
    let walk = NumberedWalk::try_from((
        DemoWalkFactory(kit.clone(), ryo_symbols::factory::new(kit.clone())),
        ryo_symbols::factory::new(kit.clone()),
        || ryo_language::LanguageRegistration::<I>::symbol_table(&registrar),
        kit,
        trees,
    ))
    .expect("demo walk links");
    let pending = <ryo_language::OrdinaryRegistration<_,_> as ryo_language::LanguageRegistration<
        I,
    >>::Pending::from((
        &mut registrar,
        LanguageName::from(name.to_owned()),
        LanguageBuild::from("0.1.0".to_owned()),
        walk,
        NoopProjectEngine,
    ));
    ryo_language::RegistrationServicePort::register(pending)
}

/// Static `FileProject` double observing files as present.
pub(crate) struct DemoFileProject(pub ProjectSearchScope);

impl FileProject for DemoFileProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::File
    }
    fn entries(&self, paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::new(
            paths
                .iter()
                .map(|path| ryo_language::EntryObservation {
                    path: path.clone(),
                    state: ObservedEntryState::File,
                })
                .collect(),
        )
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

impl ryo_engine::CrossFileSource for DemoFileProject {
    fn read_bytes(&self, _path: SourcePath<'_>) -> ryo_engine::ProjectSource {
        ryo_engine::ProjectSource::Unavailable
    }
}
