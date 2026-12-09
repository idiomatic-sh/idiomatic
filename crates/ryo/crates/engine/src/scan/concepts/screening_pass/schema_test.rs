//! Unit tests for `screening_pass::schema` lend completeness, projections, and lazy checks view.

use super::schema::{
    FieldVocabulary, GroupViewInputs, lend_completeness, project_position_words,
    refresh_file_fields, with_checks_view,
};
use super::types::FileLend;
use crate::scan::concepts::answers::types::{AbsentWord, AnswerWords};
use crate::scan::concepts::crossing_origins::service::CrossingRegistry;
use crate::scan::concepts::file_inputs::types::{FileFactCache, WordSlice};
use crate::scan::concepts::file_relations::types::WordTranslationCache;
use crate::scan::concepts::file_visit::types::{GroupWorkerState, PreparedGroup};
use crate::scan::types::FileBytes;
use crate::screen::interface::ScreenFile as _;
use crate::screen::types::{Facts, ParseRecovery, ProjectionCoverage, ScreenScratch, Screens};
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{
    ByteSlice, Bytes, Demand, FactAnswer, FactSource, FileCompleteness, FileRows, FillCompleteness,
    FillExtent, NamedRequest, NumberedFile, RenderOutcome, RenderRequest, SourcePath, Symbols,
    SyntaxCompleteness, WalkError,
};
use ryo_operators::PreparedProgram;
use ryo_programs::InputSource;
use ryo_relations::{Catalog as _, CatalogService, FileId, LanguageName, Relation};
use ryo_store::{ColumnPoolService, Store, Stores};
use ryo_symbols::{Dictionary, FrozenDictionary};
use ryo_table::{
    CellKind, CellWord, Count, RowCount, StoreFactory as _, StoredRead as _, TableFill, WorkerShare,
};
use ryo_tree::FileTree;
use std::collections::BTreeMap;

#[test]
fn not_lent_produces_complete_lend_state_and_empty_projections() {
    let mut lend = FileLend::<dyn FactSource>::NotLent;
    let state = lend_completeness(&mut lend);
    assert_eq!(state.parse, ParseRecovery::Whole);
    assert_eq!(state.completeness.kinds, ProjectionCoverage::Complete);
    assert_eq!(state.fills_complete, FillCompleteness::Complete);

    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut words = Vec::new();
    project_position_words(&lend, FileBytes::from(&b"abc"[..]), &mut dict, &mut words);
    assert_eq!(words.len(), 0_usize);

    let mut fields = WordSlice::default();
    refresh_file_fields(&lend, FieldVocabulary::PerFile, &mut dict, &mut fields);
    assert_eq!(fields.as_slice(), []);
}

struct LazyCheckFacts {
    fills: usize,
}

impl FactSource for LazyCheckFacts {
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn fill(
        &mut self,
        relation: Relation,
        _: &Demand,
        _: &mut Dictionary,
        out: &mut dyn TableFill,
    ) -> FactAnswer {
        self.fills += 1_usize;
        for _ in CatalogService.kinds(relation) {
            let mut col = out.take();
            col.push(CellWord::from(0_u64));
            out.column(col);
        }
        FactAnswer::Answered(FillExtent::Whole)
    }
    fn fills_are_complete(&mut self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named(
        &mut self,
        _: NamedRequest<'_, '_>,
        _: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        Vec::new()
    }
    fn notes(&mut self, _: &FileTree, _: ByteSlice<'_>, _: &mut Bytes) {}
    fn render(
        &mut self,
        _: RenderRequest<'_>,
        _: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "Regression test verifies lazy catalog fill reachability during Screen::checks on a lent file."
)]
#[test]
fn with_checks_view_enables_lazy_catalog_fill_during_screen_checks() {
    type TestStore = Store<ColumnPoolService<Off>, Off>;
    let rel = *CatalogService
        .all()
        .iter()
        .find(|&&rel| CatalogService.kinds(rel) == [CellKind::File])
        .expect("single-file-column relation");
    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
        vec![InputSource::Filled(rel)],
        Vec::new(),
    );
    let group = PreparedGroup {
        bound,
        screens: Screens::empty(),
        dictionary: FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        kind_words: WordSlice::default(),
        fixed_field_words: WordSlice::default(),
        text_kinds: Box::new([]),
        place_to_binding: FxHashMap::default(),
        refusals: FxHashMap::default(),
        cut_places: FxHashSet::default(),
        crossings: CrossingRegistry::default(),
        requirement_bindings: Count::from(0_usize),
        requirement_programs: Count::from(0_usize),
    };
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let reader_store = factory.worker(WorkerShare(Count::from(1_usize)));
    let mut worker_group = GroupWorkerState::<TestStore> {
        buffers: ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize))),
        dictionary: ryo_symbols::intern::service::layer(&FrozenDictionary::default()),
        fact_cache: FileFactCache::new(
            Count::from(CatalogService.all().len()),
            FillCompleteness::Complete,
        ),
        file_word_cache: WordTranslationCache::default(),
        named_word_cache: WordTranslationCache::default(),
        reserved: ryo_table::table::service::reserved_words(CellWord::from(0_u64)),
        answer_words: AnswerWords::new(),
        screen_scratch: ScreenScratch::default(),
    };
    let hosted = FxHashMap::default();
    let tree = FileTree::default();
    let empty_tree = FileTree::default();
    let mut facts = LazyCheckFacts { fills: 0_usize };
    let mut fact_words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut named_words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let notes = Bytes::default();
    let fields = ryo_language::FieldNames(Vec::new());
    let mut symbols = Symbols::default();
    let mut num_file = NumberedFile {
        tree: &tree,
        words: &[],
        fields: &fields,
        completeness: FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        },
        facts: &mut facts,
        fact_words: &mut fact_words,
        named_words: &mut named_words,
        notes: &notes,
    };
    let mut lend = FileLend::Lent {
        file: &mut num_file,
        symbols: &mut symbols,
    };
    let lend_state = lend_completeness(&mut lend);
    let view_inputs = GroupViewInputs {
        file_id: FileId::from(0_u32),
        path: SourcePath::from("a.src"),
        source: FileBytes::from(&b"abc"[..]),
        lend_state,
        position_words: None,
        group: &group,
        field_words: &[],
        vocab: FieldVocabulary::Fixed,
        reader_store: &reader_store,
        hosted: &hosted,
        walk: None,
    };
    let lang = LanguageName::from("test".to_owned());
    let lazy_rows = with_checks_view(
        &view_inputs,
        &lang,
        &empty_tree,
        &mut lend,
        &mut worker_group,
        &[],
        |view, _| match view.facts(rel) {
            Facts::Rows(reader) => reader.rows(),
            Facts::Unknown => panic!("expected lazy fill rows in checks screen view"),
        },
    );
    assert_eq!(lazy_rows, RowCount::from(1_usize));
    assert_eq!(facts.fills, 1_usize);
    worker_group
        .fact_cache
        .release_all(&mut worker_group.buffers);
}
