//! Checks ordinary and custom registration, then verifies vocabulary and token words
//! in a numbered walk over Go source and `go.mod` files.

use super::contract::QuietKit;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    ByteSlice, FieldRequest, FileId, Instruments, LanguageBuild, LanguageName, LanguageNaming,
    LanguageRegistration, NoteRequest, NumberedWalk, ProjectEngine, SourcePath, Symbols,
    VisitRequest, WalkEngine as _, WalkFactoryServicePort, WalkRequest, WordRequest,
};

/// Minimal `LanguageRegistration` capturing the concrete registered walk name and kind count.
struct CaptureRegistration<T> {
    /// File storage selected for this provider.
    trees: T,
}

/// Inputs held until the provider commits its registration.
type RegistrationInputs<'a, W, P, T> = (
    &'a mut CaptureRegistration<T>,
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

impl<I: Instruments, T: ryo_language::FileTrees> LanguageRegistration<I>
    for CaptureRegistration<T>
{
    type Trees = T;
    fn trees(&self) -> &T {
        &self.trees
    }
    type Table = ryo_language::SymbolTableService;
    fn symbol_table(&self) -> Self::Table {
        ryo_language::SymbolTableService
    }
    type Registered = (LanguageName, usize);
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
    type Registered = (LanguageName, usize);

    fn register(self) -> Self::Registered {
        let (_registrar, name, _build, walk, _project) = self.0;
        (name, usize::from(walk.kind_count()))
    }
}

/// Runs the numbered visit integration check.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    let mut registrar = CaptureRegistration {
        trees: ryo_language::testing::trees::factory::new(QuietKit),
    };
    let dependencies = || ryo_language::ProjectDependencies {
        files: ryo_language::factory::new(QuietKit).files(),
        context: ryo_language::factory::new(QuietKit).context(),
    };
    let dictionaries = ryo_language::testing::dictionaries::factory::new(QuietKit);
    let words = dictionaries.clone();
    let lookup = ryo_language::FileTrees::lookup(&registrar.trees).clone();
    let selected = ryo_language::factory::new(ryo_language::WalkSelection {
        instruments: QuietKit,
        project: dependencies,
        worker: move |observer: QuietKit| ryo_language::TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_language::CellsService,
            source: ryo_language::SourceTextService::owned(observer),
            diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
            relations: ryo_language::TermsService,
        },
    })
    .registration();
    let (reg_name, reg_kinds) =
        ryo_go::factory::new(QuietKit, selected, dictionaries, &mut registrar)
            .map_err(|err| format!("ryo_go::factory::new failed: {err}"))?;
    assert_eq!(
        reg_name.as_ref(),
        "go",
        "registered language name must be go"
    );
    assert!(reg_kinds > 0, "registered kind count must be positive");

    let language = super::contract::provider(QuietKit)
        .map_err(|err| format!("ryo_go::factory::new failed: {err}"))?;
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
    assert!(
        !vocab.fields.0.is_empty(),
        "field vocabulary must not be empty"
    );
    assert!(
        walk.named_declarations().is_empty(),
        "go declares no language-specific named relations"
    );

    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let samples: [(&str, &[u8]); 2] = [
        ("cmd/app/main.go", b"package main\nfunc main() {}\n"),
        (
            "go.mod",
            b"module example.com/app\n\nrequire example.com/lib v1.0.0\n",
        ),
    ];
    for (idx, (path, source)) in samples.iter().enumerate() {
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(*path),
                file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                source: ByteSlice::from(*source),
                fields: FieldRequest::Wanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Wanted,
        };
        let mut lent = 0_usize;
        reader
            .visit(visit, &mut symbols, &mut |file, _syms| {
                lent += 1;
                let count = usize::from(ryo_language::FileSummary::from(file.tree).elements);
                assert!(
                    count > 0,
                    "numbered file tree must hold elements for {path}"
                );
                assert_eq!(
                    file.words.len(),
                    count,
                    "numbered words slice must align with FileColumns element_count for {path}"
                );
            })
            .map_err(|err| format!("numbered visit failed for {path}: {err:?}"))?;
        assert_eq!(lent, 1, "the visit lends {path} once");
    }
    Ok(())
}
