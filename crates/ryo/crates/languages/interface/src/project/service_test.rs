//! Unit tests for `absent`, `reads_manifests`, and the `reads!` macro.

use super::service::{absent, reads_manifests};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    GivenProjectInventory, ObservedEntries, ProjectSearchScope, Repository, RootPath,
};
use crate::connection::concepts::manifest::types::{ManifestInput, ProjectRequest, SupportAnswer};
use ryo_relations::workspace_member::{WorkspaceMember, WorkspaceMemberRow};
use ryo_relations::{AbsenceCause, FileId, Missing, ReportText, Rows};

struct FilteredMembers;

struct MemberEntry {
    workspace: FileId,
    package: FileId,
    include: bool,
}

crate::reads! {
    FilteredMembers => WorkspaceMember, manifests(Vec<MemberEntry>) |input, _symbols|
    model entries: &[MemberEntry] = (Some(input.derived.as_slice())) {
        each (entries.iter()) as entry {
            require entry.include;
            row {
                workspace: value(entry.workspace),
                package: value(entry.package),
            }
        }
        partial "partial scan" => Missing::Any;
    }
}

#[derive(Default)]
struct KeptMembers {
    rows: Vec<WorkspaceMemberRow>,
    partials: Vec<(String, Missing)>,
}

impl Rows<WorkspaceMemberRow> for KeptMembers {
    fn write(&mut self, row: WorkspaceMemberRow) {
        self.rows.push(row);
    }
    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        self.partials
            .push((<&str>::from(report).to_owned(), missing));
    }
    fn partial_at(&mut self, _file: FileId, report: ReportText<'_>, missing: Missing) {
        self.partials
            .push((<&str>::from(report).to_owned(), missing));
    }
}

#[test]
fn reads_macro_filters_rows_and_emits_partials() {
    let support = reads_manifests::<FilteredMembers>();
    let SupportAnswer::Reads(reader) = support.as_answer() else {
        panic!("reads_manifests must produce Reads");
    };
    let request = ProjectRequest {
        root: RootPath::from("/repo".to_owned()),
        repository: Repository::Given,
        search_scope: ProjectSearchScope::Undeclared,
        given_inventory: GivenProjectInventory::default(),
        observed_entries: ObservedEntries::default(),
        manifests: Vec::new(),
        files: Vec::new(),
        notes: Vec::new(),
        wanted: Vec::new(),
    };
    let derived = vec![
        MemberEntry {
            workspace: FileId::from(1_u32),
            package: FileId::from(2_u32),
            include: false,
        },
        MemberEntry {
            workspace: FileId::from(1_u32),
            package: FileId::from(3_u32),
            include: true,
        },
    ];
    let input = ManifestInput {
        request: &request,
        derived: &derived,
    };
    let mut symbols = Symbols::default();
    let mut kept = KeptMembers::default();
    (reader.read)(&input, &mut symbols, &mut kept);

    assert_eq!(
        kept.rows,
        vec![WorkspaceMemberRow {
            workspace: FileId::from(1_u32),
            package: FileId::from(3_u32),
        }],
        "require skips excluded entries and emits matching row"
    );
    assert_eq!(
        kept.partials,
        vec![("partial scan".to_owned(), Missing::Any)],
        "partial statement records cause and missing scope"
    );
}

#[test]
fn absent_preserves_cause() {
    let support = absent::<()>(AbsenceCause::NoManifests);
    assert_eq!(
        support.as_answer(),
        &SupportAnswer::NotInThisLanguage(AbsenceCause::NoManifests),
        "absent wraps the supplied AbsenceCause"
    );
}
