# idiomatic-sh-ryo-language

This crate defines how language providers recognize files and report syntax and project data to Ryo. The walk takes its recognition policy from a provider so each language can decide which paths to read before opening a file. The factory supplies a file classifier, a project context and a measured shape index that callers can select independently. The caller selects the registration policy that binds the checked walk to its project engine. The pending registration publishes the pair when the caller invokes `register()`. The project engine appends requested rows to a `ProjectFileRows` batch. The language port validates the observation receipt before publishing those rows for the caller to drain into its own collector.

## Usage example

```rust
use ryo_language::walk::interface::{LanguageServicePort, WalkProviderServicePort};
use ryo_language::{
    Dictionaries, Instruments, LanguageBuild, LanguageConnection, LanguageName,
    LanguageRegistration,
    NumberedWalk, OrdinaryRegistration, ProjectEngine, RegistrationServicePort, WalkFactoryServicePort,
};
use ryo_language::{
    FilesServicePort, ProjectContextServicePort, ProjectDependencies,
    ProjectInputsServicePort, Recognition, ShapesServicePort, SourcePath,
};

fn shape_index<I: Instruments>(kit: I) -> impl ShapesServicePort + Send + Sync + 'static {
    ryo_language::factory::new(kit).shapes()
}

fn project_inputs<I: Instruments>(
    kit: I,
) -> ProjectDependencies<
    impl FilesServicePort + Send + Sync + 'static,
    impl ProjectContextServicePort + Send + Sync + 'static,
> {
    ProjectDependencies {
        files: ryo_language::factory::new(kit.clone()).files(),
        context: ryo_language::factory::new(kit).context(),
    }
}

fn connect<I, W, D>(
    name: LanguageName,
    build: LanguageBuild,
    workers: W,
    dictionaries: D,
    trees: impl ryo_language::FileTrees,
    kit: I,
    project: impl ProjectEngine + 'static,
) -> Result<LanguageConnection, ryo_language::FixedNamesError>
where
    I: Instruments,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: Dictionaries<Instruments = I>,
{
    let mut registrar = OrdinaryRegistration(ryo_language::SymbolTableService, trees.clone());
    let walk = NumberedWalk::try_from((
        workers,
        dictionaries,
        || LanguageRegistration::<I>::symbol_table(&registrar),
        kit,
        trees,
    ))?;
    let pending = <OrdinaryRegistration<_, _> as LanguageRegistration<I>>::Pending::from((
        &mut registrar, name, build, walk, project,
    ));
    Ok(pending.register())
}

fn read_project(
    port: &impl ryo_language::LanguagePort,
    request: &ryo_language::ProjectToRead<'_>,
    symbols: &mut ryo_language::Symbols,
) -> Result<(ryo_language::ProjectAnswer, ryo_language::ProjectFileRows), ryo_language::LanguageError> {
    let mut rows = ryo_language::ProjectFileRows::new();
    let answer = port.project(request, symbols, &mut rows)?;
    Ok((answer, rows))
}

let mut project_symbols = ryo_language::Symbols::default();
let name = ryo_language::NameText::from("local-package");
let package = project_symbols.intern_manifest(name);
assert_eq!(project_symbols.intern_manifest(name), package);

struct SourceFiles;

impl LanguageServicePort for SourceFiles {
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if path.as_ref().ends_with(".src") {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }
}

assert_eq!(SourceFiles.recognizes(SourcePath::from("main.src")), Recognition::Reads);
assert_eq!(SourceFiles.recognizes(SourcePath::from("README.md")), Recognition::Declines);
```
