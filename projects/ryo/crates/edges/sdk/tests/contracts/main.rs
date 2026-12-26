//! External contract suite proving caller-selected provider registration and SDK query execution.

use core::convert::Infallible;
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

struct ContractEngine;

impl ExecuteServicePort for ContractEngine {
    fn new_profile(&self) -> ExecutionProfile {
        ExecutionProfile::default()
    }

    fn execute(&mut self, file: FileInput<'_>) -> Result<FileHits, WalkError> {
        if <&[u8]>::from(file.source).is_empty() {
            return Err(WalkError::Rejected);
        }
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

#[test]
fn registers_individual_and_grouped_provider_connections() {
    let registry = ProviderRegistry::new()
        .with_provider(ProviderDescriptor {
            name: ProviderName(String::from("first")),
        })
        .with_connections(|| -> Result<Vec<ProviderDescriptor>, Infallible> {
            Ok(vec![
                ProviderDescriptor {
                    name: ProviderName(String::from("second")),
                },
                ProviderDescriptor {
                    name: ProviderName(String::from("third")),
                },
            ])
        });
    let registered = match registry {
        Ok(registered) => registered,
        Err(never) => match never {},
    };
    assert_eq!(registered.providers.len(), 3);

    let mut runner = registered.build_runner(ContractEngine);
    let execution = runner.run(RunRequest {
        files: vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::Off,
    });
    let report = match execution {
        Ok(report) => report,
        Err(err) => panic!("expected SDK batch run to succeed: {err}"),
    };
    assert_eq!(report.files.len(), 1);
}
