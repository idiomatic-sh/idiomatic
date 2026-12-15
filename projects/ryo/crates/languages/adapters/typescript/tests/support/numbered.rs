//! Numbered-visit integration checks for `idiomatic-sh-ryo-typescript`.

use super::contract::QuietKit;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::connection::concepts::manifest::interface::ProjectEngine;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    ByteSlice, FieldRequest, FileId, Instruments, LanguageBuild, LanguageName, LanguageNaming,
    LanguageRegistration, NoteRequest, NumberedWalk, ProjectUse, SourcePath, Symbols,
    TreeRead as _, VisitRequest, WalkEngine as _, WalkFactoryServicePort, WalkRequest, WordRequest,
};

/// Captures registrations handed to `ryo_typescript::factory::new`.
#[derive(Default)]
struct RecordingRegistrar {
    /// Registered language names.
    names: Vec<LanguageName>,
    /// Project usage modes observed on registered walks.
    uses: Vec<ProjectUse>,
}

/// Inputs held until the provider commits its registration.
type RegistrationInputs<'a, W, P> = (
    &'a mut RecordingRegistrar,
    LanguageName,
    LanguageBuild,
    W,
    P,
);

/// Retain the concrete walk and project together with the test registrar.
struct PendingRegistration<'a, W, P>(RegistrationInputs<'a, W, P>);

impl<'a, W, P> From<RegistrationInputs<'a, W, P>> for PendingRegistration<'a, W, P> {
    fn from(inputs: RegistrationInputs<'a, W, P>) -> Self {
        Self(inputs)
    }
}

impl<I: Instruments> LanguageRegistration<I> for RecordingRegistrar {
    type Table = ryo_language::SymbolTableService;
    fn symbol_table(&self) -> Self::Table {
        ryo_language::SymbolTableService
    }
    type Registered = LanguageName;
    type Pending<'a, F, P, D>
        = PendingRegistration<'a, NumberedWalk<F, I, D, ryo_language::SymbolTableService>, P>
    where
        Self: 'a,
        F: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
        D: ryo_language::Dictionaries<Instruments = I>,
        P: ProjectEngine + 'static;
}

impl<I: Instruments, F, P, D> ryo_language::RegistrationServicePort
    for PendingRegistration<'_, NumberedWalk<F, I, D, ryo_language::SymbolTableService>, P>
where
    F: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: ryo_language::Dictionaries<Instruments = I>,
    P: ProjectEngine + 'static,
{
    type Registered = LanguageName;

    fn register(self) -> Self::Registered {
        let (registrar, name, _build, walk, _project) = self.0;
        registrar.names.push(name.clone());
        registrar.uses.push(walk.uses_project());
        name
    }
}

/// Runs the numbered visit and registration integration checks.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    let language = super::contract::provider(QuietKit)
        .map_err(|err| format!("ryo_typescript::factory::new failed: {err}"))?;
    let mut reader = language.walk().open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut symbols = Symbols::default();
    let mut lent = 0_usize;
    let mut element_count = 0_usize;
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("main.ts"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(&b"export const a: number = 1;\n"[..]),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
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
    let registered = ryo_typescript::factory::new(
        QuietKit,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(QuietKit).files(),
            context: ryo_language::factory::new(QuietKit).context(),
        },
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        &mut registrar,
    )
    .map_err(|err| format!("ryo_typescript::factory::new failed: {err}"))?;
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
