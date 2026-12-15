//! Request each relation alone for a linked workspace and a refused manifest with an unresolved import.
use super::contracts::Written;
use super::projects;
use crate::domain::links::types::Linked;
use crate::fixtures::contract::QuietKit;
use ryo_language::declared::Manifest;
use ryo_language::{
    AnalyzedSourceRow, CatalogMembership, FilePackageRow, ManifestDiagnosticRow, ManifestItem,
    Missing, PackageDependencyRow, Relation, RelationsItem, SourceDependencyRow, Symbols,
    WorkspaceMemberRow,
};

/// The sorted file IDs are app.ts (0), lib/index.ts (1), lib/package.json (2) and package.json (3).
const WORKSPACE: &[(&str, &str)] = &[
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
            projects::shown(symbols, self.written)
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
            projects::shown(symbols, self.location_kind),
            projects::shown(symbols, self.phase),
            projects::shown(symbols, self.schema),
            projects::shown(symbols, self.code),
            projects::shown(symbols, self.message)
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
        .map(|symbol| projects::shown(symbols, symbol));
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
pub(crate) fn check<Item>(
    subject: &Item,
    relation: Relation,
    valid: &[&str],
    broken: &[&str],
    reports: &[(Option<u32>, &str)],
) where
    Item: ManifestItem<
            QuietKit,
            Written<<<Item as Manifest>::Relation as RelationsItem>::Row>,
            Derived = Linked,
        >,
    CatalogMembership: From<[Item::Relation; 0]>,
    <Item::Relation as RelationsItem>::Row: Describe,
{
    assert_eq!(Item::Relation::relation(), relation);
    assert!(
        !valid.is_empty() || !broken.is_empty(),
        "a concrete reader must write a row"
    );
    for (files, expected, causes) in [(WORKSPACE, valid, &[][..]), (BROKEN, broken, reports)] {
        let (written, symbols) = projects::read_requested::<Item>(files, vec![relation]);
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
    ryo_replay::report::contract_subject(std::any::type_name_of_val(&check::<Item>), subject);
}
