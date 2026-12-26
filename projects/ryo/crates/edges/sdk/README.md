# idiomatic-sh-ryo-sdk

Public Rust SDK composing caller-selected language provider registrations and zero-copy batch structural query execution over `ryo_query` and `ryo_engine`.

## Usage example

```rust
use ryo::query::{
    BatchBytes, BatchPath, ProfileRecording, ProviderDescriptor, ProviderName, ProviderRegistry,
    RunEntryServicePort as _, RunRequest, SourceFile,
};
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_engine::execute::types::{FileHits, FileInput};
use ryo_language::connection::errors::WalkError;
use ryo_language::{KindBits, Offset};
use ryo_operators::direct_match::schema::{
    DirectHit, ExecutionProfile, NodeIdentity, RuleOrdinal,
};

struct DemoEngine;

impl ExecuteServicePort for DemoEngine {
    fn new_profile(&self) -> ExecutionProfile {
        ExecutionProfile::default()
    }

    fn execute(&mut self, _file: FileInput<'_>) -> Result<FileHits, WalkError> {
        Ok(FileHits {
            hits: vec![DirectHit {
                rule: RuleOrdinal(0),
                id: NodeIdentity {
                    start: Offset::from(0_u32),
                    end: Offset::from(4_u32),
                    kind: KindBits::from(1_u16),
                },
                start: Offset::from(0_u32),
                end: Offset::from(4_u32),
            }],
        })
    }

    fn execute_profiled(
        &mut self,
        file: FileInput<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileHits, WalkError> {
        profile.files_seen.0 += 1;
        self.execute(file)
    }
}

let registry = ProviderRegistry::new().with_provider(ProviderDescriptor {
    name: ProviderName(String::from("sample")),
});
assert_eq!(registry.providers.len(), 1);

let mut runner = registry.build_runner(DemoEngine);
let report = runner
    .run(RunRequest {
        files: vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::Off,
    })
    .expect("valid batch executes through SDK query runner");
assert_eq!(report.files.len(), 1);
```
