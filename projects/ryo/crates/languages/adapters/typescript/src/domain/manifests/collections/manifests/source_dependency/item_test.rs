//! The `source_dependency` item's cases, every row in full: each import that names another file of the repository, and how many
//! imports make the relation read in part.

use super::item::SourceDependencyItem;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::projects::{IMPORTS, WORKSPACE, read, shown};
use std::borrow::Cow;

/// The manifests and files of a repository: each file with its path and its text.
type Input = &'static [(&'static str, &'static str)];
/// Source, target, byte range and whitespace-stripped spelling of one import.
type Link = (u32, u32, u32, u32, Cow<'static, str>);
type Value = (Cow<'static, [Link]>, usize);
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("each_import_of_a_file_of_the_repository_is_a_row_to_it"),
        word: Word::Succeeds,
        input: || IMPORTS,
        expect: Expect::Value((
            Cow::Borrowed(&[
                (7, 6, 0, 24, Cow::Borrowed("import{a}from'./a';")),
                (7, 0, 25, 57, Cow::Borrowed("import{b}from'../lib/b.js';")),
                (7, 1, 58, 85, Cow::Borrowed("import{c}from'@lib/c';")),
                (7, 9, 86, 119, Cow::Borrowed("importtype{D}from'./types';")),
                (7, 8, 186, 208, Cow::Borrowed("export*from'./dir';")),
                (7, 2, 269, 295, Cow::Borrowed("import{u}from'lib/u';")),
                (8, 7, 0, 29, Cow::Borrowed("import{app}from'../app';")),
            ]),
            2,
        )),
    },
    Case {
        name: CaseName("a_repository_whose_files_import_nothing_has_no_row"),
        word: Word::Succeeds,
        input: || WORKSPACE,
        expect: Expect::Value((Cow::Borrowed(&[]), 0)),
    },
];

fn subject(files: Input) -> Value {
    let (written, symbols) =
        read::<SourceDependencyItem<crate::fixtures::contracts::QuietReaders>>(files);
    let rows: Vec<Link> = written
        .rows
        .iter()
        .map(|row| {
            (
                u32::from(row.source),
                u32::from(row.target),
                u32::from(row.span.start),
                u32::from(row.span.end),
                Cow::Owned(shown(&symbols, row.written)),
            )
        })
        .collect();
    (Cow::Owned(rows), written.partial)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    crate::fixtures::manifest::check(
        &SourceDependencyItem::<crate::fixtures::contracts::QuietReaders>(
            core::marker::PhantomData,
        ),
        ryo_language::Relation::SourceDependency,
        &["0 > 1 at 0..21 as import'./lib/index';"],
        &[],
        &[(
            Some(0),
            "`./unknown` names a file of the repository that no file is",
        )],
    );
}
