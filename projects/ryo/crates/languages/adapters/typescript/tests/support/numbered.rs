//! Numbered-visit integration checks for `idiomatic-sh-ryo-typescript`.

use super::contract::{EmptyProject, QuietKit};
use ryo_language::connection::concepts::manifest::interface::ProjectEngine;
use ryo_language::walk::interface::WalkUseCase;
use ryo_language::{
    ByteSlice, FieldRequest, FileId, FileTree, Instruments, LanguageBuild, LanguageName,
    LanguageNaming, LanguageRegistration, NoteRequest, NumberedWalk, ProjectUse, RelationNeeds,
    SourcePath, Symbols, TreeRead as _, VisitRequest, WalkEngine as _, WalkRequest,
};

/// Captures registrations handed to `ryo_typescript::register`.
#[derive(Default)]
struct RecordingRegistrar {
    /// Registered language names.
    names: Vec<LanguageName>,
    /// Project usage modes observed on registered walks.
    uses: Vec<ProjectUse>,
}

impl LanguageRegistration for RecordingRegistrar {
    type Registered = LanguageName;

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
        self.names.push(name.clone());
        self.uses.push(walk.uses_project());
        name
    }
}

/// Runs the numbered visit and registration integration checks.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    let language = ryo_typescript::linked(QuietKit)
        .map_err(|err| format!("ryo_typescript::linked failed: {err}"))?;
    let mut reader = language.walk().open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let project = EmptyProject::default();
    let mut lent = 0_usize;
    let mut element_count = 0_usize;
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("main.ts"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(&b"export const a: number = 1;\n"[..]),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Wanted,
        },
        needs: RelationNeeds(&[]),
        named: &[],
        project: &project,
    };
    reader
        .visit(visit, &mut tree, &mut symbols, &mut |file, _syms| {
            lent = lent.saturating_add(1);
            element_count = usize::from(file.tree.element_count());
        })
        .map_err(|err| format!("numbered visit of main.ts failed: {err:?}"))?;
    assert_eq!(lent, 1, "the visit must lend the TypeScript file once");
    assert!(
        element_count > 0,
        "numbered TypeScript tree must contain elements"
    );

    let mut registrar = RecordingRegistrar::default();
    let registered = ryo_typescript::register(QuietKit, &mut registrar)
        .map_err(|err| format!("ryo_typescript::register failed: {err}"))?;
    assert_eq!(
        registrar.names,
        vec![registered],
        "register must record the registered language name"
    );
    assert_eq!(
        registrar.uses,
        vec![ProjectUse::Ignores],
        "typescript walk must declare ProjectUse::Ignores"
    );
    Ok(())
}
