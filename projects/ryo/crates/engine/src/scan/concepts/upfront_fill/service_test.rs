//! Unit tests for `upfront_fill::service`.

use super::interface::{GroupFillServicePort as _, UpfrontFillServicePort};
use super::types::FillStage;
use super::types::{GroupRuleEntry, UpfrontFillContext};
use crate::answers::types::AnswerWords;
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::project_tables::interface::{FileTablesServicePort, WitnessServicePort};
use crate::project_tables::types::FileTablesRequest;
use crate::project_tables::types::ProjectFileRead;
use crate::project_tables::types::WitnessAvailability;
use crate::scan::concepts::crossing_origins::types::CrossingRegistry;
use crate::scan::concepts::fact_access::service_test::RefusingFile;
use crate::scan::concepts::file_inputs::interface::{
    CacheResetServicePort as _, FileInputsServicePort,
};
use crate::scan::concepts::file_inputs::types::{FileFactCache, RelationSlot, WordSlice};
use crate::scan::concepts::file_relations::types::{LanguageWalkSnapshot, WordTranslationCache};
use crate::scan::concepts::file_visit::types::{
    GroupWorkerState, PreparedGroup, ReleaseSchedule, UpfrontRelationIndex,
};
use crate::scan::concepts::screening_pass::types::FileLend;
use crate::scan::concepts::{file_inputs, file_relations};
use crate::scan::errors::FileRefusal;
use crate::scan::service_test::{self, fake_store};
use crate::scan::types::AbsentWord;
use crate::scan::types::{
    BindingLayout, EnabledRules, ExecutablePermission, FileBytes, FileLanguage, FileRead,
    ProjectNotes, ScanFile, SelectionNumber,
};
use crate::screen::types::{ScreenScratch, Screens, Verdict};
use fake_store::Store;
use instrumentation::{Instruments, Off};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_operators::prepare::types::Demand;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_programs::bind::types::{BoundParts, InputSource};
use ryo_symbols::lookup::types::TextCount;

use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::lower::types::{BindingNumber, StepNodes};
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::types::BindEntry;
use ryo_programs::bind::types::BoundEmit;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::bind::types::BoundRule;
use ryo_programs::bind::types::FilledRead;
use ryo_programs::bind::types::RuleReads;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::{FactForm, Provenance, Relation, RowScope};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::interface::DescriptionServicePort as _;
use ryo_relations::description::types::LanguageName;

use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellWord, Count};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_tree::tree_read::types::Presence;
use ryo_tree::trees::interface::TreesServicePort;
use std::cell::OnceCell;
use std::collections::BTreeMap;

fn make_group(bound: BoundPrograms, walk: LanguageWalkSnapshot) -> PreparedGroup {
    PreparedGroup {
        bound,
        screens: Screens::empty(),
        dictionary: FrozenDictionary::default(),
        absent: AbsentWord::Missing,
        reserved_ids: Box::new([]),
        reserved: fake_store::table(Off).reserved_words(CellWord::from(0_u64)),
        kind_words: WordSlice::default(),
        fixed_field_words: WordSlice::default(),
        text_kinds: Box::new([]),
        walk,
        place_to_binding: FxHashMap::default(),
        refusals: FxHashMap::default(),
        cut_places: FxHashSet::default(),
        crossings: CrossingRegistry::default(),
        upfront_index: UpfrontRelationIndex::default(),
        release_schedule: ReleaseSchedule::default(),
        requirement_bindings: Count::from(1_usize),
        requirement_programs: Count::from(0_usize),
    }
}

#[test]
fn collect_upfront_relations_skips_excluded_bindings_and_builds_entry() {
    check(&subject());
}
fn check(service: &impl UpfrontFillServicePort) {
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let entry = GroupRuleEntry {
        rule_index: Count::from(0_usize),
        binding: BindingNumber(Count::from(0_usize)),
        layout: BindingLayout::NoneNeeded,
    };
    assert_eq!(entry.binding, BindingNumber(Count::from(0_usize)));

    let bound = bound_programs(
        PreparedProgram::default(),
        StepNodes::from(BTreeMap::new()),
        Vec::new(),
        Vec::new(),
    );
    let group = make_group(bound, LanguageWalkSnapshot::default());
    let rels = service.collect_upfront_relations(
        &snapshot,
        &group,
        &[BindingNumber(Count::from(0_usize))],
        &[Verdict::Skip],
    );
    assert_eq!(rels, []);
}

#[test]
fn collect_upfront_relations_keeps_covered_filled_semantic_relations_lazy() {
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let all = service_test::catalog(Off).all();
    let node_rel = *all
        .iter()
        .find(|&&rel| {
            matches!(
                service_test::catalog(Off).fact_form(rel),
                FactForm::NodeTable(_)
            )
        })
        .expect("node table relation");
    let filled_rels: Vec<Relation> = all
        .iter()
        .copied()
        .filter(|&rel| {
            matches!(
                service_test::catalog(Off).fact_form(rel),
                FactForm::Filled { .. }
            ) && service_test::catalog(Off).description().provenance_of(rel) != Provenance::Engine
                && service_test::catalog(Off).scope_of(rel) != RowScope::Project
        })
        .take(2_usize)
        .collect();
    assert_eq!(filled_rels.len(), 2_usize);
    let covered_lazy_rel = filled_rels[0];
    let absent_rel = filled_rels[1];

    let binding_num = BindingNumber(Count::from(0_usize));
    let bound = bound_programs(
        PreparedProgram::default(),
        StepNodes::from(BTreeMap::new()),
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
                            demand: Demand::Exists,
                        },
                        FilledRead {
                            relation: covered_lazy_rel,
                            demand: Demand::Exists,
                        },
                        FilledRead {
                            relation: absent_rel,
                            demand: Demand::Exists,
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

    let upfront =
        subject().collect_upfront_relations(&snapshot, &group, &[binding_num], &[Verdict::Run]);
    assert!(upfront.contains(&node_rel), "node tables filled up front");
    assert!(upfront.contains(&absent_rel), "absent rel filled up front");
    assert!(
        !upfront.contains(&covered_lazy_rel),
        "covered provider-filled semantic relations must remain lazy before Screen::checks"
    );
}

struct MalformedWitnessProject;
impl<K: Instruments> ProjectTablesServicePort<K> for MalformedWitnessProject {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }

    type Witness<'a, T>
        = Witness<'a, T>
    where
        T: TableFill + 'a;
    type File<'a, O, W>
        = Output
    where
        O: FileProject + 'a,
        W: TableFill + 'a;
}
impl<'a, T> From<(&'a MalformedWitnessProject, &'a mut T)> for Witness<'a, T> {
    fn from((_, output): (&'a MalformedWitnessProject, &'a mut T)) -> Self {
        Self(output)
    }
}
impl<T: TableFill> WitnessServicePort for Witness<'_, T> {
    fn witness(
        self,
        _part: Relation,
        _path: SourcePath<'_>,
        _file: FileId,
        _words: &mut Dictionary,
    ) -> WitnessAvailability {
        let Witness(output) = self;
        // Write 1 column when the project relation requires more, triggering TableError.
        let mut col = output.take();
        col.push(CellWord::from(1_u64));
        output.column(col);
        WitnessAvailability::Known
    }
}
impl<'a, O, W> From<(&'a MalformedWitnessProject, (&'a O, &'a mut [W]))> for Output {
    fn from(_: (&'a MalformedWitnessProject, (&'a O, &'a mut [W]))) -> Self {
        Self
    }
}
impl FileTablesServicePort for Output {
    fn file_tables(self, _request: FileTablesRequest<'_>) -> Result<ProjectFileRead, FileRefusal> {
        Ok(ProjectFileRead {
            partial: Vec::new(),
            visit_projects: Count::from(0_usize),
        })
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "Regression test verifies malformed ProjectTablesServicePort::witness TableError propagates into slot refusal."
)]
#[test]
fn fill_project_witness_propagates_table_error_into_slot_refusal() {
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let project_rel = *service_test::catalog(Off)
        .all()
        .iter()
        .find(|&&rel| {
            service_test::catalog(Off).scope_of(rel) == RowScope::Project
                && service_test::catalog(Off).kinds(rel).len() > 1_usize
        })
        .expect("multi-column project relation");
    let binding_num = BindingNumber(Count::from(0_usize));
    let bound = bound_programs(
        PreparedProgram::default(),
        StepNodes::from(BTreeMap::new()),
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
                        demand: Demand::Exists,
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
        buffers: service_test::worker(stores.worker(WorkerShare(Count::from(1_usize)))),
        dictionary: service_test::dictionaries(Off).layer(&FrozenDictionary::default()),
        fact_cache: FileFactCache::from(Count::from(service_test::catalog(Off).all().len())),
        file_word_cache: WordTranslationCache::default(),
        named_word_cache: WordTranslationCache::default(),
        reserved: fake_store::table(Off).reserved_words(CellWord::from(0_u64)),
        answer_words: AnswerWords::new(),
        screen_scratch: ScreenScratch::default(),
        lines_interned: Presence::Absent,
    };
    let entries = [GroupRuleEntry {
        rule_index: Count::from(0_usize),
        binding: binding_num,
        layout: BindingLayout::Selected(Count::from(0_usize)),
    }];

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
    fill(&subject(), &fill_ctx, &projects, &mut worker_group);
    let ord = Count::from(usize::from(
        service_test::catalog(Off).number_of(project_rel),
    ));
    let slot = worker_group
        .fact_cache
        .as_ref()
        .get(usize::from(ord))
        .and_then(OnceCell::get)
        .expect("witness refusal stored in slot");
    assert!(matches!(
        slot,
        RelationSlot::Refused(FileRefusal::Fill { .. })
    ));
    release(&words(), &mut worker_group);
}

fn make_worker_group(stores: &Store) -> GroupWorkerState<Store, impl RunServicePort<Store>> {
    GroupWorkerState {
        buffers: service_test::worker(stores.worker(WorkerShare(Count::from(1_usize)))),
        dictionary: service_test::dictionaries(Off).layer(&FrozenDictionary::default()),
        fact_cache: FileFactCache::from(Count::from(service_test::catalog(Off).all().len())),
        file_word_cache: WordTranslationCache::default(),
        named_word_cache: WordTranslationCache::default(),
        reserved: fake_store::table(Off).reserved_words(CellWord::from(0_u64)),
        answer_words: AnswerWords::new(),
        screen_scratch: ScreenScratch::default(),
        lines_interned: Presence::Absent,
    }
}

fn make_single_read_group(binding_num: BindingNumber, rel: Relation) -> PreparedGroup {
    let bound = bound_programs(
        PreparedProgram::default(),
        StepNodes::from(BTreeMap::new()),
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
                        demand: Demand::Exists,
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
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let binding_num = BindingNumber(Count::from(0_usize));
    let line_ord = Count::from(usize::from(
        service_test::catalog(Off).number_of(Relation::FilesystemLine),
    ));
    let stores = Store::default();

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
        fill(&subject(), &ctx, &projects, &mut wg);
        let populated = wg
            .fact_cache
            .as_ref()
            .get(usize::from(line_ord))
            .and_then(OnceCell::get)
            .is_some();
        let interned = u64::from(TextCount::from(&wg.dictionary));
        release(&words(), &mut wg);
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
    let snapshot = crate::scan::concepts::catalog_snapshot::service_test::snapshot();
    let filled_rels: Vec<Relation> = service_test::catalog(Off)
        .all()
        .iter()
        .copied()
        .filter(|&rel| {
            matches!(
                service_test::catalog(Off).fact_form(rel),
                FactForm::Filled { .. }
            ) && service_test::catalog(Off).description().provenance_of(rel) != Provenance::Engine
                && service_test::catalog(Off).scope_of(rel) != RowScope::Project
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
                        demand: Demand::Exists,
                    })
                    .collect(),
                declared: Box::new([]),
                tree: Box::new([]),
                hosted: Box::new([]),
            },
            crossings: Box::new([]),
        }),
    };
    let bound = bound_programs(
        PreparedProgram::default(),
        StepNodes::from(BTreeMap::new()),
        Vec::new(),
        vec![
            make_entry(b0, &[rel_a, Relation::FilesystemLine]),
            make_entry(b1, &[rel_b, Relation::FilesystemFile]),
        ],
    );
    let walk = LanguageWalkSnapshot::default();
    let asked_first: Box<[Relation]> = vec![rel_a, rel_b].into_boxed_slice();
    let index = subject().build(&snapshot, &walk, &bound, Count::from(2_usize));
    let mut group = make_group(bound, walk);
    group.screens.asked_first = asked_first;
    group.upfront_index = index;

    let rels = subject().collect_upfront_relations(
        &snapshot,
        &group,
        &[b0, b1],
        &[Verdict::Skip, Verdict::Run],
    );
    assert_eq!(
        rels,
        vec![Relation::FilesystemFile],
        "covered asked_first semantic relations must stay lazy; only upfront-eligible relations of non-Skip bindings are collected"
    );

    let all_skipped = subject().collect_upfront_relations(
        &snapshot,
        &group,
        &[b0, b1],
        &[Verdict::Skip, Verdict::Skip],
    );
    assert_eq!(all_skipped, []);
}

fn bound_programs(
    plan: PreparedProgram,
    nodes: StepNodes,
    inputs: Vec<InputSource>,
    bindings: Vec<BindEntry>,
) -> BoundPrograms {
    BoundPrograms::from(BoundParts {
        plan,
        nodes,
        inputs,
        bindings,
    })
}
fn words() -> impl FileInputsServicePort + Clone + Send + Sync {
    file_inputs::factory::new(
        file_relations::factory::new(service_test::dictionaries(Off), fake_store::table(Off), Off),
        fake_store::trees(Off).lookup().clone(),
        Off,
    )
}
struct Witness<'a, T>(&'a mut T);
struct Output;

fn subject() -> impl UpfrontFillServicePort<Instruments = Off> {
    super::factory::new(words(), Off)
}
fn fill<U: UpfrontFillServicePort<Instruments = Off>>(
    service: &U,
    ctx: &UpfrontFillContext<'_>,
    projects: &[MalformedWitnessProject],
    worker: &mut GroupWorkerState<Store, impl RunServicePort<Store>>,
) {
    U::Fill::from((
        service,
        ctx,
        projects,
        worker,
        &mut FileLend::<RefusingFile>::NotLent,
    ))
    .fill(FillStage::Upfront);
}

fn release<W: FileInputsServicePort>(
    policy: &W,
    worker: &mut GroupWorkerState<Store, impl RunServicePort<Store>>,
) {
    W::Reset::from((policy, &mut worker.buffers.writes())).release_all(&mut worker.fact_cache);
}
