//! Unit tests for the canonical execution engine service.

use super::interface::ExecuteServicePort;
use super::types::FileInput;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::{
    BindingRootSupport, BindingTargetSource, ByteSpan, DirectiveSupport, EscapeIntroducers,
    KindBits, MultiValuedFields, NameText, Offset, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxAcceptance, SyntaxPropertyMask,
};
use ryo_operators::compare::schema::{ExtractProgram, ExtractedRowList};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::interface::{
    DirectHitSinkServicePort, DirectMatchServicePort, DirectMatchStreamServicePort,
};
use ryo_operators::direct_match::schema::{
    DirectHit, DirectProgram, ExecutionProfile, FileContext, FileExecutionOutcome, NodeIdentity,
    RuleOrdinal,
};
use ryo_operators::direct_match::types::{
    DirectExtractPlan, DirectMatchStreamBind, ProfiledStreamExecutionRequest,
    StreamExecutionRequest,
};
use ryo_operators::direct_walk::schema::WalkAction;
use std::thread;

/// Deterministic direct-match double returning one hit for non-empty source and rejecting empty source.
struct StubDirectMatch {
    /// Fixed hit emitted for every non-empty file.
    hit: DirectHit,
}

/// Streaming session double for `StubDirectMatch`.
struct StubStreamSession<'a, H> {
    /// Borrowed matcher double.
    service: &'a mut StubDirectMatch,
    /// Borrowed hit sink.
    sink: &'a mut H,
}

impl<'a, H> From<DirectMatchStreamBind<'a, StubDirectMatch, H>> for StubStreamSession<'a, H> {
    fn from(bind: DirectMatchStreamBind<'a, StubDirectMatch, H>) -> Self {
        Self {
            service: bind.service,
            sink: bind.sink,
        }
    }
}

impl<H: DirectHitSinkServicePort> DirectMatchStreamServicePort for StubStreamSession<'_, H> {
    fn execute_and_extract_streaming(
        &mut self,
        request: StreamExecutionRequest<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        let outcome = self.service.execute_and_extract(
            request.program,
            request.extract,
            request.file,
            request.source,
        )?;
        self.sink.on_hits(&outcome.hits)?;
        Ok(outcome)
    }

    fn execute_and_extract_diagnosed_streaming(
        &mut self,
        request: StreamExecutionRequest<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.service.execute_and_extract_diagnosed(
            request.program,
            request.extract,
            request.file,
            request.source,
        )
    }

    fn execute_and_extract_profiled_streaming(
        &mut self,
        request: ProfiledStreamExecutionRequest<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.service.execute_and_extract_profiled(
            request.program,
            request.extract,
            request.file,
            request.source,
            request.profile,
        )
    }

    fn execute_and_extract_diagnosed_profiled_streaming(
        &mut self,
        request: ProfiledStreamExecutionRequest<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.service.execute_and_extract_profiled(
            request.program,
            request.extract,
            request.file,
            request.source,
            request.profile,
        )
    }
}

impl DirectMatchServicePort for StubDirectMatch {
    type StreamSession<'a, H: DirectHitSinkServicePort + 'a>
        = StubStreamSession<'a, H>
    where
        Self: 'a + Sized;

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
    ) -> Result<FileExecutionOutcome, WalkError> {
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

    fn execute_diagnosed(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.execute(program, file, source)
    }

    fn execute_profiled(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError> {
        profile.files_seen.0 += 1;
        self.execute(program, file, source)
    }

    fn extract_rows(
        &mut self,
        _program: &ExtractProgram,
        _file: FileContext<'_>,
        source: ByteSlice<'_>,
        _out: &mut ExtractedRowList,
    ) -> Result<(), WalkError> {
        if <&[u8]>::from(source).is_empty() {
            return Err(WalkError::Rejected);
        }
        Ok(())
    }

    fn execute_and_extract(
        &mut self,
        program: &DirectProgram,
        _extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.execute(program, file, source)
    }

    fn execute_and_extract_diagnosed(
        &mut self,
        program: &DirectProgram,
        extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.execute_and_extract(program, extract, file, source)
    }

    fn execute_and_extract_profiled(
        &mut self,
        program: &DirectProgram,
        _extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.execute_profiled(program, file, source, profile)
    }

    fn execute_and_extract_diagnosed_profiled(
        &mut self,
        program: &DirectProgram,
        extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.execute_and_extract_profiled(program, extract, file, source, profile)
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
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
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

/// Verify quiet, profiled, and rejected single-session execution through the public contract.
fn check(service: &mut impl ExecuteServicePort) {
    let sample = FileInput {
        path: NameText::from("sample.txt"),
        source: ByteSlice::from(b"body".as_slice()),
    };
    let expected = FileExecutionOutcome {
        acceptance: SyntaxAcceptance::Accepted,
        hits: vec![sample_hit()],
        diagnostics: Vec::new(),
    };
    assert_eq!(
        service.execute_and_extract(DirectExtractPlan::None, sample),
        Ok(expected.clone())
    );

    let extract_prog = empty_extract_program();
    let mut rows = Vec::new();
    let mut single_profile = service.new_profile();
    let single_outcome = service
        .execute_and_extract_profiled(
            DirectExtractPlan::Extract {
                program: &extract_prog,
                rows: &mut rows,
            },
            sample,
            &mut single_profile,
        )
        .expect("single-session execution succeeds");
    assert_eq!(single_outcome, expected);
    assert_eq!(single_profile.files_seen.0, 1);

    let empty = FileInput {
        path: NameText::from("empty.txt"),
        source: ByteSlice::from(b"".as_slice()),
    };
    let rejected_outcome = service
        .execute_and_extract(
            DirectExtractPlan::Extract {
                program: &extract_prog,
                rows: &mut rows,
            },
            empty,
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
    assert_eq!(points["engine.execute_and_extract"].calls, 3);
}
