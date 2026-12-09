//! Unit tests for `rule_dispatch::types` (`RuleLoopContext` and `QueuedFrontier`).

use super::types::{PopulatedLayouts, QueuedFrontier, QueuedFrontierKind, RuleLoopContext};
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::types::{
    EnabledRules, ExecutablePermission, FileBytes, FileLanguage, FileRead, ProjectNotes,
    RequestPlace, ScanFile, Selection,
};
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::{
    FilePath, FileProject, LanguageNaming, ObservedEntries, ObservedEntryState, ProjectSearchScope,
    RootPath, SourcePath,
};
use ryo_relations::{FileId, LanguageName};
use ryo_store::{ColumnPoolService, Store};
use ryo_table::Count;
use ryo_tree::Presence;
use std::path::Path;

type TestStore = Store<ColumnPoolService<Off>, Off>;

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

#[test]
fn rule_loop_context_and_queued_frontier_construct() {
    let observe = DummyObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let projects: [(); 0] = [];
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
    let lang = LanguageName::from(String::new());
    let empty_refusals = FxHashMap::default();
    let populated = PopulatedLayouts {
        tables: FxHashMap::default(),
        partials: FxHashMap::default(),
        visit_projects: Count::from(0_usize),
    };
    let group_named = FxHashMap::default();
    let empty_map = FxHashMap::default();
    let empty_err_map = FxHashMap::default();
    let ctx = RuleLoopContext::<TestStore, ()> {
        file: &file,
        source_bytes: FileBytes::from(&b""[..]),
        syntax_rejected: Presence::Absent,
        walk_engine: None,
        language_name: &lang,
        initial_refusals: &empty_refusals,
        verdicts: &[],
        populated: &populated,
        group_named: &group_named,
        empty_map: &empty_map,
        empty_err_map: &empty_err_map,
    };
    assert_eq!(ctx.syntax_rejected, Presence::Absent);

    let frontier = QueuedFrontier {
        binding: BindingPlace(Count::from(0_usize)),
        request: RequestPlace::from(0_u32),
        group: None,
        kind: QueuedFrontierKind::SyntaxRejected,
    };
    assert_eq!(frontier.binding, BindingPlace(Count::from(0_usize)));
}
