//! Reading the manifests of a small repository with the language's own project contract, for the tests of the
//! items of a manifest relation.

use crate::domain::links::types::Linked;
use crate::fixtures::contract::QuietKit;
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::walk::interface::WalkProviderServicePort as _;
use ryo_language::{
    ByteSlice, Bytes, FactSource as _, FileId, FilePath, Flag, ManifestFile, ManifestInput,
    ManifestItem, ManifestText, Missing, ProjectRequest, RelationsItem, ReportText, Repository,
    RootPath, Rows, SourcePath, Symbol, SymbolTable as _, SymbolTableService, Symbols,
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
    pub(crate) fn name(&self, symbol: Symbol) -> String {
        use ryo_language::Terms as _;
        // The provider reserves reason 22 for a requirement that writes no name.
        if symbol
            == ryo_language::TermsService
                .unknown_symbol(ryo_language::unknown_reason_from_le_bytes([22]))
        {
            return String::from("<unnamed>");
        }
        let text = match SymbolTableService.text_of(self.symbols, ByteSlice::from(&b""[..]), symbol)
        {
            ryo_language::SymbolText::Text(name) => <&str>::from(name),
            ryo_language::SymbolText::NoBytes | ryo_language::SymbolText::NotUtf8 => "",
        };
        format!("{text:?}")
    }

    /// A file, by its path.
    pub(crate) fn file(&self, file: FileId) -> &str {
        match usize::try_from(u32::from(file)) {
            Ok(place) => self.files.get(place).copied().unwrap_or_default(),
            Err(_) => "",
        }
    }
}

/// A row shown with every column.
pub(crate) trait Show {
    /// The row as text.
    fn show(&self, shown: &Shown<'_>) -> String;
}

impl Show for ryo_language::PackageDependencyRow {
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

impl Show for ryo_language::WorkspaceMemberRow {
    fn show(&self, shown: &Shown<'_>) -> String {
        format!(
            "{} holds {}",
            shown.file(self.workspace),
            shown.file(self.package)
        )
    }
}

impl Show for ryo_language::SourceDependencyRow {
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

impl Show for ryo_language::AnalyzedSourceRow {
    fn show(&self, shown: &Shown<'_>) -> String {
        shown.file(self.path).to_owned()
    }
}

impl Show for ryo_language::FilePackageRow {
    fn show(&self, shown: &Shown<'_>) -> String {
        format!("{} in {}", shown.file(self.path), shown.file(self.package))
    }
}

/// The rows an item writes, and why it says it reads in part.
pub(crate) struct Sink<Row> {
    /// Rows written by the item.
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

/// Visitor capturing encoded per-file walk notes.
struct NotesCollector<'a, W>(&'a mut Bytes, &'a W);

impl<W: ryo_language::Fillers<Instruments = QuietKit>> ryo_language::ParsedVisitServicePort<W>
    for NotesCollector<'_, W>
{
    fn visit<'file>(
        &mut self,
        file: ryo_language::ParsedFile<'file, W::Instruments, &mut W::File<'file>>,
    ) where
        W: 'file,
    {
        let mut facts = ryo_language::connection::factory::new(self.1, file.model);
        facts.notes(file.tree, file.request.source, self.0);
    }
}

/// The notes of the file at `path`: what the walk leaves of its imports, encoded.
///
/// # Panics
///
/// When a Python file is not walked.
#[must_use = "caller attaches these encoded notes to a ProjectRequest"]
pub(crate) fn notes_of(path: &str, text: &str) -> Bytes {
    let walk = super::contracts::walk();
    if walk.recognizes(SourcePath::from(path)) != ryo_language::Recognition::Reads {
        return Bytes::default();
    }
    let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut scratch = crate::inbound::use_cases::walk::use_case::PythonWalkScratch::default();
    let mut out = Bytes::default();
    let mut collector = NotesCollector(&mut out, &walk);
    let walked = super::walking::walked_with(
        &walk,
        path,
        text.as_bytes(),
        &mut table,
        &mut scratch,
        &mut collector,
    );
    let is_python = std::path::Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("py"));
    assert!(walked.is_ok() || !is_python, "the source is walked");
    out
}

/// Sink for the row type declared by this fixture’s manifest item.
type ItemSink<Item> =
    Sink<<<Item as ryo_language::declared::Manifest>::Relation as RelationsItem>::Row>;

/// What the item writes for the repository whose files are `files`, shown with every column.
///
/// # Panics
///
/// When the project contract refuses the request.
#[must_use = "caller asserts expected rows and causes against this reading"]
pub(crate) fn reading<Item>(files: &'static [(&'static str, &'static str)]) -> Reading
where
    <Item::Relation as RelationsItem>::Row: Show,
    Item: ManifestItem<QuietKit, ItemSink<Item>, Derived = Linked>,
    ryo_language::CatalogMembership: From<[Item::Relation; 0]>,
{
    let wanted = [
        ryo_language::Relation::SourceDependency,
        ryo_language::Relation::AnalyzedSource,
        <Item::Relation as RelationsItem>::relation(),
    ];
    read_requested::<Item>(files, &wanted)
}

/// Resolve only the relations selected by the caller, then invoke the concrete item's reader.
pub(crate) fn read_requested<Item>(
    files: &'static [(&'static str, &'static str)],
    wanted: &[ryo_language::Relation],
) -> Reading
where
    <Item::Relation as RelationsItem>::Row: Show,
    Item: ManifestItem<QuietKit, ItemSink<Item>, Derived = Linked>,
    ryo_language::CatalogMembership: From<[Item::Relation; 0]>,
{
    let mut sorted: Vec<(&str, &str)> = files.to_vec();
    sorted.sort_unstable();
    let paths: Vec<&str> = sorted.iter().map(|(path, _)| *path).collect();
    let search_scope = ryo_language::ProjectSearchScope::default();
    let given_inventory = ryo_language::GivenProjectInventory {
        entries: Vec::new(),
        completeness: ryo_language::ProjectInventoryCompleteness::CompleteWithinDeclaredScope,
    };
    let observed_entries = ryo_language::ObservedEntries::default();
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
        repository: Repository::Given,
        root: &root,
        manifests: &manifests,
        files: &file_paths,
        notes: &note_slices,
        wanted,
    };
    let contract = super::contracts::project();
    let resolved = match contract.resolve(&request) {
        Ok(resolved) => resolved,
        Err(error) => panic!("the manifests are resolved: {error:?}"),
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

/// A repository of the shape the cases read: a workspace at the root that holds the packages below `packages/` but one.
pub(crate) const WORKSPACE: &[(&str, &str)] = &[
    (
        "pyproject.toml",
        "[project]\nname = \"Root_Pkg\"\ndependencies = [\"Lib-One>=1.0\", \"requests[security]>=2 ; python_version >= '3.9'\"]\n[project.optional-dependencies]\ndocs = [\"lib.two\"]\n[dependency-groups]\ndev = [\"pytest\", \"lib-one\"]\n[build-system]\nrequires = [\"setuptools>=61\"]\n[tool.uv.workspace]\nmembers = [\"packages/*\"]\nexclude = [\"packages/skip\"]\n",
    ),
    (
        "packages/lib_one/pyproject.toml",
        "[project]\nname = \"lib-one\"\ndependencies = [\"numpy==2.1.0\"]\n",
    ),
    ("packages/lib_one/src/lib_one/__init__.py", ""),
    (
        "packages/lib.two/pyproject.toml",
        "[project]\nname = \"lib.two\"\ndependencies = [\"lib-one ; sys_platform == 'win32'\"]\n",
    ),
    (
        "packages/skip/pyproject.toml",
        "[project]\nname = \"skip\"\n",
    ),
    ("app.py", ""),
    ("README.md", ""),
];

/// The same repository with a manifest the tool cannot read in it.
pub(crate) const WITH_A_BROKEN_MANIFEST: &[(&str, &str)] = &[
    ("pyproject.toml", "[project]\nname = \"a\"\n"),
    ("b/pyproject.toml", "[project\nname = "),
    ("b/c.py", ""),
];

/// A monorepo of the shape the alpha reads end to end.
pub(crate) const MONOREPO: &[(&str, &str)] = &[
    (
        "pyproject.toml",
        "[project]\nname = \"app\"\ndependencies = [\"lib-one>=1\"]\n[tool.uv.workspace]\nmembers = [\"packages/*\"]\n",
    ),
    (
        "packages/lib_one/pyproject.toml",
        "[project]\nname = \"lib-one\"\n",
    ),
    ("packages/lib_one/src/lib_one/__init__.py", ""),
    (
        "requirements-dev.txt",
        "pytest\nlib-one ; sys_platform == 'win32'\n",
    ),
    ("app.py", ""),
];

/// A repository whose Python files import one another every way the links read.
pub(crate) const IMPORTS: &[(&str, &str)] = &[
    (
        "pyproject.toml",
        "[project]\nname = \"app\"\n[tool.uv.workspace]\nmembers = [\"packages/*\"]\n",
    ),
    (
        "packages/lib_one/pyproject.toml",
        "[project]\nname = \"lib-one\"\n",
    ),
    (
        "packages/lib_one/src/lib_one/__init__.py",
        "from .workers import run\nfrom . import workers\n",
    ),
    (
        "packages/lib_one/src/lib_one/workers.py",
        "from .. import nowhere\n",
    ),
    (
        "app.py",
        "import os\nimport lib_one\nfrom lib_one import workers\nfrom lib_one import run\nfrom ns.part import thing\nimport lib_one.absent\nfrom tools import cli\n",
    ),
    ("ns/part.py", ""),
    ("tools/__init__.py", ""),
    ("tools/cli.py", "import app\n"),
];
