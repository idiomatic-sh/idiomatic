# idiomatic-sh-ryo-language

This crate defines how language providers recognize files and report syntax and project data to Ryo. The walk takes its recognition policy from a provider so each language can decide which paths to read before opening a file. The registration factory binds the checked walk to its project engine. The caller chooses how to register that pair.

## Usage example

```rust
use ryo_language::walk::interface::{LanguageServicePort, WalkProviderServicePort};
use ryo_language::{
    Dictionaries, Instruments, LanguageBuild, LanguageConnection, LanguageName,
    NumberedWalk, OrdinaryRegistration, ProjectEngine, RegistrationServicePort, WalkFactoryServicePort,
};
use ryo_language::{Recognition, SourcePath};

fn connect<I, W, D>(
    name: LanguageName,
    build: LanguageBuild,
    workers: W,
    dictionaries: D,
    kit: I,
    project: impl ProjectEngine + 'static,
) -> Result<LanguageConnection<I>, ryo_language::FixedNamesError>
where
    I: Instruments,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: Dictionaries<Instruments = I>,
{
    let mut registrar = OrdinaryRegistration(ryo_language::SymbolTableService);
    let walk = NumberedWalk::new(workers, dictionaries, &registrar, kit)?;
    Ok(ryo_language::factory::new(&mut registrar, name, build, walk, project).register())
}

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
