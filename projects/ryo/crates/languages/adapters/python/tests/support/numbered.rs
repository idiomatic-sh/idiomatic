//! The numbered row of the language contract: the linked provider hands out a numbered visit, and
//! a Python file read through it is lent as a numbered tree.

use ryo_language::{
    ByteSlice, FieldRequest, FileId, FilePath, FileProject, FileTree, Instruments, LanguageNaming,
    MeasurementCount, NoteRequest, ObservedEntries, ObservedEntryState, OutcomeName, PointName,
    ProjectSearchScope, RelationNeeds, SourcePath, Symbols, TreeRead as _, VisitRequest,
    WalkRequest,
};
use std::path::Path;

/// Silent `Instruments` kit for integration tests that do not inspect telemetry.
#[derive(Clone, Copy, Debug, Default)]
struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Empty project bridge for standalone file walks.
#[derive(Clone, Debug, Default)]
struct EmptyProject {
    /// Empty search scope.
    scope: ProjectSearchScope,
}

impl FileProject for EmptyProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }

    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::new(Vec::new())
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

/// Verifies a Python file is lent through a numbered visit.
pub(crate) fn run() {
    let language = ryo_python::linked(QuietKit);
    assert!(
        language.is_ok(),
        "python language should link cleanly: {:?}",
        language.err()
    );
    let Ok(language) = language else {
        return;
    };
    let mut reader = language.walk().open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let project = EmptyProject::default();
    let mut lent = 0_usize;
    let mut observed_elements = 0_usize;
    let mut observed_syntax = None;
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("a.py"),
            file: FileId::from(7_u32),
            source: ByteSlice::from(&b"x = 1\n"[..]),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Unwanted,
        },
        needs: RelationNeeds(&[]),
        named: &[],
        project: &project,
    };
    let outcome = reader.visit(request, &mut tree, &mut symbols, &mut |file, _symbols| {
        lent = lent.saturating_add(1_usize);
        observed_elements = usize::from(file.tree.element_count());
        observed_syntax = Some(file.completeness.syntax);
    });
    assert!(
        outcome.is_ok(),
        "a Python file is lent numbered: {outcome:?}"
    );
    assert_eq!(lent, 1_usize, "the visit lends the file once");
    assert!(
        observed_elements >= 5_usize,
        "numbered tree for `x = 1\\n` must contain module, statement, target, value, and tokens (got {observed_elements})"
    );
    assert_eq!(
        observed_syntax,
        Some(ryo_language::SyntaxCompleteness::Complete),
        "clean Python file should have Complete syntax completeness"
    );
}
