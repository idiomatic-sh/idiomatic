//! Synthetic provider for allocation checks.
use crate::subject::author::types::{ByteSlice, FixedNames, SourcePath, SyntaxCompleteness};
use crate::subject::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::subject::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use crate::subject::connection::concepts::parsed_file_visit::types::ParsedFile;
use crate::subject::connection::concepts::source_words::types::SourceWords;
use crate::subject::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary, WordForm,
};
use crate::subject::connection::errors::WalkError;
use crate::subject::connection::types::{
    Coverage, FileCompleteness, FileRelation, Fill, FillCompleteness, ProjectUse, Recognition,
    WalkRequest,
};
use crate::subject::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use crate::subject::walk::concepts::walk_provider::interface::WalkServicePort;
use instrumentation::Off;
use ryo_language::Demand;
use ryo_language::TextCarriage;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::connection::concepts::fillers::interface::NamedFills;
use ryo_language::connection::concepts::fillers::types::NoSyntaxRenderer;
use ryo_language::walk::concepts::walk_provider::types::EmptyScratchReader;
use ryo_language::{
    DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, EmbeddedMapping, EmbeddedText, KindBits,
    SyntaxAcceptance, TreeImpact,
};
use ryo_language::{FieldCode, FileColumns, FileSummary};
use ryo_relations::catalog::schema::{Function, FunctionRow};
use ryo_relations::catalog::types::{Expansions, OptionalCapability, Relation};
use ryo_relations::cells::interface::CellsServicePort as _;
use ryo_relations::cells::types::FileId;
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::{AbsenceCause, Symbol, UnknownName};
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::{Count, NameText, Offset, Position};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;

/// Grammar kind for the root node.
const KIND_ROOT: u16 = 1;
/// Grammar kind for an implied declaration group.
const KIND_IMPLIED: u16 = 2;
/// Grammar kind for a function token.
const KIND_TOKEN: u16 = 3;
/// Grammar kind for an embedded annotation root.
const KIND_EMBEDDED: u16 = 4;

/// A language whose library parse allocates a scratch buffer in every file, and whose reader allocates per element or not.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AllocatingLanguage {
    /// Whether the reader allocates a heap block for every element it visits.
    pub(crate) greedy_reader: bool,
}

/// Per-file state lent to `Function` filling during one walk.
pub(crate) struct AllocatingFile<'f> {
    /// Finished file tree lent for this file.
    tree: &'f FileColumns,
    /// File identifier being walked.
    file: FileId,
    /// Whether to allocate per element while filling `function`.
    greedy: bool,
}

/// Filler item for `function`: allocates nothing when quiet and one block per element when greedy.
struct FunctionFiller<I> {
    /// Recorder used by the generated fill implementation.
    instruments: I,
}

ryo_language::fills! {
    FunctionFiller<I> => Function, file<'f>(<AllocatingLanguage as Fillers>::File<'f>) |file, _words, rows| {
        for index in 0..usize::from(FileSummary::from(file.tree).elements) {
            if file.greedy { drop(std::hint::black_box(Box::new(0_u8))); }
            let at = Position::from(u32::try_from(index).unwrap_or(u32::MAX));
            if ryo_tree::tree_read::types::Element::from((file.tree,at)).kind == KindBits::from(KIND_TOKEN) {
                rows.write(FunctionRow {
                    id: crate::visit_fixture::cells().node_id(file.file, at),
                    name: Symbol::from(1_u32),
                    file: file.file,
                    span: ryo_tree::tree_read::types::Element::from((file.tree,at)).span,
                });
            }
        }
    }
}

/// Emits `no_filler!` stubs for every catalog relation other than `function`.
macro_rules! all_but_function_item {
    (function $($rest:tt)*) => {};
    ($module:ident $($rest:tt)*) => { ryo_language::no_filler!($module $($rest)*); };
}

/// Expands `all_but_function_item!` across all catalog groups.
macro_rules! all_but_function {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( ::ryo_relations::$module!(all_but_function_item, $module); )* )*
    };
}

/// Expands compact trait method implementations.
macro_rules! compact_methods {
    ($(fn $name:ident($($params:tt)*) $(-> $ret:ty)? { $($body:tt)* })*) => {
        $(fn $name($($params)*) $(-> $ret)? { $($body)* })*
    };
}

impl Fillers for AllocatingLanguage {
    type Instruments = Off;
    fn instruments(&self) -> &Self::Instruments {
        &Off
    }
    type File<'f> = AllocatingFile<'f>;
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(all_but_function);

    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }

    compact_methods! {
        fn function(&self,file: &mut Self::File<'_>, words: &mut Dictionary, demand: &Demand, rows: &mut impl Rows<FunctionRow>) -> Fill {
            let provider=FunctionFiller { instruments: Off };
            let mut bound = ryo_language::fills!(@bind &provider,rows);
            match demand {
                Demand::Columns(_) | Demand::Exists => ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort::fill_all(&mut bound, ryo_language::connection::types::FillContext { file, words }),
                Demand::Key { .. } => ryo_language::connection::concepts::fill_dispatch::interface::FillDispatchServicePort::fill_for_key(&mut bound, ryo_language::connection::types::FillContext { file, words }),
            }
        }
        fn completeness(&self,_: &Self::File<'_>) -> FileCompleteness {
            FileCompleteness { syntax: SyntaxCompleteness::Complete, lexical: SyntaxCompleteness::Complete }
        }
        fn coverage(&self, relation: Relation) -> Coverage {
            if relation == Relation::Function { Coverage::Answers } else { Coverage::Absent(AbsenceCause::NoSuchConstruct) }
        }
        fn fills_are_complete(&self,_: &Self::File<'_>) -> FillCompleteness { FillCompleteness::Complete }
        fn notes(&self) -> ryo_language::connection::concepts::fillers::interface::FileNotes<Self> {
            ryo_language::connection::concepts::fillers::interface::FileNotes::Absent
        }
        fn spells(&self, kind: KindBits) -> TextCarriage {
            if kind == KindBits::from(KIND_TOKEN) { TextCarriage::Carries } else { TextCarriage::Omitted }
        }
        fn vocabulary(&self) -> WalkVocabulary {
            WalkVocabulary {
                grammar: Vec::new(),
                roots: Vec::new(),
                node_kinds: 0_usize.into(),
                kinds: WalkKinds(vec![
                    NameText::from("blank"), NameText::from("root"), NameText::from("implied"),
                    NameText::from("function"), NameText::from("embedded"),
                ]),
                fields: FieldNames(vec![NameText::from("")]),
                fixed: FixedNames(vec![NameText::from("fn")]),
            }
        }
    }
}

/// Writes one unfielded token of `kind` spanning `start..end`.
fn write_token(tree: &mut impl TreeRead, kind: u16, start: u32, end: u32) {
    tree.token(
        KindBits::from(kind),
        FieldCode::NO_FIELD,
        Offset::from(start),
        Offset::from(end),
    );
}

/// Runs the library parse traversal over `bytes` into `tree`, allocating one library scratch buffer per file.
pub(crate) fn library_parse(bytes: ByteSlice<'_>, tree: &mut impl TreeRead) {
    let raw = <&[u8]>::from(bytes);
    let scratch = Vec::<u8>::with_capacity(raw.len() + 64_usize);
    drop(std::hint::black_box(scratch));

    let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
    let zero = Offset::from(0_u32);
    tree.enter_node(KindBits::from(KIND_ROOT), FieldCode::NO_FIELD, zero);
    tree.enter_implied_node(KindBits::from(KIND_IMPLIED), FieldCode::NO_FIELD);
    write_token(tree, KIND_TOKEN, 3_u32, 6_u32);
    write_token(tree, KIND_TOKEN, 15_u32, 18_u32);
    tree.leave_node(end);
    let meta = DiagnosticMetadata {
        phase: DiagnosticPhase::Validation,
        impact: TreeImpact::Preserved,
        code: DiagnosticCode::from("alloc-check"),
    };
    let note = NameText::from("sample-note");
    tree.diagnose_with_metadata(zero, Offset::from(2_u32), note, meta);
    tree.set_syntax_acceptance(SyntaxAcceptance::Accepted);
    tree.leave_node(end);

    let embedded = EmbeddedText {
        text: NameText::from("ann"),
        mapping: EmbeddedMapping::WholeHost,
    };
    let root = tree.embed(Position::from(0_u32), embedded);
    assert_eq!(u32::from(root.0), 4_u32, "embedded segment follows");
    tree.enter_node(KindBits::from(KIND_EMBEDDED), FieldCode::NO_FIELD, zero);
    write_token(tree, KIND_EMBEDDED, 0_u32, 3_u32);
    tree.leave_node(Offset::from(3_u32));
}

/// Scoped fixture binding for one provider, writer, scratch buffer and visitor.
pub(crate) struct WalkUseCaseImpl<T>(
    /// Dependencies borrowed for this operation.
    T,
);

impl<T> From<T> for WalkUseCaseImpl<T> {
    fn from(parts: T) -> Self {
        Self(parts)
    }
}

impl WalkProviderServicePort for AllocatingLanguage {
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;

    type Scratch = EmptyScratchReader;
    fn parser_scratch(&self) -> Self::Scratch {
        EmptyScratchReader
    }
    const KIND_COUNT: Count = Count(5_usize);

    compact_methods! {
        fn capabilities(&self) -> &'static [OptionalCapability] { &[] }
        fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> { ParseConfigurationIdentity::literal(b"allocating-double-v1") }
        fn includes_expansions(&self, _: Relation) -> Expansions { Expansions::Excluded }
        fn named_declarations(&self) -> &'static [FileRelation] { &[] }
        fn recognizes(&self, _: SourcePath<'_>) -> Recognition { Recognition::Reads }
        fn skips(&self) -> &'static [SkippedDirectory] { &[] }
        fn source_words(&self) -> SourceWords { SourceWords::Undeclared }
        fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
            for (_, slot) in texts.iter().zip(out) {
                *slot = WordForm::NotIdentifier;
            }
        }
        fn unknown_reasons(&self) -> &'static [UnknownName] { &[] }
        fn uses_project(&self) -> ProjectUse { ProjectUse::Ignores }
    }
}

impl<Tree: TreeRead, V: ParsedVisitServicePort<AllocatingLanguage>> WalkServicePort
    for WalkUseCaseImpl<(
        &AllocatingLanguage,
        &mut Tree,
        &mut EmptyScratchReader,
        &mut V,
    )>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (provider, tree, _, visit) = &mut self.0;
        library_parse(request.source, *tree);
        let finished = tree.finished().as_ref();
        let mut state = AllocatingFile {
            tree: finished,
            file: request.file,
            greedy: provider.greedy_reader,
        };
        visit.visit(ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        Ok(())
    }
}
