//! The `links` service's cases: where an import leads as Python's import system finds it, the module before a name, the package's own
//! directories before the others', and a namespace package or a module outside the repository is no file and no doubt.
use super::interface::LinksServicePort;
use super::types::{ImportOutcome, Link, Linked, UnlinkedImport, WrittenImport};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::fact_notes::types::{
    DottedPath, ImportForm, ImportNote, ImportSpelling, Level, Note, PythonFileNote,
};
use crate::domain::packages::types::{
    Declared, ManifestPath, Naming, Package, PackageName, PackageSet,
};
use crate::fixtures::contract::QuietKit;
use ryo_language::FileId;
use ryo_language::Offset;
use ryo_language::author::types::FilePath;

/// The files of the repository the cases import in, in the order of their paths, and the directories of its packages.
const FILES: &[&str] = &[
    "a/__init__.py",
    "a/b.py",
    "a/c.pyi",
    "lib/pyproject.toml",
    "lib/src/m/__init__.py",
    "lib/src/m/n.py",
    "lib/src/x.py",
    "ns/p.py",
    "pyproject.toml",
    "x.py",
];

/// A named package with no redirects or constraints.
fn package(path: &str, name: &str) -> Package {
    Package {
        manifest: ManifestPath(path.into()),
        declared: Declared {
            name: Naming::Named(PackageName(name.into())),
            members: Vec::new(),
            excludes: Vec::new(),
            requirements: Vec::new(),
            sources: Vec::new(),
            overrides: Vec::new(),
        },
    }
}

/// An import written in a file: the file, the form, the dots and the path.
type Input = (&'static str, ImportForm, u32, &'static str);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LinkOutcome {
    /// Index of the linked file in the supplied list.
    File(u32),
    /// Namespace package.
    Namespace,
    /// External path.
    Outside,
    /// Missing project path.
    Unresolved,
}
type Failure = ();

/// The rows of this part's cases.
type Value = LinkOutcome;
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_package_is_its_init"),
        word: Word::Succeeds,
        input: || ("x.py", ImportForm::Module, 0, "a"),
        expect: Expect::Value(Value::File(0_u32)),
    },
    Case {
        name: CaseName("a_module_is_its_file"),
        word: Word::Succeeds,
        input: || ("x.py", ImportForm::Module, 0, "a.b"),
        expect: Expect::Value(Value::File(1_u32)),
    },
    Case {
        name: CaseName("a_module_with_a_stub_alone_is_its_stub"),
        word: Word::Succeeds,
        input: || ("x.py", ImportForm::Module, 0, "a.c"),
        expect: Expect::Value(Value::File(2_u32)),
    },
    Case {
        name: CaseName("a_name_a_package_defines_is_its_init"),
        word: Word::Succeeds,
        input: || ("x.py", ImportForm::Name, 0, "a.thing"),
        expect: Expect::Value(Value::File(0_u32)),
    },
    Case {
        name: CaseName("a_package_in_the_src_layout_of_another_package_is_found"),
        word: Word::Succeeds,
        input: || ("x.py", ImportForm::Name, 0, "m.n"),
        expect: Expect::Value(Value::File(5_u32)),
    },
    Case {
        name: CaseName("the_importing_packages_src_precedes_another_packages_root"),
        word: Word::Succeeds,
        input: || ("lib/src/m/n.py", ImportForm::Module, 0, "x"),
        expect: Expect::Value(Value::File(6_u32)),
    },
    Case {
        name: CaseName("a_relative_import_starts_from_the_file_s_package"),
        word: Word::Succeeds,
        input: || ("lib/src/m/n.py", ImportForm::Name, 1, "thing"),
        expect: Expect::Value(Value::File(4_u32)),
    },
    Case {
        name: CaseName("a_relative_import_above_the_root_is_unresolved"),
        word: Word::Succeeds,
        input: || ("x.py", ImportForm::Name, 3, "thing"),
        expect: Expect::Value(Value::Unresolved),
    },
    Case {
        name: CaseName("a_namespace_package_is_no_file"),
        word: Word::Succeeds,
        input: || ("x.py", ImportForm::Module, 0, "ns"),
        expect: Expect::Value(Value::Namespace),
    },
    Case {
        name: CaseName("a_module_of_a_namespace_package_is_its_file"),
        word: Word::Succeeds,
        input: || ("x.py", ImportForm::Everything, 0, "ns.p"),
        expect: Expect::Value(Value::File(7_u32)),
    },
    Case {
        name: CaseName("a_missing_module_of_a_package_of_the_repository_is_unresolved"),
        word: Word::Succeeds,
        input: || ("x.py", ImportForm::Module, 0, "a.missing"),
        expect: Expect::Value(Value::Unresolved),
    },
    Case {
        name: CaseName("a_module_no_package_of_the_repository_names_is_outside_it"),
        word: Word::Succeeds,
        input: || ("x.py", ImportForm::Module, 0, "requests.adapters"),
        expect: Expect::Value(Value::Outside),
    },
];

fn subject((path, form, level, dotted): Input) -> Value {
    let files: Vec<FilePath> = FILES
        .iter()
        .map(|each| FilePath::from((*each).to_owned()))
        .collect();
    let packages = PackageSet {
        packages: vec![
            package("lib/pyproject.toml", "lib"),
            package("pyproject.toml", "app"),
        ],
        refused: Vec::new(),
    };
    let source = FILES
        .binary_search(&path)
        .expect("fixture lists the importing file");
    let mut notes = vec![PythonFileNote::Absent; files.len()];
    notes[source] = PythonFileNote::Recorded(Note {
        imports: vec![ImportNote {
            form,
            level: Level(level),
            path: DottedPath(dotted.into()),
            start: Offset::from(0),
            end: Offset::from(1),
            text: ImportSpelling(dotted.into()),
        }],
    });
    let service = super::factory::new(QuietKit);
    let linked = service.linked(&files, &notes, packages);
    let [decision] = linked.outcomes.as_slice() else {
        panic!("expected one decision for the single import");
    };
    match *decision {
        ImportOutcome::File(id) => Value::File(u32::from(id)),
        ImportOutcome::Namespace => Value::Namespace,
        ImportOutcome::Outside => Value::Outside,
        ImportOutcome::Unresolved => Value::Unresolved,
    }
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));

    // Only the file with a decoded note counts as analyzed, even when it has no imports.
    let files = [
        FilePath::from("missing.py".to_owned()),
        FilePath::from("empty.py".to_owned()),
    ];
    let resolver = super::factory::new(QuietKit);
    let found = resolver.linked(
        &files,
        &[
            PythonFileNote::Absent,
            PythonFileNote::Recorded(Note::default()),
        ],
        PackageSet::default(),
    );
    assert_eq!(found.analyzed, [FileId::from(1_u32)]);
    assert_eq!(found.dependencies, []);
    assert_eq!(found.unresolved, []);
}

/// Keep alias spans and report only missing imports that belong to this project.
fn check(service: &impl LinksServicePort) {
    let files = ["app.py", "lib.py"].map(|path| FilePath::from(path.to_owned()));
    let notes = [
        PythonFileNote::Recorded(Note {
            imports: vec![
                ImportNote {
                    form: ImportForm::Module,
                    level: Level(0),
                    path: DottedPath("lib".into()),
                    start: Offset::from(7),
                    end: Offset::from(15),
                    text: ImportSpelling("lib as x".into()),
                },
                ImportNote {
                    form: ImportForm::Module,
                    level: Level(0),
                    path: DottedPath("lib.gone".into()),
                    start: Offset::from(23),
                    end: Offset::from(31),
                    text: ImportSpelling("lib.gone".into()),
                },
            ],
        }),
        PythonFileNote::Absent,
    ];
    let expected = Linked {
        outcomes: vec![
            ImportOutcome::File(FileId::from(1)),
            ImportOutcome::Unresolved,
        ],
        analyzed: vec![FileId::from(0)],
        dependencies: vec![Link {
            source: FileId::from(0),
            target: FileId::from(1),
            start: Offset::from(7),
            end: Offset::from(15),
            written: ImportSpelling("lib as x".into()),
        }],
        unresolved: vec![UnlinkedImport {
            file: FileId::from(0),
            written: WrittenImport("lib.gone".into()),
        }],
        ..Linked::default()
    };
    assert_eq!(
        service.linked(&files, &notes, PackageSet::default()),
        expected
    );
}
