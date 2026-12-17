//! Unit tests for `rule_dispatch::types` (`RuleLoopContext` and `QueuedFrontier`).

use super::types::{PopulatedLayouts, QueuedFrontier, QueuedFrontierKind, RuleLoopContext};
use crate::scan::types::BindingPlace;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{
    EnabledRules, ExecutablePermission, FileBytes, FileLanguage, FileRead, ProjectNotes,
    RequestPlace, ScanFile, SelectionNumber,
};
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ObservedEntryState;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_relations::{cells::types::FileId, description::types::LanguageName};
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;
use std::collections::BTreeMap;
use std::path::Path;

type TestStore = Store;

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
    let lang = LanguageName::from(String::new());
    let empty_refusals = FxHashMap::default();
    let populated = PopulatedLayouts {
        tables: BTreeMap::new(),
        partials: FxHashMap::default(),
        visit_projects: Count::from(0_usize),
    };
    let group_named = BTreeMap::new();
    let ctx = RuleLoopContext::<TestStore, (), DummyObserve> {
        file: &file,
        source_bytes: FileBytes::from(&b""[..]),
        syntax_rejected: Presence::Absent,
        language_name: &lang,
        initial_refusals: &empty_refusals,
        verdicts: &[],
        populated: &populated,
        group_named: &group_named,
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
