# idiomatic-sh-ryo-query

Executes compiled structural RyoQL packs across batches of source files through an injected zero-copy execution engine, supporting both quiet and profiled batch runs.

## Usage example

```rust
use instrumentation::Off;
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_engine::execute::types::{FileHits, FileInput};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource, SyntaxPropertyMask,
};
use ryo_language::SyntaxAcceptance;
use ryo_operators::compare::schema::{ExtractProgram, ExtractedRow};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::schema::{
    ExecutionProfile, ExtractPlan, FileExecutionOutcome, ProfileSink,
};
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::types::{
    BatchBytes, BatchPath, ProfileRecording, QueryRequest, RecordedProfile, SourceFile,
};

struct EmptyEngine;

impl ExecuteServicePort for EmptyEngine {
    fn new_profile(&self) -> ExecutionProfile {
        let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
        let caps = ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::ALL,
            token_properties: SyntaxPropertyMask::ALL,
            static_name_raw_bytes: RawNameNormalization::Normalized,
            string_decoded_source: StringDecodedSource::LocalSpan,
            multi_valued_fields: MultiValuedFields::EMPTY,
        };
        let program = compiler
            .compile_with_capabilities(&[], caps, &[])
            .expect("empty pack compiles");
        ExecutionProfile::from(&program)
    }

    fn execute(&mut self, _file: FileInput<'_>) -> Result<FileHits, WalkError> {
        Ok(FileHits { hits: Vec::new() })
    }

    fn execute_profiled(
        &mut self,
        _file: FileInput<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileHits, WalkError> {
        profile.files_seen.0 += 1;
        Ok(FileHits { hits: Vec::new() })
    }

    fn extract_rows(
        &mut self,
        _extract: &ExtractProgram,
        _file: FileInput<'_>,
        _out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError> {
        Ok(())
    }

    fn execute_and_extract(
        &mut self,
        _extract: ExtractPlan<'_>,
        _file: FileInput<'_>,
        profile: ProfileSink<'_>,
        _rows_out: &mut Vec<ExtractedRow>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        if let ProfileSink::Profiled(prof) = profile {
            prof.files_seen.0 += 1;
        }
        Ok(FileExecutionOutcome {
            acceptance: SyntaxAcceptance::Accepted,
            hits: Vec::new(),
            diagnostics: Vec::new(),
        })
    }
}

let mut workflow = ryo_query::factory::new(EmptyEngine, Off);
let report = workflow
    .query(QueryRequest {
        files: vec![SourceFile {
            path: BatchPath(String::from("sample.txt")),
            source: BatchBytes(b"body".to_vec()),
        }],
        recording: ProfileRecording::Off,
    })
    .expect("batch query succeeds");
assert!(report.files.is_empty());
assert_eq!(report.profile, RecordedProfile::Off);
```
