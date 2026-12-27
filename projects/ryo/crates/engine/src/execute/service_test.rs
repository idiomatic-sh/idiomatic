//! Unit tests for the canonical execution engine service.

use super::interface::ExecuteServicePort;
use super::types::{FileHits, FileInput};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{ByteSpan, KindBits, NameText, Offset, SyntaxAcceptance};
use ryo_operators::compare::schema::{ExtractProgram, ExtractedRow};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{
    DirectHit, DirectProgram, ExecutionProfile, ExtractPlan, FileContext, FileExecutionOutcome,
    NodeIdentity, ProfileSink, RuleOrdinal,
};
use ryo_operators::direct_walk::schema::WalkAction;
use std::thread;

/// Deterministic direct-match double returning one hit for non-empty source and rejecting empty source.
struct StubDirectMatch {
    /// Fixed hit emitted for every non-empty file.
    hit: DirectHit,
}

impl DirectMatchServicePort for StubDirectMatch {
    fn enter_directory(
        &self,
        _program: &DirectProgram,
        _directory: NameText<'_>,
    ) -> Result<WalkAction, WalkError> {
        Ok(WalkAction::Descend)
    }

    fn execute(
        &mut self,
        _program: &DirectProgram,
        _file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        if <&[u8]>::from(source).is_empty() {
            return Err(WalkError::Rejected);
        }
        Ok(vec![self.hit])
    }

    fn execute_profiled(
        &mut self,
        _program: &DirectProgram,
        _file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<Vec<DirectHit>, WalkError> {
        profile.files_seen.0 += 1;
        if <&[u8]>::from(source).is_empty() {
            return Err(WalkError::Rejected);
        }
        Ok(vec![self.hit])
    }

    fn execute_diagnosed(
        &mut self,
        _program: &DirectProgram,
        _file: FileContext<'_>,
        source: ByteSlice<'_>,
        _diagnostics: &mut Vec<ByteSpan>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        if <&[u8]>::from(source).is_empty() {
            return Err(WalkError::Rejected);
        }
        Ok(vec![self.hit])
    }

    fn extract_rows(
        &mut self,
        _program: &ExtractProgram,
        _file: FileContext<'_>,
        source: ByteSlice<'_>,
        _out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError> {
        if <&[u8]>::from(source).is_empty() {
            return Err(WalkError::Rejected);
        }
        Ok(())
    }

    fn execute_and_extract(
        &mut self,
        _program: &DirectProgram,
        _extract: ExtractPlan<'_>,
        _file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: ProfileSink<'_>,
        _rows_out: &mut Vec<ExtractedRow>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        if let ProfileSink::Profiled(prof) = profile {
            prof.files_seen.0 += 1;
        }
        if <&[u8]>::from(source).is_empty() {
            return Ok(FileExecutionOutcome {
                acceptance: SyntaxAcceptance::Rejected,
                hits: Vec::new(),
                diagnostics: vec![ByteSpan {
                    start: Offset::from(0_u32),
                    end: Offset::from(0_u32),
                }],
            });
        }
        Ok(FileExecutionOutcome {
            acceptance: SyntaxAcceptance::Accepted,
            hits: vec![self.hit],
            diagnostics: Vec::new(),
        })
    }
}

/// Build an empty compiled extraction program for stub execution checks.
fn empty_extract_program() -> ExtractProgram {
    ExtractProgram::empty(empty_program())
}

/// Build an empty compiled program for stub execution checks.
fn empty_program() -> DirectProgram {
    let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
    };
    match compiler.compile_with_capabilities(&[], caps, &[]) {
        Ok(program) => program,
        Err(err) => panic!("empty pack failed to compile: {err}"),
    }
}

/// Build the sample hit returned by `StubDirectMatch`.
fn sample_hit() -> DirectHit {
    DirectHit {
        rule: RuleOrdinal(0),
        id: NodeIdentity {
            start: Offset::from(0_u32),
            end: Offset::from(4_u32),
            kind: KindBits::from(1_u16),
        },
        start: Offset::from(0_u32),
        end: Offset::from(4_u32),
    }
}

/// Verify both quiet and profiled execution through the public contract.
fn check(service: &mut impl ExecuteServicePort) {
    let sample = FileInput {
        path: NameText::from("sample.txt"),
        source: ByteSlice::from(b"body".as_slice()),
    };
    let expected = FileHits {
        hits: vec![sample_hit()],
    };
    assert_eq!(service.execute(sample), Ok(expected.clone()));

    let mut profile = service.new_profile();
    assert_eq!(service.execute_profiled(sample, &mut profile), Ok(expected));
    assert_eq!(profile.files_seen.0, 1);

    let empty = FileInput {
        path: NameText::from("empty.txt"),
        source: ByteSlice::from(b"".as_slice()),
    };
    assert_eq!(service.execute(empty), Err(WalkError::Rejected));

    let extract_prog = empty_extract_program();
    let mut rows = Vec::new();
    assert_eq!(
        service.extract_rows(&extract_prog, sample, &mut rows),
        Ok(())
    );
    assert_eq!(
        service.extract_rows(&extract_prog, empty, &mut rows),
        Err(WalkError::Rejected)
    );

    let mut single_profile = service.new_profile();
    let single_outcome = service
        .execute_and_extract(
            ExtractPlan::Extract(&extract_prog),
            sample,
            ProfileSink::Profiled(&mut single_profile),
            &mut rows,
        )
        .expect("single-session execution succeeds");
    assert_eq!(single_outcome.acceptance, SyntaxAcceptance::Accepted);
    assert_eq!(single_outcome.hits, vec![sample_hit()]);
    assert_eq!(single_outcome.diagnostics.len(), 0);
    assert_eq!(single_profile.files_seen.0, 1);

    let rejected_outcome = service
        .execute_and_extract(
            ExtractPlan::Extract(&extract_prog),
            empty,
            ProfileSink::Quiet,
            &mut rows,
        )
        .expect("rejected file returns structured outcome");
    assert_eq!(rejected_outcome.acceptance, SyntaxAcceptance::Rejected);
    assert_eq!(rejected_outcome.diagnostics.len(), 1);
}

#[test]
fn executes_quiet_and_profiled_files_through_contract() {
    let mut service =
        crate::factory::new(empty_program(), StubDirectMatch { hit: sample_hit() }, Off);
    check(&mut service);
}

#[test]
fn records_engine_measurement_points() {
    let recorder = Recorder::default();
    let mut service = super::factory::new(
        empty_program(),
        StubDirectMatch { hit: sample_hit() },
        recorder.clone(),
    );
    check(&mut service);

    let snapshot = match recorder.snapshot() {
        Ok(snapshot) => snapshot,
        Err(err) => panic!("recorder snapshot failed: {err:?}"),
    };
    let points = &snapshot.threads[&thread::current().id()].points;
    assert_eq!(points["engine.execute"].calls, 2);
    assert_eq!(points["engine.execute_profiled"].calls, 1);
    assert_eq!(points["engine.extract_rows"].calls, 2);
    assert_eq!(points["engine.execute_and_extract"].calls, 2);
}
