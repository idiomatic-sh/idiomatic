//! Project namespace membership controls independent of successful dependency resolution.
use super::super::super::interface::{
    NamespaceQueriesServicePort as _, ProjectNamespaceServicePort,
};
use super::fixtures;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::fact_notes::types::{
    DottedPath, ImportForm, ImportNote, ImportSpelling, Level, Note,
};
use crate::domain::project_namespace::types::{
    EntryKind, EntryPresence, EntryShape, MembershipState, NamespaceMembership,
    NamespaceMemberships,
};
use crate::fixtures::contract::QuietKit;
use ryo_language::FileId;
use ryo_language::Offset;
use ryo_language::author::types::FilePath;
use std::collections::BTreeSet;

/// Which scenario a row runs.
#[derive(Clone, Copy, Debug)]
enum Given {
    /// The `imported_root_membership_requires_complete_scope_or_positive_observation` scenario.
    ImportedRootMembershipRequiresCompleteScopeOrPositiveObservation,
    /// The `namespace_directory_and_missing_child_have_distinct_memberships` scenario.
    NamespaceDirectoryAndMissingChildHaveDistinctMemberships,
    /// The `namespace_root_stays_present_while_dotted_children_are_observed_separately` scenario.
    NamespaceRootStaysPresentWhileDottedChildrenAreObservedSeparately,
    /// The `module_file_and_directory_collision_preserves_both_observed_prefixes` scenario.
    ModuleFileAndDirectoryCollisionPreservesBothObservedPrefixes,
    /// The `dotted_child_add_delete_type_change_and_partial_observation_change_its_kind` scenario.
    DottedChildAddDeleteTypeChangeAndPartialObservationChangeItsKind,
    /// The `observed_package_in_another_declared_root_remains_a_real_project_entry` scenario.
    ObservedPackageInAnotherDeclaredRootRemainsARealProjectEntry,
    /// The `missing_or_conflicting_entry_cannot_prove_absence` scenario.
    MissingOrConflictingEntryCannotProveAbsence,
    /// The `positive_entries_keep_uncertainty_from_an_unobserved_search_root` scenario.
    PositiveEntriesKeepUncertaintyFromAnUnobservedSearchRoot,
    /// The `absent_parent_skips_child_probes` REQ-LANGUAGES-8 scenario.
    AbsentParentSkipsChildProbes,
    /// `Absent` in root A + `Present` in root B preserves membership while skipping root A probes.
    AbsentInOneRootPreservesPresentInAnotherRoot,
    /// `candidates()` prunes child probes under `Absent` parents with skip-on == skip-off parity.
    CandidatesPrunesChildProbesUnderAbsentParent,
}
/// What a row is given.
type Input = Given;
/// What the scenario observed, each check in order, joined by `|`.
type Value = &'static str;
/// A scenario is never refused.
type Failure = ();

/// The rows of this group's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("imported_root_membership_requires_complete_scope_or_positive_observation"),
        word: Word::Succeeds,
        input: || Given::ImportedRootMembershipRequiresCompleteScopeOrPositiveObservation,
        expect: Expect::Value(
            "[Unknown, Unknown]|Absent|Unknown|[Present, Unknown, Present, Unknown]",
        ),
    },
    Case {
        name: CaseName("namespace_directory_and_missing_child_have_distinct_memberships"),
        word: Word::Succeeds,
        input: || Given::NamespaceDirectoryAndMissingChildHaveDistinctMemberships,
        expect: Expect::Value("10|Some(Present)|Some(Absent)"),
    },
    Case {
        name: CaseName(
            "namespace_root_stays_present_while_dotted_children_are_observed_separately",
        ),
        word: Word::Succeeds,
        input: || Given::NamespaceRootStaysPresentWhileDottedChildrenAreObservedSeparately,
        expect: Expect::Value(
            "true|true|Some(Namespace)|Some(Absent)|Some(Package)|Some(Present)|Some(Unknown)",
        ),
    },
    Case {
        name: CaseName("module_file_and_directory_collision_preserves_both_observed_prefixes"),
        word: Word::Succeeds,
        input: || Given::ModuleFileAndDirectoryCollisionPreservesBothObservedPrefixes,
        expect: Expect::Value(
            "Some(Module)|Some(Package)|Some(Unknown)|[(Module, Present), (Namespace, Present)]|2",
        ),
    },
    Case {
        name: CaseName(
            "dotted_child_add_delete_type_change_and_partial_observation_change_its_kind",
        ),
        word: Word::Succeeds,
        input: || Given::DottedChildAddDeleteTypeChangeAndPartialObservationChangeItsKind,
        expect: Expect::Value(
            "Some(Absent)|Some(Package)|Some(Namespace)|Some(Absent)|Some(Unknown)|Some(Unknown)",
        ),
    },
    Case {
        name: CaseName("observed_package_in_another_declared_root_remains_a_real_project_entry"),
        word: Word::Succeeds,
        input: || Given::ObservedPackageInAnotherDeclaredRootRemainsARealProjectEntry,
        expect: Expect::Value("Some(Package)|Some(Package)"),
    },
    Case {
        name: CaseName("missing_or_conflicting_entry_cannot_prove_absence"),
        word: Word::Succeeds,
        input: || Given::MissingOrConflictingEntryCannotProveAbsence,
        expect: Expect::Value("Unknown"),
    },
    Case {
        name: CaseName("positive_entries_keep_uncertainty_from_an_unobserved_search_root"),
        word: Word::Succeeds,
        input: || Given::PositiveEntriesKeepUncertaintyFromAnUnobservedSearchRoot,
        expect: Expect::Value(
            "[(Namespace, Present), (Unknown, Unknown)]|true|[(Module, Present), (Unknown, Unknown)]|true",
        ),
    },
    Case {
        name: CaseName("absent_parent_skips_child_probes"),
        word: Word::Succeeds,
        input: || Given::AbsentParentSkipsChildProbes,
        expect: Expect::Value("0|5|true"),
    },
    Case {
        name: CaseName("absent_in_one_root_preserves_present_in_another_root"),
        word: Word::Succeeds,
        input: || Given::AbsentInOneRootPreservesPresentInAnotherRoot,
        expect: Expect::Value("0|0|Some((Present, Package))|Some((Present, Module))"),
    },
    Case {
        name: CaseName("candidates_prunes_child_probes_under_absent_parent"),
        word: Word::Succeeds,
        input: || Given::CandidatesPrunesChildProbesUnderAbsentParent,
        expect: Expect::Value("0|true|true|true"),
    },
];

/// Runs the scenario the row names.
fn subject(given: Input) -> &'static str {
    let observed = match given {
        Given::ImportedRootMembershipRequiresCompleteScopeOrPositiveObservation => {
            fixtures::imported_root_membership_requires_complete_scope_or_positive_observation()
        }
        Given::NamespaceDirectoryAndMissingChildHaveDistinctMemberships => {
            fixtures::namespace_directory_and_missing_child_have_distinct_memberships()
        }
        Given::NamespaceRootStaysPresentWhileDottedChildrenAreObservedSeparately => {
            fixtures::namespace_root_stays_present_while_dotted_children_are_observed_separately()
        }
        Given::ModuleFileAndDirectoryCollisionPreservesBothObservedPrefixes => {
            fixtures::module_file_and_directory_collision_preserves_both_observed_prefixes()
        }
        Given::DottedChildAddDeleteTypeChangeAndPartialObservationChangeItsKind => {
            fixtures::dotted_child_add_delete_type_change_and_partial_observation_change_its_kind()
        }
        Given::ObservedPackageInAnotherDeclaredRootRemainsARealProjectEntry => {
            fixtures::observed_package_in_another_declared_root_remains_a_real_project_entry()
        }
        Given::MissingOrConflictingEntryCannotProveAbsence => {
            fixtures::missing_or_conflicting_entry_cannot_prove_absence()
        }
        Given::PositiveEntriesKeepUncertaintyFromAnUnobservedSearchRoot => {
            fixtures::positive_entries_keep_uncertainty_from_an_unobserved_search_root()
        }
        Given::AbsentParentSkipsChildProbes => fixtures::absent_parent_skips_child_probes(),
        Given::AbsentInOneRootPreservesPresentInAnotherRoot => {
            fixtures::absent_in_one_root_preserves_present_in_another_root()
        }
        Given::CandidatesPrunesChildProbesUnderAbsentParent => {
            fixtures::candidates_prunes_child_probes_under_absent_parent()
        }
    };
    Box::leak(observed.into_boxed_str())
}

#[test]
fn succeeds() {
    check(&super::super::super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Grouped and per-file imports retain file identity through candidate pruning and observation.
fn check(service: &impl ProjectNamespaceServicePort) {
    let note = Note {
        imports: vec![ImportNote {
            form: ImportForm::Module,
            level: Level(0),
            path: DottedPath("pkg".into()),
            start: Offset::from(7),
            end: Offset::from(10),
            text: ImportSpelling("pkg".into()),
        }],
    };
    let file = FileId::from(1);
    let roots = [fixtures::root(1, "pkg")];
    assert_eq!(
        service.imported_roots_of(file, &note).0,
        BTreeSet::from(roots.clone())
    );
    assert_eq!(
        service
            .imported_roots(&[
                crate::domain::fact_notes::types::PythonFileNote::Absent,
                crate::domain::fact_notes::types::PythonFileNote::Recorded(note),
            ])
            .0,
        roots
    );
    let search = [fixtures::path("src")];
    assert_eq!(
        fixtures::bound(service, |_: &FilePath, _| {
            crate::domain::project_namespace::types::ObservedPresence::Observed(
                EntryPresence::Absent,
            )
        })
        .candidates(
            crate::domain::project_namespace::types::SearchRoots::Declared(&search),
            &roots
        )
        .0,
        ["src/pkg", "src/pkg.py", "src/pkg.pyi"].map(fixtures::path)
    );
    let expected = NamespaceMemberships {
        rows: vec![NamespaceMembership {
            file,
            root: "pkg".into(),
            path: "pkg".into(),
            state: MembershipState::Present,
            kind: EntryKind::Module,
        }],
        incomplete_notes: vec![FileId::from(0)],
    };
    assert_eq!(
        fixtures::bound(service, |path: &FilePath, shape: EntryShape| {
            crate::domain::project_namespace::types::ObservedPresence::Observed(
                EntryPresence::from(shape == EntryShape::File && path.as_ref() == "src/pkg.pyi"),
            )
        })
        .memberships(
            crate::domain::project_namespace::types::SearchRoots::Declared(&search),
            &roots,
            crate::domain::project_namespace::types::IncompleteNoteFiles(vec![FileId::from(0)]),
        ),
        expected
    );
}
