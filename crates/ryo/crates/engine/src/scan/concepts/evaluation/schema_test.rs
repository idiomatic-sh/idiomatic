//! Unit tests for `evaluation::schema` (`flush_carried_frontiers` and `populate_project_layouts`).

use super::schema::{flush_carried_frontiers, populate_project_layouts};
use crate::scan::concepts::answers::types::{AbsentWord, RowKeeping};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::service::{
    CarryBatch, CarryRestriction, CrossingRegistry,
};
use crate::scan::concepts::crossing_origins::types::{
    CarriedBlock, CarriedInput, CutFrontier, ProjectFileRead, SinkEvent, WitnessAvailability,
};
use crate::scan::concepts::file_inputs::types::WordSlice;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_visit::service::open_worker_core;
use crate::scan::concepts::file_visit::types::{
    CatalogSnapshot, FrozenScan, FrozenScanState, GroupKey, PreparedGroup,
};
use crate::scan::concepts::outcomes::types::{BindingPlace, OpenCounters};
use crate::scan::concepts::rule_dispatch::types::{
    GroupLayoutKey, QueuedFrontier, QueuedFrontierKind,
};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{
    BindingLayout, EnabledRule, EnabledRules, ExecutablePermission, FileBytes, FileLanguage,
    FileRead, JobRules, ProjectNotes, RequestPlace, ScanBinding, ScanFile, Selection, SyntaxGate,
};
use crate::screen::types::{Screens, Verdict};
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{
    Bytes, FilePath, FileProject, LanguageNaming, NoteRequest, ObservedEntries, ObservedEntryState,
    ProjectSearchScope, RootPath, SourcePath,
};
use ryo_operators::{HostedNumber, PreparedProgram, RuleOrdinal};
use ryo_plan::BindingSlice;
use ryo_relations::{Catalog as _, CatalogService, FileId, Relation, TermsService};
use ryo_store::{ColumnPoolService, Store, Stores};
use ryo_symbols::{Dictionary, FrozenDictionary};
use ryo_table::{
    CellKind, CellWord, ColumnName, ColumnNumber, Count, RowCount, Shape, ShapeColumn, TableError,
    TableFill, TableWrite as _, WorkerShare,
};
use ryo_tree::LocateService;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

type TestStore = Store<ColumnPoolService<Off>, Off>;

struct EmptyHost;
impl HostTables for EmptyHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn fill<W>(&self, _: HostedNumber, _: &mut Dictionary, _: &mut W) -> Result<(), FileRefusal>
    where
        W: TableFill,
    {
        Ok(())
    }
}

struct CountingProject {
    calls: AtomicUsize,
    malformed: bool,
}

impl ProjectTables for CountingProject {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }
    fn witness<W>(
        &self,
        _: Relation,
        _: SourcePath<'_>,
        _: FileId,
        _: &mut Dictionary,
        _: &mut W,
    ) -> WitnessAvailability
    where
        W: TableFill,
    {
        WitnessAvailability::Unavailable
    }
    fn file_tables<W>(
        &self,
        _: FileId,
        _: SourcePath<'_>,
        _: &dyn FileProject,
        _: &Bytes,
        _: FileLanguage,
        wanted: &[Relation],
        _: &mut Dictionary,
        fills: &mut [W],
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        W: TableFill,
    {
        let _prev = self.calls.fetch_add(1_usize, Ordering::Relaxed);
        for (&rel, filler) in wanted.iter().zip(fills.iter_mut()) {
            if self.malformed {
                let mut col = filler.take();
                col.push(CellWord::from(1_u64));
                filler.column(col);
                return Ok(ProjectFileRead {
                    partial: Vec::new(),
                    visit_projects: Count::from(1_usize),
                });
            }
            let col = filler.take();
            for _ in CatalogService.kinds(rel) {
                let empty = filler.take();
                filler.column(empty);
            }
            drop(col);
        }
        Ok(ProjectFileRead {
            partial: Vec::new(),
            visit_projects: Count::from(1_usize),
        })
    }
}

struct DummyObserve(ProjectSearchScope);
impl FileProject for DummyObserve {
    fn entry(&self, _: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }
    fn entries(&self, _: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

fn empty_group() -> PreparedGroup {
    PreparedGroup {
        bound: ryo_programs::bound_programs(
            PreparedProgram::default(),
            ryo_plan::lower::service::step_nodes(BTreeMap::new()),
            Vec::new(),
            Vec::new(),
        ),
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
    }
}

fn binding_spec(load: usize, rule: u32, layout: BindingLayout) -> ScanBinding {
    ScanBinding {
        load: Count::from(load),
        rule: RuleOrdinal::from(rule),
        slice: BindingSlice::Ordinary,
        hosted: Box::new([]),
        layout,
        given: Box::new([]),
    }
}

fn rows_frontier(
    binding: BindingPlace,
    req: u32,
    group: GroupKey,
    input: CarriedInput,
) -> QueuedFrontier {
    QueuedFrontier {
        binding,
        request: RequestPlace::from(req),
        group: Some(group),
        kind: QueuedFrontierKind::Rows {
            inputs: vec![input],
            partial: Vec::new(),
        },
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "Regression test exercises isolated carry failure, per-group project table keying, and TableError propagation on one two-group worker."
)]
#[test]
fn carry_failure_is_isolated_and_project_tables_are_keyed_per_group_and_propagate_errors() {
    let places = [0_usize, 1, 2].map(|i| BindingPlace(Count::from(i)));
    let bindings = [
        binding_spec(0, 0, BindingLayout::Selected(Count::from(0_usize))),
        binding_spec(1, 0, BindingLayout::Selected(Count::from(0_usize))),
        binding_spec(0, 1, BindingLayout::NoneNeeded),
    ];
    let key0 = GroupKey {
        load: Count::from(0_usize),
        language: FileLanguage::Unclaimed,
    };
    let key1 = GroupKey {
        load: Count::from(1_usize),
        language: FileLanguage::Unclaimed,
    };
    let groups = BTreeMap::from([(key0, empty_group()), (key1, empty_group())]);
    let hosts: [EmptyHost; 0] = [];
    let frozen = FrozenScan::<EmptyHost>::from_state(FrozenScanState {
        bindings: &bindings,
        languages: &[],
        paths: &[],
        hosted: &hosts,
        catalog: CatalogSnapshot::capture(&CatalogService),
        groups,
        cut_bindings: FxHashSet::default(),
        open_counters: OpenCounters::default(),
    });
    let stores = Stores::new(ColumnPoolService::new(Off), Off);
    let mut core = open_worker_core(
        &frozen,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
        &stores,
        &LocateService::new(Off),
        &TermsService,
        &Off,
    );

    // 1) Non-colliding block numbers + isolated carry failure across groups.
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("n".to_owned()),
        kind: CellKind::Number,
    }]);
    let mut next_block = CarriedBlock::from(0_u32);
    let mut batches: BTreeMap<GroupKey, CarryBatch<TestStore>> = BTreeMap::new();
    let staged: Vec<CarriedInput> = [key0, key1]
        .into_iter()
        .map(|key| {
            let wg = core.groups.get_mut(&key).expect("group");
            let prep = ryo_operators::run::service::prepare(&mut wg.buffers, &shape);
            let mut w =
                ryo_operators::run::service::write(&mut wg.buffers, &prep, RowCount::from(1_usize));
            w.row(&[CellWord::from(1_u64)]);
            batches.entry(key).or_default().stage(
                None,
                CarryRestriction::Restricted,
                w.finish(),
                RowCount::from(1_usize),
                &[ColumnNumber::from(0_u32)],
                &mut next_block,
            )
        })
        .collect();
    assert_eq!(
        staged,
        vec![
            CarriedInput::Block(CarriedBlock::from(0_u32)),
            CarriedInput::Block(CarriedBlock::from(1_u32)),
        ]
    );
    let queued = vec![
        rows_frontier(places[0], 0, key0, staged[0]),
        rows_frontier(places[1], 1, key1, staged[1]),
        QueuedFrontier {
            binding: places[2],
            request: RequestPlace::from(2_u32),
            group: None,
            kind: QueuedFrontierKind::SyntaxRejected,
        },
    ];
    let (mut carry_calls, mut states) = (0_usize, Vec::new());
    let mut sink = |event: SinkEvent<'_, '_, TestStore>| match event {
        SinkEvent::Carry { .. } => {
            carry_calls += 1_usize;
            if carry_calls == 1_usize {
                Err(TableError::NoSuchColumn {
                    name: ColumnName::from("missing".to_owned()),
                    shape: Shape::from(Vec::new()),
                })
            } else {
                Ok(())
            }
        }
        SinkEvent::Frontier { binding, part, .. } => {
            states.push((
                binding,
                matches!(part, CutFrontier::Refused(_)),
                matches!(part, CutFrontier::SyntaxRejected),
            ));
            Ok(())
        }
        SinkEvent::Notes { .. } | SinkEvent::Manifest { .. } => Ok(()),
    };
    flush_carried_frontiers(
        FileId::from(0_u32),
        FileLanguage::Unclaimed,
        &batches,
        &queued,
        &mut core,
        &mut sink,
    );
    assert_eq!(carry_calls, 2_usize);
    assert_eq!(
        states,
        vec![
            (places[0], true, false),
            (places[1], false, false),
            (places[2], false, true),
        ]
    );

    // 2) Project tables keyed per (group, layout) and TableError propagated.
    let observe = DummyObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let enabled = [0_u32, 1, 2].map(|i| EnabledRule {
        binding: places[usize::try_from(i).unwrap_or(0)],
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(i),
    });
    let ok_projects = [CountingProject {
        calls: AtomicUsize::new(0_usize),
        malformed: false,
    }];
    let file = ScanFile {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.src"),
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&b""[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: Selection::Individual,
            rules: &enabled,
        },
        naming: LanguageNaming::Detected,
        observe: &observe,
        project_tables: &ok_projects,
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root: &root,
    };
    let populated = populate_project_layouts(
        &CatalogService,
        &file,
        &[Verdict::Run; 3],
        &FxHashMap::default(),
        &Bytes::default(),
        &mut core,
    )
    .expect("populate ok");
    assert_eq!(ok_projects[0].calls.load(Ordering::Relaxed), 2_usize);
    assert!(populated.tables.contains_key(&GroupLayoutKey {
        group: key0,
        layout: Count::from(0_usize),
    }));
    assert!(populated.tables.contains_key(&GroupLayoutKey {
        group: key1,
        layout: Count::from(0_usize),
    }));

    let bad_projects = [CountingProject {
        calls: AtomicUsize::new(0_usize),
        malformed: true,
    }];
    assert!(matches!(
        populate_project_layouts(
            &CatalogService,
            &ScanFile {
                project_tables: &bad_projects,
                ..file
            },
            &[Verdict::Run; 3],
            &FxHashMap::default(),
            &Bytes::default(),
            &mut core,
        ),
        Err(FileRefusal::Fill { .. })
    ));
}
