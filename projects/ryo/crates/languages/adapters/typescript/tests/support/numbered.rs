//! Numbered-visit integration checks for `idiomatic-sh-ryo-typescript`.

use super::contract::QuietKit;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::connection::concepts::manifest::interface::ProjectEngine;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    ByteSlice, FieldRequest, FileId, Instruments, LanguageBuild, LanguageName, LanguageNaming,
    LanguageRegistration, NoteRequest, NumberedWalk, ProjectUse, SourcePath, Symbols, VisitRequest,
    WalkEngine as _, WalkFactoryServicePort, WalkRequest, WordRequest,
};

/// Captures registrations handed to `ryo_typescript::factory::new`.
struct RecordingRegistrar<T> {
    /// File storage selected for this provider.
    trees: T,
    /// Registered language names.
    names: Vec<LanguageName>,
    /// Project usage modes observed on registered walks.
    uses: Vec<ProjectUse>,
}

/// Inputs held until the provider commits its registration.
type RegistrationInputs<'a, W, P, T> = (
    &'a mut RecordingRegistrar<T>,
    LanguageName,
    LanguageBuild,
    W,
    P,
);

/// Retain the concrete walk and project together with the test registrar.
struct PendingRegistration<'a, W, P, T>(RegistrationInputs<'a, W, P, T>);

impl<'a, W, P, T> From<RegistrationInputs<'a, W, P, T>> for PendingRegistration<'a, W, P, T> {
    fn from(inputs: RegistrationInputs<'a, W, P, T>) -> Self {
        Self(inputs)
    }
}

impl<I: Instruments, T: ryo_language::FileTrees> LanguageRegistration<I> for RecordingRegistrar<T> {
    type Trees = T;
    fn trees(&self) -> &T {
        &self.trees
    }
    type Table = ryo_language::SymbolTableService;
    fn symbol_table(&self) -> Self::Table {
        ryo_language::SymbolTableService
    }
    type Registered = LanguageName;
    type Pending<'a, F, P, D>
        = PendingRegistration<'a, NumberedWalk<F, I, D, ryo_language::SymbolTableService, T>, P, T>
    where
        Self: 'a,
        F: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
        D: ryo_language::Dictionaries<Instruments = I>,
        P: ProjectEngine + 'static;
}

impl<I: Instruments, F, P, D, T: ryo_language::FileTrees> ryo_language::RegistrationServicePort
    for PendingRegistration<'_, NumberedWalk<F, I, D, ryo_language::SymbolTableService, T>, P, T>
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
        .visit(visit, &mut symbols, &mut |file, _syms| {
            lent = lent.saturating_add(1);
            element_count = usize::from(ryo_language::FileSummary::from(file.tree).elements);
        })
        .map_err(|err| format!("numbered visit of main.ts failed: {err:?}"))?;
    assert_eq!(lent, 1, "the visit must lend the TypeScript file once");
    assert!(
        element_count > 0,
        "numbered TypeScript tree must contain elements"
    );

    let mut registrar = RecordingRegistrar {
        trees: ryo_language::testing::trees::factory::new(QuietKit),
        names: Vec::new(),
        uses: Vec::new(),
    };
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
