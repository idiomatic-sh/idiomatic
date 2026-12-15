//! Checks ordinary and custom registration, then verifies vocabulary and token words
//! in a numbered walk over a Rust file.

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
            source: (),
            diagnostics: (),
            relations: ryo_language::ExpansionRoles {
                elements: ryo_language::ElementReadsService,
                decoded: ryo_language::DecodedService,
                symbols: ryo_language::SymbolTableService,
                names: ryo_language::NamesService,
                builders: ryo_language::BuildersService,
                expansion_marks: ryo_language::ExpansionMarksService,
                shapes: ryo_language::ShapesService,
                index: ryo_language::factory::new(observer).shapes(),
            },
        },
    })
    .registration();
    let (reg_name, reg_kinds) =
        ryo_rust::factory::new(QuietKit, selected, dictionaries, &mut registrar)
            .map_err(|err| format!("ryo_rust::factory::new failed: {err}"))?;
    assert_eq!(
        reg_name.as_ref(),
        "rust",
        "registered language name must be rust"
    );
    assert!(reg_kinds > 0, "registered kind count must be positive");

    let language = super::contract::provider(QuietKit)
        .map_err(|err| format!("ryo_rust::factory::new failed: {err}"))?;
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
    assert_eq!(
        walk.named_declarations().len(),
        1,
        "rust declares exactly one named relation"
    );

    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let source = b"fn main() { println!(\"{}\", 1); }\n";
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("src/main.rs"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_slice()),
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
            assert!(count > 0, "numbered file tree must hold elements");
            assert_eq!(
                file.words.len(),
                count,
                "numbered words slice must align with FileColumns element_count"
            );
        })
        .map_err(|err| format!("numbered visit failed: {err:?}"))?;
    assert_eq!(lent, 1, "the visit lends the file once");
    Ok(())
}
