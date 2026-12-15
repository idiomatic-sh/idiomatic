//! Unit tests for `upfront_fill::service`.

use super::service::collect_upfront_relations;
use super::types::{GroupRuleEntry, UpfrontFillContext};
use crate::scan::concepts::answers::types::{AbsentWord, AnswerWords};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::CrossingRegistry;
use crate::scan::concepts::crossing_origins::types::{
    FileTablesRequest, ProjectFileRead, WitnessAvailability,
};
use crate::scan::concepts::fact_access::types::NoFactSource;
use crate::scan::concepts::file_inputs::types::{FileFactCache, RelationSlot, WordSlice};
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, LanguageWalkSnapshot, WordTranslationCache,
};
use crate::scan::concepts::file_visit::types::{
    GroupWorkerState, PreparedGroup, UpfrontRelationIndex,
};
use crate::scan::errors::FileRefusal;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{
    BindingLayout, EnabledRules, ExecutablePermission, FileBytes, FileLanguage, FileRead,
    ProjectNotes, ScanFile, SelectionNumber,
};
use crate::screen::types::{ScreenScratch, Screens, Verdict};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{
    FilePath, FileProject, LanguageNaming, NoteRequest, ObservedEntries, ObservedEntryState,
    ProjectSearchScope, RootPath, SourcePath,
};
use ryo_operators::{PlanNodeId, PreparedProgram, RuleOrdinal};
use ryo_plan::{lower::types::BindingNumber, partition::types::RuleCut};
use ryo_programs::{BindEntry, BoundEmit, BoundRule, FilledRead, RuleReads};
use ryo_relations::{
    CatalogService, DescriptionService,
    catalog::interface::Catalog as _,
    catalog::types::{FactForm, Provenance, Relation, RowScope},
    cells::types::FileId,
    description::interface::Description as _,
    description::types::LanguageName,
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::{
    table::{
        schema::ColumnNumber,
        types::{CellWord, Count},
    },
    table_fill::interface::TableFillServicePort as TableFill,
    tables::types::WorkerShare,
};
use std::collections::BTreeMap;
use std::path::Path;

fn make_group(bound: ryo_programs::BoundPrograms, walk: LanguageWalkSnapshot) -> PreparedGroup {
    PreparedGroup {
        bound,
        screens: Screens::empty(),
        dictionary: FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        reserved: crate::scan::service_test::fake_store::table(instrumentation::Off)
            .reserved_words(CellWord::from(0_u64)),
        kind_words: WordSlice::default(),
        fixed_field_words: WordSlice::default(),
        text_kinds: Box::new([]),
        walk,
        place_to_binding: FxHashMap::default(),
        refusals: FxHashMap::default(),
        cut_places: FxHashSet::default(),
        crossings: CrossingRegistry::default(),
        upfront_index: UpfrontRelationIndex::default(),
        release_schedule: crate::scan::concepts::file_visit::types::ReleaseSchedule::default(),
        requirement_bindings: Count::from(1_usize),
        requirement_programs: Count::from(0_usize),
    }
}

#[test]
fn collect_upfront_relations_skips_excluded_bindings_and_builds_entry() {
    let snapshot = CatalogSnapshot::capture(&CatalogService);
    let entry = GroupRuleEntry {
        rule_index: Count::from(0_usize),
        binding: BindingNumber(Count::from(0_usize)),
        layout: BindingLayout::NoneNeeded,
    };
    assert_eq!(entry.binding, BindingNumber(Count::from(0_usize)));

    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::types::StepNodes::from(BTreeMap::new()),
        Vec::new(),
        Vec::new(),
    );
    let group = make_group(bound, LanguageWalkSnapshot::default());
    let rels = collect_upfront_relations(
        &snapshot,
        &group,
        &[BindingNumber(Count::from(0_usize))],
        &[Verdict::Skip],
    );
    assert_eq!(rels, []);
}

#[test]
fn collect_upfront_relations_keeps_covered_filled_semantic_relations_lazy() {
    let snapshot = CatalogSnapshot::capture(&CatalogService);
    let all = CatalogService.all();
    let node_rel = *all
        .iter()
        .find(|&&rel| matches!(CatalogService.fact_form(rel), FactForm::NodeTable(_)))
        .expect("node table relation");
    let filled_rels: Vec<Relation> = all
        .iter()
        .copied()
        .filter(|&rel| {
            matches!(CatalogService.fact_form(rel), FactForm::Filled { .. })
                && DescriptionService.provenance_of(rel) != Provenance::Engine
                && CatalogService.scope_of(rel) != RowScope::Project
        })
        .take(2_usize)
        .collect();
    assert_eq!(filled_rels.len(), 2_usize);
    let covered_lazy_rel = filled_rels[0];
    let absent_rel = filled_rels[1];

    let binding_num = BindingNumber(Count::from(0_usize));
    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::types::StepNodes::from(BTreeMap::new()),
        Vec::new(),
        vec![BindEntry {
            rule: RuleOrdinal::from(0_u32),
            binding: binding_num,
            result: Ok(BoundRule {
                emit: BoundEmit {
                    node: PlanNodeId::from(0_u32),
                    subject: ColumnNumber::from(0_u32),
                    key: Box::new([]),
                },
                cut: RuleCut::FileLocal,
                reads: RuleReads {
                    filled: Box::new([
                        FilledRead {
                            relation: node_rel,
                            demand: ryo_operators::Demand::Exists,
                        },
                        FilledRead {
                            relation: covered_lazy_rel,
                            demand: ryo_operators::Demand::Exists,
                        },
                        FilledRead {
                            relation: absent_rel,
                            demand: ryo_operators::Demand::Exists,
                        },
                    ]),
                    declared: Box::new([]),
                    tree: Box::new([]),
                    hosted: Box::new([]),
                },
                crossings: Box::new([]),
            }),
        }],
    );
    let mut walk = LanguageWalkSnapshot::default();
    let _inserted = walk.absent_coverage.insert(absent_rel);
    let group = make_group(bound, walk);

    let upfront = collect_upfront_relations(&snapshot, &group, &[binding_num], &[Verdict::Run]);
    assert!(upfront.contains(&node_rel), "node tables filled up front");
    assert!(upfront.contains(&absent_rel), "absent rel filled up front");
    assert!(
        !upfront.contains(&covered_lazy_rel),
        "covered provider-filled semantic relations must remain lazy before Screen::checks"
    );
}

struct MalformedWitnessProject;
impl<K: instrumentation::Instruments> ProjectTables<K> for MalformedWitnessProject {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }
    fn witness<W>(
        &self,
        _relation: Relation,
        _path: SourcePath<'_>,
        _file: FileId,
        _words: &mut Dictionary,
        output: &mut W,
    ) -> WitnessAvailability
    where
        W: TableFill,
    {
        // Write 1 column when the project relation requires more, triggering TableError.
        let mut col = output.take();
        col.push(CellWord::from(1_u64));
        output.column(col);
        WitnessAvailability::Known
    }
    fn file_tables<O, W>(
        &self,
        _request: FileTablesRequest<'_, O, W>,
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        O: FileProject,
        W: TableFill,
    {
        Ok(ProjectFileRead {
            partial: Vec::new(),
            visit_projects: Count::from(0_usize),
        })
    }
}

struct DummyObserve(ProjectSearchScope);
impl FileProject for DummyObserve {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }
    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "Regression test verifies malformed ProjectTables::witness TableError propagates into slot refusal."
)]
#[test]
fn fill_project_witness_propagates_table_error_into_slot_refusal() {
    let snapshot = CatalogSnapshot::capture(&CatalogService);
    let project_rel = *CatalogService
        .all()
        .iter()
        .find(|&&rel| {
            CatalogService.scope_of(rel) == RowScope::Project
                && CatalogService.kinds(rel).len() > 1_usize
        })
        .expect("multi-column project relation");
    let binding_num = BindingNumber(Count::from(0_usize));
    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::types::StepNodes::from(BTreeMap::new()),
        Vec::new(),
        vec![BindEntry {
            rule: RuleOrdinal::from(0_u32),
            binding: binding_num,
            result: Ok(BoundRule {
                emit: BoundEmit {
                    node: PlanNodeId::from(0_u32),
                    subject: ColumnNumber::from(0_u32),
                    key: Box::new([]),
                },
                cut: RuleCut::FileLocal,
                reads: RuleReads {
                    filled: Box::new([FilledRead {
                        relation: project_rel,
                        demand: ryo_operators::Demand::Exists,
                    }]),
                    declared: Box::new([]),
                    tree: Box::new([]),
                    hosted: Box::new([]),
                },
                crossings: Box::new([]),
            }),
        }],
    );
    let group = make_group(bound, LanguageWalkSnapshot::default());
    let stores = Store::default();
    let mut worker_group = GroupWorkerState {
        buffers: ryo_operators::FileBuffers::from(stores.worker(WorkerShare(Count::from(1_usize)))),
        dictionary: ryo_symbols::factory::new(instrumentation::Off)
            .layer(&FrozenDictionary::default()),
        fact_cache: FileFactCache::new(Count::from(CatalogService.all().len())),
        file_word_cache: WordTranslationCache::default(),
        named_word_cache: WordTranslationCache::default(),
        reserved: crate::scan::service_test::fake_store::table(instrumentation::Off)
            .reserved_words(CellWord::from(0_u64)),
        answer_words: AnswerWords::new(),
        screen_scratch: ScreenScratch::default(),
        lines_interned: ryo_tree::tree_read::types::Presence::Absent,
    };
    let entries = [GroupRuleEntry {
        rule_index: Count::from(0_usize),
        binding: binding_num,
        layout: BindingLayout::Selected(Count::from(0_usize)),
    }];
    let observe = DummyObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let projects = [MalformedWitnessProject];
    let file = ScanFile {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.src"),
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&b""[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: SelectionNumber::from(0_u32),
            rules: &[],
        },
        naming: LanguageNaming::Detected,
        observe: &observe,
        project_tables: &projects,
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root: &root,
    };
    let lang = LanguageName::from("test".to_owned());
    let fill_ctx = UpfrontFillContext {
        catalog: &snapshot,
        group: &group,
        entries: &entries,
        binding_nums: &[binding_num],
        verdicts: &[Verdict::Run],
        language_name: &lang,
        source_bytes: Count::from(0_usize),
        file: &file,
    };
    super::service::UpfrontWords::new(
        ryo_symbols::factory::new(instrumentation::Off),
        crate::scan::service_test::fake_store::table(instrumentation::Off),
        ryo_tree::trees::interface::TreesServicePort::lookup(
            &crate::scan::service_test::fake_store::trees(instrumentation::Off),
        )
        .clone(),
    )
    .fill_group_upfront::<_, _, _, NoFactSource, instrumentation::Off>(
        &fill_ctx,
        None,
        &mut worker_group,
    );
    let ord = Count::from(usize::from(CatalogService.number_of(project_rel)));
    let slot = worker_group
        .fact_cache
        .slot(ord)
        .and_then(std::cell::OnceCell::get)
        .expect("witness refusal stored in slot");
    assert!(matches!(
        slot,
        RelationSlot::Refused(FileRefusal::Fill { .. })
    ));
    worker_group
        .fact_cache
        .release_all(&mut worker_group.buffers);
}

fn make_worker_group(stores: &Store) -> GroupWorkerState<Store> {
    GroupWorkerState {
        buffers: ryo_operators::FileBuffers::from(stores.worker(WorkerShare(Count::from(1_usize)))),
        dictionary: ryo_symbols::factory::new(instrumentation::Off)
            .layer(&FrozenDictionary::default()),
        fact_cache: FileFactCache::new(Count::from(CatalogService.all().len())),
        file_word_cache: WordTranslationCache::default(),
        named_word_cache: WordTranslationCache::default(),
        reserved: crate::scan::service_test::fake_store::table(instrumentation::Off)
            .reserved_words(CellWord::from(0_u64)),
        answer_words: AnswerWords::new(),
        screen_scratch: ScreenScratch::default(),
        lines_interned: ryo_tree::tree_read::types::Presence::Absent,
    }
}

fn make_single_read_group(binding_num: BindingNumber, rel: Relation) -> PreparedGroup {
    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::types::StepNodes::from(BTreeMap::new()),
        Vec::new(),
        vec![BindEntry {
            rule: RuleOrdinal::from(0_u32),
            binding: binding_num,
            result: Ok(BoundRule {
                emit: BoundEmit {
                    node: PlanNodeId::from(0_u32),
                    subject: ColumnNumber::from(0_u32),
                    key: Box::new([]),
                },
                cut: RuleCut::FileLocal,
                reads: RuleReads {
                    filled: Box::new([FilledRead {
                        relation: rel,
                        demand: ryo_operators::Demand::Exists,
                    }]),
                    declared: Box::new([]),
                    tree: Box::new([]),
                    hosted: Box::new([]),
                },
                crossings: Box::new([]),
            }),
        }],
    );
    make_group(bound, LanguageWalkSnapshot::default())
}

#[test]
fn filesystem_line_does_zero_work_when_undemanded_or_skipped() {
    let snapshot = CatalogSnapshot::capture(&CatalogService);
    let binding_num = BindingNumber(Count::from(0_usize));
    let line_ord = Count::from(usize::from(
        CatalogService.number_of(Relation::FilesystemLine),
    ));
    let stores = Store::default();
    let observe = DummyObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let projects: [MalformedWitnessProject; 0] = [];
    let entries = [GroupRuleEntry {
        rule_index: Count::from(0_usize),
        binding: binding_num,
        layout: BindingLayout::NoneNeeded,
    }];
    let lang = LanguageName::from("test".to_owned());
    let sample_bytes = b"line_one\r\nline_two\nline_three";
    let file = ScanFile {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.src"),
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&sample_bytes[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: SelectionNumber::from(0_u32),
            rules: &[],
        },
        naming: LanguageNaming::Detected,
        observe: &observe,
        project_tables: &projects,
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root: &root,
    };

    let run_case = |rel: Relation, verdict: Verdict| -> (bool, u64) {
        let group = make_single_read_group(binding_num, rel);
        let mut wg = make_worker_group(&stores);
        let ctx = UpfrontFillContext {
            catalog: &snapshot,
            group: &group,
            entries: &entries,
            binding_nums: &[binding_num],
            verdicts: &[verdict],
            language_name: &lang,
            source_bytes: Count::from(sample_bytes.len()),
            file: &file,
        };
        super::service::UpfrontWords::new(
            ryo_symbols::factory::new(instrumentation::Off),
            crate::scan::service_test::fake_store::table(instrumentation::Off),
            ryo_tree::trees::interface::TreesServicePort::lookup(
                &crate::scan::service_test::fake_store::trees(instrumentation::Off),
            )
            .clone(),
        )
        .fill_group_upfront::<_, _, _, NoFactSource, instrumentation::Off>(&ctx, None, &mut wg);
        let populated = wg
            .fact_cache
            .slot(line_ord)
            .and_then(std::cell::OnceCell::get)
            .is_some();
        let interned =
            u64::from(ryo_symbols::factory::new(instrumentation::Off).count(&wg.dictionary));
        wg.fact_cache.release_all(&mut wg.buffers);
        (populated, interned)
    };

    // 1) Undemanded (only FilesystemLineCount read) -> 0 work, 0 interned words.
    assert_eq!(
        run_case(Relation::FilesystemLineCount, Verdict::Run),
        (false, 0_u64)
    );
    // 2) Demanded by skipped rule -> 0 work, 0 interned words.
    assert_eq!(
        run_case(Relation::FilesystemLine, Verdict::Skip),
        (false, 0_u64)
    );
    // 3) Demanded by surviving rule -> populated with all 3 lines.
    assert_eq!(
        run_case(Relation::FilesystemLine, Verdict::Run),
        (true, 3_u64)
    );
}

#[test]
fn collect_upfront_relations_defers_asked_first_semantic_fills_and_indexes_upfront_only() {
    use super::service::build_upfront_relation_index;

    let snapshot = CatalogSnapshot::capture(&CatalogService);
    let filled_rels: Vec<Relation> = CatalogService
        .all()
        .iter()
        .copied()
        .filter(|&rel| {
            matches!(CatalogService.fact_form(rel), FactForm::Filled { .. })
                && DescriptionService.provenance_of(rel) != Provenance::Engine
                && CatalogService.scope_of(rel) != RowScope::Project
        })
        .take(2_usize)
        .collect();
    assert_eq!(filled_rels.len(), 2_usize);
    let mut asked_sorted = filled_rels;
    asked_sorted.sort_unstable();
    let (rel_a, rel_b) = (asked_sorted[0], asked_sorted[1]);

    let b0 = BindingNumber(Count::from(0_usize));
    let b1 = BindingNumber(Count::from(1_usize));
    let make_entry = |binding: BindingNumber, rels: &[Relation]| BindEntry {
        rule: RuleOrdinal::from(0_u32),
        binding,
        result: Ok(BoundRule {
            emit: BoundEmit {
                node: PlanNodeId::from(0_u32),
                subject: ColumnNumber::from(0_u32),
                key: Box::new([]),
            },
            cut: RuleCut::FileLocal,
            reads: RuleReads {
                filled: rels
                    .iter()
                    .copied()
                    .map(|relation| FilledRead {
                        relation,
                        demand: ryo_operators::Demand::Exists,
                    })
                    .collect(),
                declared: Box::new([]),
                tree: Box::new([]),
                hosted: Box::new([]),
            },
            crossings: Box::new([]),
        }),
    };
    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::types::StepNodes::from(BTreeMap::new()),
        Vec::new(),
        vec![
            make_entry(b0, &[rel_a, Relation::FilesystemLine]),
            make_entry(b1, &[rel_b, Relation::FilesystemFile]),
        ],
    );
    let walk = LanguageWalkSnapshot::default();
    let asked_first: Box<[Relation]> = vec![rel_a, rel_b].into_boxed_slice();
    let index = build_upfront_relation_index(&snapshot, &walk, &bound, Count::from(2_usize));
    let mut group = make_group(bound, walk);
    group.screens.asked_first = asked_first;
    group.upfront_index = index;

    let rels =
        collect_upfront_relations(&snapshot, &group, &[b0, b1], &[Verdict::Skip, Verdict::Run]);
    assert_eq!(
        rels,
        vec![Relation::FilesystemFile],
        "covered asked_first semantic relations must stay lazy; only upfront-eligible relations of non-Skip bindings are collected"
    );

    let all_skipped = collect_upfront_relations(
        &snapshot,
        &group,
        &[b0, b1],
        &[Verdict::Skip, Verdict::Skip],
    );
    assert_eq!(all_skipped, []);
}
