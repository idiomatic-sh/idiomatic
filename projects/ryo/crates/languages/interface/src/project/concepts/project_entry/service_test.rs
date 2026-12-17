//! Tests for project entry collection, `absent`, `reads_manifests`, and the `reads!` macro.
use super::interface::{CollectServicePort, EntryWriter, ProjectEntryServicePort};
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    ByteSlice, GivenProjectInventory, ObservedEntries, ProjectSearchScope, Repository, RootPath,
};
use crate::author::types::{FilePath, ProjectEntries};
use crate::author::types_test::author_fixture;
use crate::connection::concepts::manifest::types::ManifestSink;
use crate::connection::concepts::manifest::types::Support;
use crate::connection::concepts::manifest::types::{ManifestInput, ProjectRequest, SupportAnswer};
use crate::connection::concepts::manifest_item::interface::ManifestItemServicePort as ManifestItem;
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::project::concepts::project_entry::interface::ProjectEntrySource;
use core::marker::PhantomData;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::schema::{WorkspaceMember, WorkspaceMemberRow};
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::{AbsenceCause, Symbol};
use ryo_table::table::types::NameText;
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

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
        partial_at FileId::from(3_u32), "missing member" => Missing::Any;
    }
}

#[test]
fn reads_macro_filters_rows_and_emits_partials() {
    let support = Support::from(PhantomData::<(FilteredMembers, Off)>);
    let SupportAnswer::Reads(reader) = <&SupportAnswer<_>>::from(&support) else {
        panic!("reads_manifests must produce Reads");
    };
    let root = RootPath::from("/repo".to_owned());
    let search_scope = ProjectSearchScope::Undeclared;
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let request = ProjectRequest {
        root: &root,
        repository: Repository::Given,
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        manifests: &[],
        files: &[],
        notes: &[],
        wanted: &[],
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
    let mut actual = ProjectFileRows::default();
    (reader.read)(&Off, &input, &mut symbols, ManifestSink::from(&mut actual));

    let mut expected = ProjectFileRows::default();
    expected.write(WorkspaceMemberRow {
        workspace: FileId::from(1_u32),
        package: FileId::from(3_u32),
    });
    Rows::<WorkspaceMemberRow>::partial(
        &mut expected,
        ReportText::from("partial scan"),
        Missing::Any,
    );
    Rows::<WorkspaceMemberRow>::partial_at(
        &mut expected,
        FileId::from(3_u32),
        ReportText::from("missing member"),
        Missing::Any,
    );
    assert_eq!(actual, expected);
}

struct StreamingMembers;

crate::reads! {
    StreamingMembers => WorkspaceMember, manifests(AtomicUsize) |input, _symbols|
    model delivered: &AtomicUsize = (Some(input.derived)) {
        row { workspace: value(FileId::from(1_u32)), package: value(FileId::from(2_u32)), }
        require delivered.load(Ordering::Relaxed) == 1;
        partial "incomplete" => Missing::Any;
        require delivered.load(Ordering::Relaxed) == 2;
        partial_at FileId::from(3_u32), "missing" => Missing::Any;
    }
}

struct BorrowedSink<'a>(&'a AtomicUsize);

impl Rows<WorkspaceMemberRow> for BorrowedSink<'_> {
    fn write(&mut self, row: WorkspaceMemberRow) {
        assert_eq!(row.package, FileId::from(2_u32));
        assert_eq!(self.0.fetch_add(1, Ordering::Relaxed), 0);
    }

    fn partial(&mut self, report: ReportText<'_>, _: Missing) {
        assert_eq!(<&str>::from(report), "incomplete");
        assert_eq!(self.0.fetch_add(1, Ordering::Relaxed), 1);
    }

    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, _: Missing) {
        assert_eq!(file, FileId::from(3_u32));
        assert_eq!(<&str>::from(report), "missing");
        assert_eq!(self.0.fetch_add(1, Ordering::Relaxed), 2);
    }
}

#[test]
fn reader_delivers_each_write_to_a_borrowed_sink_before_continuing() {
    let delivered = AtomicUsize::new(0);
    let input = ManifestInput {
        derived: &delivered,
        request: &ProjectRequest {
            root: &RootPath::from("/repo".to_owned()),
            repository: Repository::Given,
            search_scope: &ProjectSearchScope::Undeclared,
            given_inventory: &GivenProjectInventory::default(),
            observed_entries: &ObservedEntries::default(),
            manifests: &[],
            files: &[],
            notes: &[],
            wanted: &[],
        },
    };
    let reader = <StreamingMembers as ManifestItem<Off, BorrowedSink<'_>>>::READER;
    (reader.read)(
        &Off,
        &input,
        &mut Symbols::default(),
        ManifestSink::from(&mut BorrowedSink(&delivered)),
    );
    assert_eq!(delivered.load(Ordering::Relaxed), 3);
}

#[test]
fn absent_preserves_cause() {
    let support = Support::<()>::from(AbsenceCause::NoManifests);
    assert_eq!(
        <&SupportAnswer<_>>::from(&support),
        &SupportAnswer::NotInThisLanguage(AbsenceCause::NoManifests),
        "absent wraps the supplied AbsenceCause"
    );
}

struct SymbolModelItem;

impl SymbolModelItem {
    const fn read() -> usize {
        1_usize
    }

    const fn rows() -> usize {
        2_usize
    }
}

struct InternedModel {
    workspace: FileId,
    package: FileId,
    interned: Symbol,
}

fn build_model_with_symbols(
    input: &ManifestInput<'_, (FileId, FileId)>,
    symbols: &mut Symbols,
) -> InternedModel {
    let interned = author_fixture::table().intern_derived(
        symbols,
        ByteSlice::default(),
        NameText::from("model-symbol"),
    );
    InternedModel {
        workspace: input.derived.0,
        package: input.derived.1,
        interned,
    }
}

crate::reads! {
    SymbolModelItem => WorkspaceMember, manifests((FileId, FileId)) |input, symbols|
    model built: InternedModel = (Some(build_model_with_symbols(input, symbols))) {
        require built.interned != Symbol::NO_SYMBOL;
        row {
            workspace: value(built.workspace),
            package: value(built.package),
        }
    }
}

#[test]
fn reads_macro_binds_symbols_in_model_expr_and_avoids_method_name_clash() {
    assert_eq!(SymbolModelItem::read(), 1_usize, "user read does not clash");
    assert_eq!(SymbolModelItem::rows(), 2_usize, "user rows does not clash");

    let support = Support::from(PhantomData::<(SymbolModelItem, Off)>);
    let SupportAnswer::Reads(reader) = <&SupportAnswer<_>>::from(&support) else {
        panic!("reads_manifests must produce Reads");
    };
    let root = RootPath::from("/repo".to_owned());
    let search_scope = ProjectSearchScope::Undeclared;
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let request = ProjectRequest {
        root: &root,
        repository: Repository::Given,
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        manifests: &[],
        files: &[],
        notes: &[],
        wanted: &[],
    };
    let derived = (FileId::from(4_u32), FileId::from(9_u32));
    let input = ManifestInput {
        request: &request,
        derived: &derived,
    };
    let mut symbols = Symbols::default();
    let mut actual = ProjectFileRows::default();
    (reader.read)(&Off, &input, &mut symbols, ManifestSink::from(&mut actual));

    let mut expected = ProjectFileRows::default();
    expected.write(WorkspaceMemberRow {
        workspace: FileId::from(4_u32),
        package: FileId::from(9_u32),
    });
    assert_eq!(actual, expected);
}

/// Verify that only a selected writer runs and its paths follow all existing entries.
fn check<S: ProjectEntryServicePort>(
    service: &S,
    calls: &Cell<usize>,
    append: EntryWriter<Cell<usize>>,
) {
    let collector = S::Collector::from((service, ProjectEntrySource::Provider(calls, append)));
    let absent = S::Collector::from((service, ProjectEntrySource::<FilePath>::Absent));
    let prior = FilePath::from("prior".to_owned());
    let files = [FilePath::from("new".to_owned())];
    let request = ProjectRequest {
        root: &RootPath::from("/repo".to_owned()),
        repository: Repository::Given,
        search_scope: &ProjectSearchScope::Undeclared,
        given_inventory: &GivenProjectInventory::default(),
        observed_entries: &ObservedEntries::default(),
        manifests: &[],
        files: &files,
        notes: &[],
        wanted: &[],
    };
    let mut entries = ProjectEntries(vec![prior.clone()]);
    absent.collect(&request, &mut entries);
    assert_eq!(entries.0.as_slice(), std::slice::from_ref(&prior));
    assert_eq!(calls.get(), 0);
    assert_ne!(calls.get(), 1);
    collector.collect(&request, &mut entries);
    assert_eq!(calls.get(), 1);
    assert_eq!(entries.0, [prior.clone(), files[0].clone(), prior]);
}

#[test]
fn project_entries_preserve_prior_paths_and_count_only_provider_writes() {
    let kit = Recorder::default();
    let calls = Cell::new(0);
    let append = |counter: &Cell<usize>, input: &ProjectRequest<'_>, out: &mut ProjectEntries| {
        counter.set(counter.get() + 1);
        out.0.extend_from_slice(input.files);
        out.0.push(FilePath::from("prior".to_owned()));
    };
    check(&super::factory::new(kit.clone()), &calls, append);
    let snapshot = kit.snapshot().expect("entry writer closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["language.project.append"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.counts["entries"], 2);
}
