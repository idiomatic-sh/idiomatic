//! Unit tests for `FileInputs` (`PlanInputs` refused/typed errors) and `FileResources`.

use super::service::fill_catalog_relation;
use super::types::{
    FileFactCache, FileInputs, FileResources, FillTiming, LazyFillState, LentProvider, RunWordsView,
};
use crate::scan::concepts::file_relations::types::{ExtentBounds, WordTranslationCache};
use crate::scan::errors::FileRefusal;
use crate::scan::types::FileBytes;
use crate::screen::interface::ScreenFile as _;
use crate::screen::types::{Completeness, ParseRecovery, ProjectionCoverage, RowsKnown};
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::{
    ByteSlice, Bytes, Demand, FactAnswer, FactSource, FileCompleteness, FileRows, FillCompleteness,
    FillExtent, FillerSentence, NamedRequest, PartialRows, RenderOutcome, RenderRequest,
    SourcePath, SyntaxCompleteness, WalkError,
};
use ryo_operators::{
    FactRows, FieldWords, OperatorFault, PlanInputs, PreparedProgram, RenderContext,
    RenderRows as _, Resources as _,
};
use ryo_programs::InputSource;
use ryo_relations::{
    AbsenceCause, Catalog as _, CatalogService, FileId, LanguageName, Missing, Relation,
};
use ryo_store::{ColumnPoolService, Stores};
use ryo_symbols::{Dictionary, FrozenDictionary, TextId};
use ryo_table::{
    CellWord, Count, Position, RowCount, StoreFactory as _, StoredRead as _, TableFill,
    Tables as _, WorkerShare,
};
use ryo_tree::FileTree;
use std::cell::RefCell;
use std::collections::BTreeMap;

#[test]
fn resources_resolves_paths_and_refuses_render_without_numbered_file() {
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let paths = [SourcePath::from("src/main.txt")];
    let mut resources = FileResources::<dyn FactSource> {
        symbols: &mut dict,
        paths: &paths,
        absent: TextId::from(0_u32),
        source: FileBytes::from(&b"hello"[..]),
        facts: None,
        file_words: None,
    };
    assert_eq!(
        <&[u8]>::from(resources.path(CellWord::from(0_u64))),
        b"src/main.txt"
    );
    assert_eq!(<&[u8]>::from(resources.path(CellWord::from(99_u64))), b"");
    let _capture = resources
        .capture_path(CellWord::from(0_u64))
        .expect("capture path");
    assert!(matches!(
        resources.capture_path(CellWord::from(99_u64)),
        Err(OperatorFault::UnboundCaptureFile)
    ));
    let ctx = RenderContext::from("expr".to_owned());
    let req = RenderRequest {
        node: Position::from(0_u32),
        context: &ctx,
    };
    let mut renderer = resources.renderer();
    let res = renderer.render(core::iter::once(req), |_| Ok(()));
    assert!(matches!(res, Err(OperatorFault::RenderRefused { .. })));
}

struct ModeFacts {
    mode: u8,
}

impl FactSource for ModeFacts {
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn fill(
        &mut self,
        relation: Relation,
        _demand: &Demand,
        _words: &mut Dictionary,
        out: &mut dyn TableFill,
    ) -> FactAnswer {
        match self.mode {
            0 => FactAnswer::Refused(AbsenceCause::NoSuchConstruct),
            1 => FactAnswer::Refused(AbsenceCause::NotYetRead),
            2 => {
                for _ in CatalogService.kinds(relation) {
                    let empty = out.take();
                    out.column(empty);
                }
                FactAnswer::Partial(PartialRows {
                    cause: FillerSentence::from("partial".to_owned()),
                    missing: Missing::Any,
                })
            }
            _ => {
                let mut col = out.take();
                col.push(CellWord::from(1_u64));
                out.column(col);
                let extra = out.take();
                out.column(extra);
                FactAnswer::Answered(FillExtent::Whole)
            }
        }
    }
    fn fills_are_complete(&mut self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named(
        &mut self,
        _request: NamedRequest<'_, '_>,
        _out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        Vec::new()
    }
    fn notes(&mut self, _tree: &FileTree, _bytes: ByteSlice<'_>, _out: &mut Bytes) {}
    fn render(
        &mut self,
        _request: RenderRequest<'_>,
        _words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "Single test exercises all four FactAnswer modes (Refused, Partial, NotYetRead, malformed Fill) over one fixture."
)]
#[test]
fn refused_relation_is_empty_table_and_partial_does_not_mark_hard_lazy_failure() {
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let reader_store = factory.worker(WorkerShare(Count::from(1_usize)));
    let mut run_words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut file_words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let rel = *CatalogService
        .all()
        .iter()
        .find(|&&rel| CatalogService.kinds(rel) == [ryo_table::CellKind::File])
        .expect("single-file-column relation");
    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
        vec![InputSource::Filled(rel)],
        Vec::new(),
    );
    let reserved = ryo_table::table::service::reserved_words(CellWord::from(0_u64));
    let lang = LanguageName::from("test-lang".to_owned());
    let tree = FileTree::default();
    let hosted = FxHashMap::default();
    let named = FxHashMap::default();
    let named_err = FxHashMap::default();
    let project = FxHashMap::default();

    for mode in [0_u8, 1_u8, 2_u8, 3_u8] {
        let mut facts = ModeFacts { mode };
        let mut cache = FileFactCache::new(
            Count::from(CatalogService.all().len()),
            FillCompleteness::Complete,
        );
        let facts_cell = RefCell::new(&mut facts);
        let file_words_cell = RefCell::new(&mut file_words);
        let word_cache_cell = RefCell::new(WordTranslationCache::default());
        let provider = LentProvider {
            facts: &facts_cell,
            file_words: &file_words_cell,
            language: &lang,
            bounds: ExtentBounds {
                home: FileId::from(0_u32),
                elements: Count::from(1_usize),
                bytes: Count::from(0_usize),
            },
            reserved: &reserved,
            word_cache: &word_cache_cell,
        };
        let fill_res = fill_catalog_relation(
            &CatalogService,
            rel,
            &Demand::Exists,
            &provider,
            &cache,
            &mut buffers,
            &mut run_words,
            FillTiming::Lazy,
        );
        let refusal_cell = RefCell::new(None);
        let inputs = FileInputs::<_, ModeFacts, _> {
            file: FileId::from(0_u32),
            path: SourcePath::from("a.src"),
            source: FileBytes::from(&b""[..]),
            tree: &tree,
            parse: ParseRecovery::Whole,
            completeness: Completeness {
                kinds: ProjectionCoverage::Complete,
                fields: ProjectionCoverage::Complete,
                words: ProjectionCoverage::Complete,
            },
            position_words: None,
            kind_words: &[],
            field_words: FieldWords::Fixed(&[]),
            text_kinds: &[],
            bound: &bound,
            catalog: &CatalogService,
            reader_store: &reader_store,
            cache: &cache,
            provider: None,
            hosted: &hosted,
            named_tables: &named,
            named_errors: &named_err,
            project_tables: &project,
            partial_snapshot: &[],
            run_words_view: RunWordsView::Borrowed(&run_words),
            lazy_buffers: None,
            refusal_out: Some(&refusal_cell),
            walk: None,
        };
        match mode {
            0 => {
                assert!(fill_res.is_ok());
                assert_eq!(cache.lazy_state(), LazyFillState::Clean);
                assert_eq!(inputs.rows_known(rel), RowsKnown::NoRows);
                match PlanInputs::facts(&inputs, 0_u32.into()) {
                    FactRows::Lent(tbl) => {
                        assert_eq!(reader_store.read(&tbl).rows(), RowCount::from(0_usize));
                    }
                    FactRows::Refused(err) => panic!("expected empty table, got {err:?}"),
                }
            }
            1 | 2 => {
                assert!(fill_res.is_ok());
                assert_eq!(cache.lazy_state(), LazyFillState::Clean);
                assert_eq!(cache.partials_snapshot().len(), 1_usize);
                assert_eq!(inputs.rows_known(rel), RowsKnown::Unknown);
                assert!(matches!(
                    PlanInputs::facts(&inputs, 0_u32.into()),
                    FactRows::Lent(_)
                ));
            }
            _ => {
                assert!(matches!(fill_res, Err(FileRefusal::Fill { .. })));
                assert_eq!(cache.lazy_state(), LazyFillState::Failed);
                assert_eq!(cache.lazy_failed_snapshot(), vec![rel]);
                assert!(matches!(
                    PlanInputs::facts(&inputs, 0_u32.into()),
                    FactRows::Refused(_)
                ));
                assert!(matches!(
                    refusal_cell.into_inner(),
                    Some(FileRefusal::Fill { .. })
                ));
            }
        }
        cache.release_all(&mut buffers);
    }
}
