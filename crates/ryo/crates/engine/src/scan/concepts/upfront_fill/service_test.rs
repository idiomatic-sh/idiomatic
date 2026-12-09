//! Unit tests for `upfront_fill::service`.

use super::service::{GroupRuleEntry, collect_upfront_relations, fill_group_upfront};
use crate::scan::concepts::answers::types::{AbsentWord, AnswerWords};
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::service::CrossingRegistry;
use crate::scan::concepts::crossing_origins::types::{ProjectFileRead, WitnessAvailability};
use crate::scan::concepts::file_inputs::types::{FileFactCache, RelationSlot, WordSlice};
use crate::scan::concepts::file_relations::types::WordTranslationCache;
use crate::scan::concepts::file_visit::types::{GroupWorkerState, PreparedGroup};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{
    BindingLayout, EnabledRules, ExecutablePermission, FileBytes, FileLanguage, FileRead,
    ProjectNotes, ScanFile, Selection,
};
use crate::screen::types::{ScreenScratch, Screens, Verdict};
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{
    Bytes, Coverage, FactSource, FilePath, FileProject, FileRelation, FillCompleteness,
    LanguageNaming, NoteRequest, NumberedReader, ObservedEntries, ObservedEntryState,
    OptionalCapability, ParseConfigurationIdentity, ProjectSearchScope, ProjectUse, Recognition,
    RootPath, SkippedDirectory, SourcePath, SourceWords, UnknownName, WalkEngine, WalkVocabulary,
};
use ryo_operators::{PlanNodeId, PreparedProgram, RuleOrdinal, TextCarriage};
use ryo_plan::{BindingNumber, RuleCut};
use ryo_programs::{BindEntry, BoundEmit, BoundRule, FilledRead, RuleReads};
use ryo_relations::{
    AbsenceCause, Catalog as _, CatalogService, Description as _, DescriptionService, Expansions,
    FactForm, FileId, LanguageName, Provenance, Relation, RowScope,
};
use ryo_store::{ColumnPoolService, Stores};
use ryo_symbols::{Dictionary, FrozenDictionary};
use ryo_table::{CellWord, ColumnNumber, Count, TableFill, WorkerShare};
use ryo_tree::KindBits;
use std::collections::BTreeMap;
use std::path::Path;

fn make_group(bound: ryo_programs::BoundPrograms) -> PreparedGroup {
    PreparedGroup {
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
        requirement_bindings: Count::from(1_usize),
        requirement_programs: Count::from(0_usize),
    }
}

#[test]
fn collect_upfront_relations_skips_excluded_bindings_and_builds_entry() {
    let entry = GroupRuleEntry {
        rule_index: Count::from(0_usize),
        binding: BindingNumber(Count::from(0_usize)),
        layout: BindingLayout::NoneNeeded,
    };
    assert_eq!(entry.binding, BindingNumber(Count::from(0_usize)));

    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
        Vec::new(),
        Vec::new(),
    );
    let group = make_group(bound);
    let rels = collect_upfront_relations(
        &group,
        &[BindingNumber(Count::from(0_usize))],
        &[Verdict::Skip],
        FillCompleteness::Complete,
        None,
    );
    assert_eq!(rels, []);
}

struct StubWalk {
    absent: Relation,
}

impl WalkEngine for StubWalk {
    fn capabilities(&self) -> Vec<OptionalCapability> {
        Vec::new()
    }
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from("stub")
    }
    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == self.absent {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        } else {
            Coverage::Answers
        }
    }
    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }
    fn kind_count(&self) -> Count {
        Count::from(0_usize)
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }
    fn open(&self) -> Box<dyn NumberedReader + '_> {
        panic!("open not called in collect_upfront_relations")
    }
    fn projections(&self) -> &'static [Relation] {
        &[]
    }
    fn recognizes(&self, _path: SourcePath<'_>, _naming: LanguageNaming) -> Recognition {
        Recognition::Declines
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }
    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }
    fn spells(&self, _kind: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }
    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }
    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary::default()
    }
}

#[test]
fn collect_upfront_relations_keeps_covered_filled_lazy_when_complete() {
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
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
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
    let group = make_group(bound);
    let walk = StubWalk { absent: absent_rel };

    let complete = collect_upfront_relations(
        &group,
        &[binding_num],
        &[Verdict::Run],
        FillCompleteness::Complete,
        Some(&walk),
    );
    assert!(complete.contains(&node_rel), "node tables filled up front");
    assert!(complete.contains(&absent_rel), "absent rel filled up front");
    assert!(
        !complete.contains(&covered_lazy_rel),
        "covered filled relation must remain lazy when fills are complete"
    );

    let incomplete = collect_upfront_relations(
        &group,
        &[binding_num],
        &[Verdict::Run],
        FillCompleteness::Incomplete,
        Some(&walk),
    );
    assert!(incomplete.contains(&node_rel));
    assert!(incomplete.contains(&absent_rel));
    assert!(
        incomplete.contains(&covered_lazy_rel),
        "incomplete fills must fill every demanded relation up front"
    );
}

struct MalformedWitnessProject;
impl ProjectTables for MalformedWitnessProject {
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
    fn file_tables<W>(
        &self,
        _file: FileId,
        _path: SourcePath<'_>,
        _observe: &dyn FileProject,
        _notes: &Bytes,
        _language: FileLanguage,
        _wanted: &[Relation],
        _words: &mut Dictionary,
        _out: &mut [W],
    ) -> Result<ProjectFileRead, FileRefusal>
    where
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
        ryo_plan::lower::service::step_nodes(BTreeMap::new()),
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
    let group = make_group(bound);
    let stores = Stores::new(ColumnPoolService::new(Off), Off);
    let mut worker_group = GroupWorkerState {
        buffers: ryo_operators::run::service::open(&stores, WorkerShare(Count::from(1_usize))),
        dictionary: ryo_symbols::intern::service::layer(&FrozenDictionary::default()),
        fact_cache: FileFactCache::new(
            Count::from(CatalogService.all().len()),
            FillCompleteness::Incomplete,
        ),
        file_word_cache: WordTranslationCache::default(),
        named_word_cache: WordTranslationCache::default(),
        reserved: ryo_table::table::service::reserved_words(CellWord::from(0_u64)),
        answer_words: AnswerWords::new(),
        screen_scratch: ScreenScratch::default(),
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
            selection: Selection::Individual,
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
    fill_group_upfront::<_, _, dyn FactSource>(
        &group,
        &entries,
        &[binding_num],
        &[Verdict::Run],
        FillCompleteness::Incomplete,
        None,
        &lang,
        Count::from(0_usize),
        &file,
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
