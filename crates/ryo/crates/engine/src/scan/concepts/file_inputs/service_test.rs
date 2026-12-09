//! Unit tests for `FileInputs` (`ScreenFile` + `PlanInputs`) and `FileResources` (`Resources` + `RenderRows`).

use super::types::{FileFactCache, FileInputs, FileResources, LentProvider};
use crate::scan::concepts::file_relations::types::{ExtentBounds, WordTranslationCache};
use crate::scan::types::FileBytes;
use crate::screen::interface::ScreenFile;
use crate::screen::types::{Completeness, Facts, ParseRecovery, ProjectionCoverage, RowsKnown};
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::{
    ByteSlice, Bytes, Demand, FactAnswer, FactSource, FileCompleteness, FileRows, FillCompleteness,
    FillExtent, NamedRequest, RenderOutcome, RenderRequest, SourcePath, SyntaxCompleteness,
    WalkError,
};
use ryo_operators::{
    FieldWords, PlanInputs, PreparedProgram, RenderContext, RenderRows as _, Resources as _,
};
use ryo_programs::InputSource;
use ryo_relations::{Catalog as _, CatalogService, FileId, LanguageName, Relation};
use ryo_store::{ColumnPoolService, Stores};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern as _, Lookup as _, TextBytes, TextId};
use ryo_table::{
    CellWord, Count, RowCount, StoreFactory as _, StoredRead as _, TableFill, WorkerShare,
};
use ryo_tree::FileTree;
use std::cell::RefCell;
use std::collections::BTreeMap;

struct CountingFacts {
    fills: usize,
    rendered_text: &'static [u8],
}

impl FactSource for CountingFacts {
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
        words: &mut Dictionary,
        out: &mut dyn TableFill,
    ) -> FactAnswer {
        self.fills += 1_usize;
        for kind in CatalogService.kinds(relation) {
            let mut col = out.take();
            let val = match kind {
                ryo_table::CellKind::Symbol => {
                    let id = words.intern(TextBytes::from(&b"sym"[..]));
                    CellWord::from(u64::from(u32::from(id)))
                }
                ryo_table::CellKind::File
                | ryo_table::CellKind::Node
                | ryo_table::CellKind::Span
                | ryo_table::CellKind::Number
                | ryo_table::CellKind::Flag => CellWord::from(0_u64),
            };
            col.push(val);
            out.column(col);
        }
        FactAnswer::Answered(FillExtent::Whole)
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
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        let id = words.intern(TextBytes::from(self.rendered_text));
        Ok(RenderOutcome::Rendered(id))
    }
}

#[test]
fn screen_and_plan_inputs_share_one_fill_per_relation() {
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let reader_store = factory.worker(WorkerShare(Count::from(1_usize)));
    let mut run_words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let run_words_view = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut file_words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut facts = CountingFacts {
        fills: 0_usize,
        rendered_text: b"rendered",
    };

    let rel = *CatalogService
        .all()
        .iter()
        .find(|&&rel| CatalogService.kinds(rel) == [ryo_table::CellKind::File])
        .expect("single-file-column relation");
    let bound = ryo_programs::bind::service::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
        vec![InputSource::Filled(rel)],
        Vec::new(),
    );
    let cache = FileFactCache::new(
        Count::from(CatalogService.all().len()),
        FillCompleteness::Complete,
    );
    let facts_cell = RefCell::new(&mut facts);
    let file_words_cell = RefCell::new(&mut file_words);
    let buffers_cell = RefCell::new(&mut buffers);
    let run_words_cell = RefCell::new(&mut run_words);
    let word_cache_cell = RefCell::new(WordTranslationCache::default());
    let reserved = ryo_table::table::service::reserved_words(CellWord::from(0_u64));
    let lang = LanguageName::from("test-lang".to_owned());
    let tree = FileTree::default();
    let hosted = FxHashMap::default();
    let named = FxHashMap::default();
    let named_err = FxHashMap::default();
    let project = FxHashMap::default();

    let inputs = FileInputs {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.src"),
        source: FileBytes::from(&b"abc"[..]),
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
        provider: Some(LentProvider {
            facts: &facts_cell,
            file_words: &file_words_cell,
            language: &lang,
            bounds: ExtentBounds {
                home: FileId::from(0_u32),
                elements: Count::from(1_usize),
                bytes: Count::from(3_usize),
            },
            reserved: &reserved,
            word_cache: &word_cache_cell,
        }),
        hosted: &hosted,
        named_tables: &named,
        named_errors: &named_err,
        project_tables: &project,
        partial_snapshot: &[],
        run_words_view: &run_words_view,
        lazy_buffers: Some(&buffers_cell),
        lazy_run_words: Some(&run_words_cell),
        walk: None,
    };

    assert_eq!(inputs.rows_known(rel), RowsKnown::Unknown);
    match ScreenFile::facts(&inputs, rel) {
        Facts::Rows(reader) => assert_eq!(reader.rows(), RowCount::from(1_usize)),
        Facts::Unknown => panic!("expected lazy fill rows"),
    }
    assert_eq!(inputs.rows_known(rel), RowsKnown::Rows);
    assert!(matches!(
        PlanInputs::facts(&inputs, 0_u32.into()),
        ryo_operators::FactRows::Lent(_)
    ));
    assert_eq!(facts_cell.borrow().fills, 1_usize);
}

#[test]
fn file_resources_renders_and_translates_by_spelling() {
    let mut run_words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut file_words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut facts = CountingFacts {
        fills: 0_usize,
        rendered_text: b"fmt(x)",
    };
    let facts_cell = RefCell::new(&mut facts);
    let file_words_cell = RefCell::new(&mut file_words);
    let paths = [SourcePath::from("src/file.src")];
    let mut resources = FileResources {
        symbols: &mut run_words,
        paths: &paths,
        absent: TextId::from(0_u32),
        source: FileBytes::from(&b"x"[..]),
        facts: Some(&facts_cell),
        file_words: Some(&file_words_cell),
    };
    let _cap_ok = resources
        .capture_path(CellWord::from(0_u64))
        .expect("capture 0");
    let _cap_err = resources
        .capture_path(CellWord::from(9_u64))
        .expect_err("capture 9");

    let ctx = RenderContext::from("expr".to_owned());
    let req = RenderRequest {
        node: 0_u32.into(),
        context: &ctx,
    };
    let mut received = None;
    {
        let mut renderer = resources.renderer();
        renderer
            .render(std::iter::once(req), |outcome| {
                received = Some(outcome);
                Ok(())
            })
            .expect("render");
    }
    let Some(RenderOutcome::Rendered(run_id)) = received else {
        panic!("expected rendered outcome");
    };
    assert_eq!(
        resources.symbols().text(run_id),
        TextBytes::from(&b"fmt(x)"[..])
    );
}
