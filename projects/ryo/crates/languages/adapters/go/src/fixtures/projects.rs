//! Reading the manifests of a small repository with the language's own project contract and its gomod adapter, for the tests of the
//! items of a manifest relation: every row the item writes, each with every column shown, and the causes for which the item says the
//! relation is read only in part.

use crate::domain::links::types::Linked;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::{project, walk};
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase as _};
use ryo_language::{
    AnalyzedSourceRow, ByteSlice, Bytes, FactSource as _, FieldRequest, FileId, FilePackageRow,
    FilePath, Flag, GivenProjectInventory, ManifestDiagnosticRow, ManifestFile, ManifestInput,
    ManifestItem, ManifestText, Missing, ObservedEntries, PackageDependencyRow, ProjectRequest,
    ProjectSearchScope, Relation, ReportText, Repository, RootPath, Rows, SourceDependencyRow,
    SourcePath, Symbol, SymbolTable as _, SymbolTableService, SymbolText, Symbols,
    WorkspaceMemberRow,
};

/// What an item wrote for a repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Reading {
    /// Every row, every column shown, in the order the item wrote them.
    pub(crate) rows: &'static [&'static str],
    /// The causes for which the relation is read only in part, in emission order.
    pub(crate) causes: &'static [&'static str],
}

/// What a row's columns are shown against: the names, and the files of the run in the order of their numbers.
pub(crate) struct Shown<'a> {
    /// The names.
    pub(crate) symbols: &'a Symbols,
    /// The paths of the files of the run, in the order of their paths.
    pub(crate) files: &'a [&'a str],
}

impl Shown<'_> {
    /// A name, as its text.
    fn name(&self, symbol: Symbol) -> String {
        let text = match SymbolTableService.text_of(self.symbols, ByteSlice::from(&[][..]), symbol)
        {
            SymbolText::Text(text) => <&str>::from(text),
            SymbolText::NoBytes | SymbolText::NotUtf8 => "",
        };
        format!("{text:?}")
    }

    /// A file, by its path.
    fn file(&self, file: FileId) -> &str {
        usize::try_from(u32::from(file))
            .ok()
            .and_then(|place| self.files.get(place))
            .copied()
            .unwrap_or_default()
    }
}

/// A row shown with every column.
pub(crate) trait Show {
    /// The row as text.
    fn show(&self, shown: &Shown<'_>) -> String;
}

impl Show for PackageDependencyRow {
    /// Every column; the version requirement in `<..>` when there is one, with `!` when it admits one version, and each column of
    /// text after it that is not empty as `column=value`.
    fn show(&self, shown: &Shown<'_>) -> String {
        let mut written = String::new();
        for (column, value) in [
            ("branch", self.branch),
            ("tag", self.tag),
            ("revision", self.revision),
            ("interpreter", self.interpreter),
            ("catalog", self.catalog),
            ("replacement", self.replacement),
        ] {
            let value = shown.name(value);
            if value != "\"\"" {
                written.push(' ');
                written.push_str(column);
                written.push('=');
                written.push_str(&value);
            }
        }
        let requirement = shown.name(self.requirement);
        let version = if requirement == "\"\"" {
            String::new()
        } else if self.exact == Flag::Raised {
            format!(" <{requirement}>!")
        } else {
            format!(" <{requirement}>")
        };
        format!(
            "{} > {} {} {} {:?} {} {:?} {:?}{version}{written}",
            shown.file(self.source),
            shown.file(self.target),
            shown.name(self.binding),
            shown.name(self.package),
            self.kind,
            shown.name(self.condition),
            self.optional,
            self.origin
        )
    }
}

impl Show for WorkspaceMemberRow {
    fn show(&self, shown: &Shown<'_>) -> String {
        format!(
            "{} holds {}",
            shown.file(self.workspace),
            shown.file(self.package)
        )
    }
}

impl Show for SourceDependencyRow {
    fn show(&self, shown: &Shown<'_>) -> String {
        format!(
            "{} > {} at {}..{} as {}",
            shown.file(self.source),
            shown.file(self.target),
            u32::from(self.span.start),
            u32::from(self.span.end),
            shown.name(self.written)
        )
    }
}

impl Show for AnalyzedSourceRow {
    fn show(&self, shown: &Shown<'_>) -> String {
        shown.file(self.path).to_owned()
    }
}

impl Show for ManifestDiagnosticRow {
    fn show(&self, shown: &Shown<'_>) -> String {
        format!(
            "{} at {}..{} {} {} {} {} {}",
            shown.file(self.file),
            u32::from(self.span.start),
            u32::from(self.span.end),
            shown.name(self.location_kind),
            shown.name(self.phase),
            shown.name(self.schema),
            shown.name(self.code),
            shown.name(self.message)
        )
    }
}

impl Show for FilePackageRow {
    fn show(&self, shown: &Shown<'_>) -> String {
        format!("{} in {}", shown.file(self.path), shown.file(self.package))
    }
}

/// The rows an item writes, and why it says it reads in part.
pub(crate) struct Sink<Row> {
    /// Collected rows.
    rows: Vec<Row>,
    /// Partial reports in emission order.
    causes: Vec<String>,
}

impl<Row> Rows<Row> for Sink<Row> {
    fn write(&mut self, row: Row) {
        self.rows.push(row);
    }

    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        assert_eq!(missing, Missing::Any);
        self.causes.push(<&str>::from(report).to_owned());
    }

    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        assert_eq!(missing, Missing::Any);
        let cause: &str = report.into();
        self.causes
            .push(format!("{cause} (file {})", u32::from(file)));
    }
}

/// Visitor capturing the per-file notes emitted by `walk`.
struct NoteCapture<'a, W> {
    /// Worker selected at visitor construction.
    worker: &'a W,
    /// Captured notes bytes.
    notes: Bytes,
}

impl<W: ryo_language::Fillers<Instruments = QuietKit>> ryo_language::ParsedVisitServicePort<W>
    for NoteCapture<'_, W>
{
    fn visit<'file>(
        &mut self,
        file: ryo_language::ParsedFile<'file, W::Instruments, &mut W::File<'file>>,
    ) where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.worker, file.model);
        facts.notes(file.tree, file.request.source, &mut self.notes);
    }
}

/// The notes the language's own walk leaves of the file at `path` whose text is `text`; none for a file it does not read.
#[must_use = "returns the per-file notes bytes captured from walking the file"]
pub(crate) fn notes_of(path: &str, text: &str) -> Bytes {
    notes_with(&walk(), path, text)
}

/// Capture the same project note using a caller-selected worker.
pub(crate) fn notes_with<W>(walker: &W, path: &str, text: &str) -> Bytes
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    if walker.recognizes(SourcePath::from(path)) != ryo_language::Recognition::Reads {
        return Bytes::default();
    }
    let mut scratch = W::Scratch::default();
    let mut file_tree =
        ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut tree = ryo_language::writer(&mut file_tree, W::KIND_COUNT);
    let mut capture = NoteCapture {
        worker: walker,
        notes: Bytes::default(),
    };
    let request = ryo_language::WalkRequest {
        path: SourcePath::from(path),
        file: FileId::from(0_u32),
        source: ByteSlice::from(text.as_bytes()),
        fields: FieldRequest::Unwanted,
    };
    let result = ryo_language::walk::factory::new(walker, &mut tree, &mut scratch, &mut capture)
        .walk(request);
    match result {
        Ok(()) => capture.notes,
        Err(_) => Bytes::default(),
    }
}

/// Sink for the row type declared by this fixture’s manifest item.
pub(crate) type ItemSink<Item> = Sink<
    <<Item as ryo_language::declared::Manifest>::Relation as ryo_language::RelationsItem>::Row,
>;

/// What the item writes for the repository whose files are `files`, each with its path and its text, shown with every column: the
/// run asks for the links between the files, and the language's own walk notes each.
///
/// # Panics
///
/// When the project contract refuses the request, which it never does for a repository.
#[must_use = "returns the formatted rows and partial causes written by the manifest item"]
pub(crate) fn reading<Item>(files: &'static [(&'static str, &'static str)]) -> Reading
where
    <Item::Relation as ryo_language::RelationsItem>::Row: Show,
    Item: ManifestItem<QuietKit, ItemSink<Item>, Derived = Linked>,
    ryo_language::CatalogMembership: From<[Item::Relation; 0]>,
{
    let wanted = [Relation::SourceDependency, Relation::AnalyzedSource];
    read_requested::<Item>(files, &wanted)
}

/// Resolve only the relations selected by the caller, then invoke the concrete item's reader.
pub(crate) fn read_requested<Item>(
    files: &'static [(&'static str, &'static str)],
    wanted: &[Relation],
) -> Reading
where
    <Item::Relation as ryo_language::RelationsItem>::Row: Show,
    Item: ManifestItem<QuietKit, ItemSink<Item>, Derived = Linked>,
    ryo_language::CatalogMembership: From<[Item::Relation; 0]>,
{
    let mut sorted: Vec<(&str, &str)> = files.to_vec();
    sorted.sort_unstable();
    let paths: Vec<&str> = sorted.iter().map(|(path, _)| *path).collect();
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let root = RootPath::from(String::new());
    let manifests: Vec<ManifestFile> = files
        .iter()
        .map(|(path, text)| ManifestFile {
            path: FilePath::from((*path).to_owned()),
            text: ManifestText::from((*text).to_owned()),
        })
        .collect();
    let file_paths: Vec<FilePath> = paths
        .iter()
        .map(|path| FilePath::from((*path).to_owned()))
        .collect();
    let owned_notes: Vec<Bytes> = sorted
        .iter()
        .map(|(path, text)| notes_of(path, text))
        .collect();
    let note_slices: Vec<ByteSlice<'_>> = owned_notes.iter().map(Bytes::as_slice).collect();
    let request = ProjectRequest {
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        repository: Repository::Disk,
        root: &root,
        manifests: &manifests,
        files: &file_paths,
        notes: &note_slices,
        wanted,
    };
    let contract = project();
    let resolved_result = contract.resolve(&request);
    assert!(
        resolved_result.is_ok(),
        "the manifests are resolved: {resolved_result:?}"
    );
    let Ok(resolved) = resolved_result else {
        return Reading {
            rows: &[],
            causes: &[],
        };
    };
    let mut symbols = Symbols::default();
    let mut sink = Sink {
        rows: Vec::new(),
        causes: Vec::new(),
    };
    (Item::READER.read)(
        &QuietKit,
        &ManifestInput {
            request: &request,
            derived: &resolved.derived,
        },
        &mut symbols,
        ryo_language::ManifestSink::from(&mut sink),
    );
    let shown = Shown {
        symbols: &symbols,
        files: &paths,
    };
    let rows: Vec<&'static str> = sink
        .rows
        .iter()
        .map(|row| &*Box::leak(row.show(&shown).into_boxed_str()))
        .collect();
    let causes: Vec<&'static str> = sink
        .causes
        .into_iter()
        .map(|cause| &*Box::leak(cause.into_boxed_str()))
        .collect();
    Reading {
        rows: Box::leak(rows.into_boxed_slice()),
        causes: Box::leak(causes.into_boxed_slice()),
    }
}

/// A repository of the shape the cases read: a workspace at the root that holds the modules of `app/` and `libs/` but one, which two of
/// them need, one of which needs an outside module too.
pub(crate) const WORKSPACE: &[(&str, &str)] = &[
    (
        "go.work",
        "go 1.24\n\nuse (\n\t./app\n\t./libs/core\n\t./libs/util\n)\n",
    ),
    (
        "app/go.mod",
        "module example.com/app\n\ngo 1.24\n\nrequire (\n\texample.com/core v1.2.0\n\texample.com/util v0.1.0 // indirect\n\tgithub.com/other/lib v1.0.0\n)\n",
    ),
    ("app/main.go", "package main\n"),
    (
        "libs/core/go.mod",
        "module example.com/core\n\ngo 1.24\n\nrequire example.com/util v0.1.0\n\nreplace example.com/util => ../util\n",
    ),
    ("libs/core/core.go", "package core\n"),
    ("libs/util/go.mod", "module example.com/util\n\ngo 1.24\n"),
    ("libs/util/util.go", "package util\n"),
    ("skip/go.mod", "module example.com/skip\n"),
    ("skip/skip.go", "package skip\n"),
    ("README.md", ""),
];

/// The same repository with a manifest the tool cannot read in it.
pub(crate) const WITH_A_BROKEN_MANIFEST: &[(&str, &str)] = &[
    ("go.mod", "module example.com/a\n"),
    ("b/go.mod", "module example.com/b\nrequire (\n"),
    ("b/c.go", "package b\n"),
];

/// A repository whose workspace manifest the tool cannot read.
pub(crate) const WITH_A_BROKEN_WORKSPACE: &[(&str, &str)] = &[
    ("go.work", "go 1.24\n\nuse (\n\t./app\n"),
    ("app/go.mod", "module example.com/app\n"),
];

/// A repository whose Go files import one another every way the links read: a package of several files and its test, the module's own
/// path, the standard library, another module, a module nested in the root one, and a path under the module that names no directory.
pub(crate) const IMPORTS: &[(&str, &str)] = &[
    ("go.mod", "module example.com/app\n\ngo 1.24\n"),
    (
        "main.go",
        "package main\n\nimport (\n\t\"fmt\"\n\t\"example.com/app/internal/store\"\n\t\"example.com/app/missing\"\n\t\"github.com/other/lib\"\n)\n",
    ),
    ("internal/store/store.go", "package store\n"),
    (
        "internal/store/sql.go",
        "package store\n\nimport \"example.com/app/nested/lib\"\n",
    ),
    (
        "internal/store/store_test.go",
        "package store_test\n\nimport \"example.com/app/internal/store\"\n",
    ),
    (
        "cmd/tool/main.go",
        "package main\n\nimport \"example.com/app/internal/store\"\n",
    ),
    ("nested/go.mod", "module example.com/app/nested\n"),
    (
        "nested/lib/lib.go",
        "package lib\n\nimport \"example.com/app/internal/store\"\n",
    ),
    ("README.md", ""),
];
