//! Small npm repositories and a manifest reader harness for unit tests.

use super::contract::QuietKit;
use super::contracts;
use crate::QuietReaders;
use crate::domain::links::types::Linked;
use crate::domain::manifests::interface::Manifests as _;
use ryo_language::Connected as _;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    ByteSlice, Bytes, FieldRequest, FileId, FilePath, GivenProjectInventory, LanguageNaming,
    ManifestFile, ManifestInput, ManifestItem, ManifestText, Missing, NoteRequest, ObservedEntries,
    ProjectRequest, ProjectSearchScope, Relation, RelationsItem, ReportText, Repository, RootPath,
    Rows, SourcePath, Symbol, SymbolTable as _, SymbolTableService, Symbols, VisitRequest,
    WalkRequest, WordRequest,
};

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
    let linked = match crate::linked(QuietKit) {
        Ok(connection) => connection,
        Err(error) => panic!("typescript language links cleanly for notes_of: {error}"),
    };
    let walk = linked.walk();
    let mut reader = walk.open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut symbols = Symbols::default();
    let mut notes = Bytes::default();
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from(path),
            file: FileId::from(0_u32),
            source: ByteSlice::from(text.as_bytes()),
            fields: FieldRequest::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Wanted,
        words: WordRequest::Unwanted,
    };
    let _visited = reader.visit(request, &mut tree, &mut symbols, &mut |file, _symbols| {
        notes = file.notes.clone();
    });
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
        let note_slices: Vec<ByteSlice<'_>> = self.notes.iter().map(Bytes::as_slice).collect();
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

/// A sink for the rows a manifest relation writes, which keeps them and counts the partial answers.
pub(crate) struct Written<Row> {
    /// The rows written, in order.
    pub(crate) rows: Vec<Row>,
    /// How many times the relation said its answer was partial.
    pub(crate) partial: usize,
    /// Exact cause, file scope when known, and missing-row classification, in emission order.
    pub(crate) reports: Vec<(Option<u32>, String, Missing)>,
}

impl<Row> Rows<Row> for Written<Row> {
    fn write(&mut self, row: Row) {
        self.rows.push(row);
    }

    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        self.reports.push((
            Some(u32::from(file)),
            <&str>::from(report).to_owned(),
            missing,
        ));
        self.partial += 1;
    }

    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        self.reports
            .push((None, <&str>::from(report).to_owned(), missing));
        self.partial += 1;
    }
}

/// What the item writes for the repository whose files are `files`, the run asking for the links between them.
#[must_use = "returns the rows and symbols produced by the manifest item"]
pub(crate) fn read<Item>(
    files: &[(&str, &str)],
) -> (Written<<Item::Relation as RelationsItem>::Row>, Symbols)
where
    Item: ManifestItem<QuietReaders, Derived = Linked>,
    ryo_language::CatalogMembership: From<[Item::Relation; 0]>,
{
    read_requested::<Item>(
        files,
        vec![Relation::SourceDependency, Relation::AnalyzedSource],
    )
}

/// Read a concrete item with only the given relations requested.
pub(crate) fn read_requested<Item>(
    files: &[(&str, &str)],
    wanted: Vec<Relation>,
) -> (Written<<Item::Relation as RelationsItem>::Row>, Symbols)
where
    Item: ManifestItem<QuietReaders, Derived = Linked>,
    ryo_language::CatalogMembership: From<[Item::Relation; 0]>,
{
    let owned = request(files, wanted);
    owned.with_request(|request| {
        let project = crate::build_project(
            QuietKit,
            crate::fixtures::packages(),
            core::convert::identity,
        );
        let resolved = match project.resolve(request) {
            Ok(resolved) => resolved,
            Err(error) => panic!("project resolved: {error}"),
        };
        let mut rows = Written {
            rows: Vec::new(),
            partial: 0,
            reports: Vec::new(),
        };
        let mut symbols = Symbols::default();
        (Item::READER.read)(
            project.ports.manifests.readers(),
            &ManifestInput {
                request,
                derived: &resolved.derived,
            },
            &mut symbols,
            &mut rows,
        );
        (rows, symbols)
    })
}

/// The text `symbol` stands for, or nothing when it stands for none.
#[must_use = "returns the decoded symbol spelling"]
pub(crate) fn shown(symbols: &Symbols, symbol: Symbol) -> String {
    match SymbolTableService.text_of(symbols, ByteSlice::from(&[][..]), symbol) {
        ryo_language::SymbolText::Text(text) => <&str>::from(text).to_owned(),
        ryo_language::SymbolText::NoBytes | ryo_language::SymbolText::NotUtf8 => String::new(),
    }
}
