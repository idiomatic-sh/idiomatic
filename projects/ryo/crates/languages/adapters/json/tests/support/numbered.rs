//! Numbered walk integration check: verifies `ryo_json::linked` and `ryo_json::register` both
//! produce a valid numbered walk over a JSON file, with populated vocabulary and token words.

use super::contract::{EmptyProject, QuietKit};
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    ByteSlice, FieldRequest, FileId, FileTree, Instruments, LanguageBuild, LanguageName,
    LanguageNaming, LanguageRegistration, NoteRequest, NumberedWalk, ProjectEngine, Relation,
    RelationNeeds, SourcePath, Symbols, TreeRead as _, VisitRequest, WalkEngine as _, WalkRequest,
};

/// Minimal `LanguageRegistration` capturing the concrete registered walk name and kind count.
struct CaptureRegistration;

impl LanguageRegistration for CaptureRegistration {
    type Registered = (LanguageName, usize);

    fn register<W, I, P>(
        &mut self,
        name: LanguageName,
        _build: LanguageBuild,
        walk: NumberedWalk<W, I>,
        _project: P,
    ) -> Self::Registered
    where
        W: WalkUseCase,
        I: Instruments,
        P: ProjectEngine + 'static,
    {
        (name, usize::from(walk.kind_count()))
    }
}

/// Runs the numbered visit integration check.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    let mut registrar = CaptureRegistration;
    let (reg_name, reg_kinds) = ryo_json::register(QuietKit, &mut registrar)
        .map_err(|err| format!("ryo_json::register failed: {err}"))?;
    assert_eq!(
        reg_name.as_ref(),
        "json",
        "registered language name must be json"
    );
    assert_eq!(reg_kinds, 19, "JSON kind count must be 19");

    let language =
        ryo_json::linked(QuietKit).map_err(|err| format!("ryo_json::linked failed: {err}"))?;
    let walk = language.walk();
    assert_eq!(
        usize::from(walk.kind_count()),
        reg_kinds,
        "linked kind count must match registered kind count"
    );
    let vocab = walk.vocabulary();
    assert_eq!(
        vocab.kinds.0.len(),
        reg_kinds,
        "vocabulary kind names must match kind_count"
    );
    assert_eq!(
        vocab.fields.0.len(),
        3,
        "JSON field vocabulary must contain 3 roles (none, name, value)"
    );
    assert!(
        walk.named_declarations().is_empty(),
        "json declares no named relations"
    );

    let mut reader = walk.open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let project = EmptyProject::default();
    let source = b"{\"name\": \"ryo\", \"items\": [1, true, null]}\n";
    let needs = [Relation::Entry, Relation::SyntaxTree];
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("package.json"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_slice()),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Wanted,
        },
        needs: RelationNeeds(&needs),
        named: &[],
        project: &project,
    };
    let mut lent = 0_usize;
    reader
        .visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
            lent += 1;
            let count = usize::from(file.tree.element_count());
            assert!(count > 0, "numbered file tree must hold elements");
            assert_eq!(
                file.words.len(),
                count,
                "numbered words slice must align with FileTree element_count"
            );
        })
        .map_err(|err| format!("numbered visit failed: {err:?}"))?;
    assert_eq!(lent, 1, "the visit lends the file once");
    Ok(())
}
