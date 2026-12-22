//! Request each relation alone for a linked workspace and a refused manifest with an unresolved import.
use super::contracts::Written;
use crate::domain::links::types::Linked;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts;
use crate::lib_test::observe::Observe as _;
use ryo_language::AnalyzedSourceRow;
use ryo_language::CatalogMembership;
use ryo_language::FileId;
use ryo_language::FilePackageRow;
use ryo_language::ManifestDiagnosticRow;
use ryo_language::Missing;
use ryo_language::PackageDependencyRow;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort;
use ryo_language::SourceDependencyRow;
use ryo_language::Symbol;
use ryo_language::WorkspaceMemberRow;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::manifest::interface::ManifestReader;
use ryo_language::connection::concepts::manifest::interface::ManifestServicePort;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestInput;
use ryo_language::connection::concepts::manifest::types::ManifestSink;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::manifest_item::interface::Manifest;
use ryo_language::connection::concepts::manifest_item::interface::ManifestItemServicePort as ManifestItem;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::Recognition;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;

/// The sorted file IDs are app.ts (0), lib/index.ts (1), lib/package.json (2) and package.json (3).
const PRIMARY_WORKSPACE: &[(&str, &str)] = &[
    (
        "package.json",
        r#"{"name":"root","workspaces":["lib"],"dependencies":{"lib":"workspace:*"}}"#,
    ),
    ("lib/package.json", r#"{"name":"lib"}"#),
    ("lib/index.ts", "export const value = 1;"),
    ("app.ts", "import './lib/index';"),
];
const BROKEN: &[(&str, &str)] = &[("bad.ts", "import './unknown';"), ("package.json", "{")];

/// Present every field in declaration order, resolving symbols independently of the reader.
pub(crate) trait Describe {
    fn describe(&self, symbols: &Symbols) -> String;
}
impl Describe for AnalyzedSourceRow {
    fn describe(&self, _: &Symbols) -> String {
        u32::from(self.path).to_string()
    }
}
impl Describe for FilePackageRow {
    fn describe(&self, _: &Symbols) -> String {
        format!("{} in {}", u32::from(self.path), u32::from(self.package))
    }
}
impl Describe for WorkspaceMemberRow {
    fn describe(&self, _: &Symbols) -> String {
        format!(
            "{} contains {}",
            u32::from(self.workspace),
            u32::from(self.package)
        )
    }
}
impl Describe for SourceDependencyRow {
    fn describe(&self, symbols: &Symbols) -> String {
        format!(
            "{} > {} at {}..{} as {}",
            u32::from(self.source),
            u32::from(self.target),
            u32::from(self.span.start),
            u32::from(self.span.end),
            shown(symbols, self.written)
        )
    }
}
impl Describe for ManifestDiagnosticRow {
    fn describe(&self, symbols: &Symbols) -> String {
        format!(
            "{} {}..{} {} {} {} {} {}",
            u32::from(self.file),
            u32::from(self.span.start),
            u32::from(self.span.end),
            shown(symbols, self.location_kind),
            shown(symbols, self.phase),
            shown(symbols, self.schema),
            shown(symbols, self.code),
            shown(symbols, self.message)
        )
    }
}
impl Describe for PackageDependencyRow {
    fn describe(&self, symbols: &Symbols) -> String {
        let names = [
            self.binding,
            self.package,
            self.condition,
            self.requirement,
            self.branch,
            self.tag,
            self.revision,
            self.interpreter,
            self.catalog,
            self.replacement,
        ]
        .map(|symbol| shown(symbols, symbol));
        format!(
            "{} > {} {:?} {:?} {:?} {:?} {names:?}",
            u32::from(self.source),
            u32::from(self.target),
            self.kind,
            self.optional,
            self.origin,
            self.exact
        )
    }
}

/// Assert every row and report against independently declared values for the two repositories.
pub(crate) fn check<Item, W>(
    worker: &W,
    subject: &Item,
    relation: Relation,
    valid: &[&str],
    broken: &[&str],
    reports: &[(Option<u32>, &str)],
) where
    Item: ManifestItem<
            W,
            Written<<<Item as Manifest>::Relation as RelationsItem>::Row>,
            Derived = Linked,
        >,
    CatalogMembership: From<[Item::Relation; 0]>,
    ProjectFileRows: RowsServicePort<<Item::Relation as RelationsItem>::Row>,
    <Item::Relation as RelationsItem>::Row: Describe,
    W: ManifestServicePort,
{
    assert_eq!(Item::Relation::RELATION, relation);
    assert!(
        !valid.is_empty() || !broken.is_empty(),
        "a concrete reader must write a row"
    );
    for (files, expected, causes) in [
        (PRIMARY_WORKSPACE, valid, &[][..]),
        (BROKEN, broken, reports),
    ] {
        let (written, symbols) = read_requested::<Item, W>(worker, files, vec![relation]);
        let rows: Vec<_> = written
            .rows
            .iter()
            .map(|row| row.describe(&symbols))
            .collect();
        assert_eq!(rows, expected);
        let partial: Vec<_> = causes
            .iter()
            .map(|&(file, reason)| (file, reason.to_owned(), Missing::Any))
            .collect();
        assert_eq!(written.reports, partial);
    }
    ryo_replay::report::contract_subject(std::any::type_name_of_val(&check::<Item, W>), subject);
}

/// Standalone items use the same interning policy as the registered language.
pub(crate) fn worker() -> impl ManifestServicePort {
    ryo_language::connection::concepts::manifest::factory::new(
        QuietKit,
        crate::lib_test::wiring::table(QuietKit),
    )
}

/// A workspace of npm, pnpm and TypeScript manifests, by path and text, that the project contract reads whole.
pub(crate) const WORKSPACE: &[(&str, &str)] = &[
    (
        "package.json",
        r#"{"name":"root","workspaces":{"packages":["packages/*","!packages/skip"]},"dependencies":{"core":"workspace:*","outside":"=4.6.0","alias":"npm:core@1"},"devDependencies":{"core":"*"},"peerDependencies":{"core":"*"},"optionalDependencies":{"util":"*"}}"#,
    ),
    ("packages/core/package.json", r#"{"name":"core"}"#),
    ("packages/core/index.ts", "export const value = 1;"),
    ("packages/util/package.json", r#"{"name":"util"}"#),
    (
        "packages/util/tsconfig.json",
        "{ // config\n\"references\": [{\"path\":\"../core\"}], }",
    ),
    ("packages/core/tsconfig.json", "{}"),
    ("packages/skip/package.json", r#"{"name":"skip"}"#),
    ("index.ts", "export {};"),
];

/// A repository whose files import one another every way the links read: relative specifiers, a JavaScript ending written for a
/// TypeScript file, a declaration file, a directory's `index`, an alias of `paths` and a path from `baseUrl`, a package of the repository
/// and one outside it, and two imports that name a file of the repository no file is.
pub(crate) const IMPORTS: &[(&str, &str)] = &[
    (
        "package.json",
        r#"{"name":"app","workspaces":["packages/*"],"dependencies":{"core":"*"}}"#,
    ),
    (
        "tsconfig.json",
        r#"{"compilerOptions":{"baseUrl":".","paths":{"@lib/*":["lib/*"],"@gone/*":["missing/*"]}}}"#,
    ),
    ("packages/core/package.json", r#"{"name":"core"}"#),
    ("packages/core/index.ts", "export const value = 1;\n"),
    (
        "src/app.ts",
        "import { a } from './a';\nimport { b } from '../lib/b.js';\nimport { c } from '@lib/c';\nimport type { D } from './types';\nimport { value } from 'core';\nimport { readFile } from 'node:fs';\nexport * from './dir';\nimport { x } from './missing';\nimport { y } from '@gone/y';\nimport { u } from 'lib/u';\n",
    ),
    ("src/a.ts", "export const a = 1;\n"),
    ("lib/b.ts", ""),
    ("lib/c.tsx", ""),
    ("lib/u.ts", ""),
    ("src/types.d.ts", ""),
    ("src/dir/index.ts", "import { app } from '../app';\n"),
];

/// The project contract over the real adapters and notes, for the tests of the contract.
#[must_use = "constructs the real TypeScript project use case for unit tests"]
pub(crate) fn project() -> impl ProjectUseCase<Derived = Linked> {
    contracts::project()
}

/// The notes the language's own walk leaves of the file at `path` whose text is `text`; empty for a file it does not read.
#[must_use = "returns the per-file notes emitted by walking the file"]
pub(crate) fn notes_of(path: &str, text: &str) -> Bytes {
    let linked = match contracts::linked() {
        Ok(connection) => connection,
        Err(error) => panic!("typescript language links cleanly for notes_of: {error}"),
    };
    let walk = linked.as_ref().walk.as_ref();
    // Project fixtures include manifest files that deliberately have no source notes.
    if walk.recognizes(SourcePath::from(path)) != Recognition::Reads {
        return Bytes::default();
    }
    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let mut notes = Bytes::default();
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from(path),
            file: FileId::from(0_u32),
            source: ByteSlice::from(text.as_bytes()),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Wanted,
        words: WordRequest::Unwanted,
    };
    let visited = reader.visit(request, &mut symbols, &mut |file, _symbols| {
        notes = file.notes.clone();
    });
    assert!(visited.is_ok(), "failed to collect notes for {path}");
    notes
}

/// Owned backing storage for a borrowed `ProjectRequest<'_>` in TypeScript unit tests.
pub(crate) struct OwnedProjectRequest {
    /// Repository root path.
    root: RootPath,
    /// Repository source mode.
    repository: Repository,
    /// Declared search scope.
    search_scope: ProjectSearchScope,
    /// Host-supplied inventory.
    given_inventory: GivenProjectInventory,
    /// Observed candidate entries.
    observed_entries: ObservedEntries,
    /// Manifest files supplied to the project reader.
    manifests: Vec<ManifestFile>,
    /// Files listed in the run.
    files: Vec<FilePath>,
    /// Owned per-file notes in `files` order.
    notes: Vec<Bytes>,
    /// Requested project relations.
    wanted: Vec<Relation>,
}

impl OwnedProjectRequest {
    /// Borrows this request storage as a `ProjectRequest<'_>` after slicing `notes`.
    #[must_use = "passes the borrowed ProjectRequest to ProjectUseCase"]
    pub(crate) fn with_request<R>(&self, run: impl FnOnce(&ProjectRequest<'_>) -> R) -> R {
        let note_slices: Vec<ByteSlice<'_>> = self.notes.iter().map(ByteSlice::from).collect();
        let req = ProjectRequest {
            root: &self.root,
            repository: self.repository,
            search_scope: &self.search_scope,
            given_inventory: &self.given_inventory,
            observed_entries: &self.observed_entries,
            manifests: &self.manifests,
            files: &self.files,
            notes: &note_slices,
            wanted: &self.wanted,
        };
        run(&req)
    }
}

/// The request of a run over the repository whose files are `files`, each with its path and its text, that asks for the relations
/// `wanted`: the language's own walk notes each file.
#[must_use = "builds an OwnedProjectRequest for unit tests"]
pub(crate) fn request(files: &[(&str, &str)], wanted: Vec<Relation>) -> OwnedProjectRequest {
    let mut files = files.to_vec();
    files.sort_by_key(|(path, _)| *path);
    OwnedProjectRequest {
        search_scope: ProjectSearchScope::default(),
        given_inventory: GivenProjectInventory::default(),
        observed_entries: ObservedEntries::default(),
        repository: Repository::Disk,
        root: RootPath::from(String::new()),
        manifests: files
            .iter()
            .filter(|(path, _)| {
                path.ends_with("package.json")
                    || path.ends_with("tsconfig.json")
                    || path.ends_with("pnpm-workspace.yaml")
            })
            .map(|(path, text)| ManifestFile {
                path: FilePath::from((*path).to_owned()),
                text: ManifestText::from((*text).to_owned()),
            })
            .collect(),
        files: files
            .iter()
            .map(|(path, _)| FilePath::from((*path).to_owned()))
            .collect(),
        notes: files
            .iter()
            .map(|(path, text)| notes_of(path, text))
            .collect(),
        wanted,
    }
}

/// Sink for the row type declared by this fixture’s manifest item.
type ItemSink<Item> = Written<<<Item as Manifest>::Relation as RelationsItem>::Row>;

/// What the item writes for the repository whose files are `files`, the run asking for the links between them.
#[must_use = "returns the rows and symbols produced by the manifest item"]
pub(crate) fn read<Item, W>(
    worker: &W,
    files: &[(&str, &str)],
) -> (Written<<Item::Relation as RelationsItem>::Row>, Symbols)
where
    Item: ManifestItem<W, ItemSink<Item>, Derived = Linked>,
    CatalogMembership: From<[Item::Relation; 0]>,
    ProjectFileRows: RowsServicePort<<Item::Relation as RelationsItem>::Row>,
    W: ManifestServicePort,
{
    read_requested::<Item, W>(
        worker,
        files,
        vec![Relation::SourceDependency, Relation::AnalyzedSource],
    )
}

/// Read a concrete item with only the given relations requested.
pub(crate) fn read_requested<Item, W>(
    worker: &W,
    files: &[(&str, &str)],
    wanted: Vec<Relation>,
) -> (Written<<Item::Relation as RelationsItem>::Row>, Symbols)
where
    Item: ManifestItem<W, ItemSink<Item>, Derived = Linked>,
    CatalogMembership: From<[Item::Relation; 0]>,
    ProjectFileRows: RowsServicePort<<Item::Relation as RelationsItem>::Row>,
    W: ManifestServicePort,
{
    let owned = request(files, wanted);
    owned.with_request(|request| {
        let resolved = match project().resolve(request) {
            Ok(resolved) => resolved,
            Err(error) => panic!("project resolved: {error}"),
        };
        let mut rows = Written {
            rows: Vec::new(),
            partial: 0,
            reports: Vec::new(),
        };
        let mut symbols = Symbols::default();
        let ManifestReader::Declared { read, .. } = Item::READER;
        read(
            worker,
            &ManifestInput {
                request,
                derived: &resolved.derived,
            },
            &mut symbols,
            ManifestSink::from(&mut rows),
        );
        (rows, symbols)
    })
}

/// The text `symbol` stands for, or nothing when it stands for none.
#[must_use = "returns the decoded symbol spelling"]
pub(crate) fn shown(symbols: &Symbols, symbol: Symbol) -> String {
    match crate::lib_test::wiring::table(QuietKit).text_of(
        symbols,
        ByteSlice::from(&[][..]),
        symbol,
    ) {
        SymbolText::Text(text) => <&str>::from(text).to_owned(),
        SymbolText::NoBytes | SymbolText::NotUtf8 => String::new(),
    }
}
