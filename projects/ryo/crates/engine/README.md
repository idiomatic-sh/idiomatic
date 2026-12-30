# idiomatic-sh-ryo-engine

Executes compiled structural programs over zero-copy source files using caller-selected match operators and instrumentation.

## Usage example

```rust
use instrumentation::Off;
use ryo_engine::execute::interface::ExecuteServicePort as _;
use ryo_engine::execute::types::FileInput;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, NameText, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxAcceptance, SyntaxPropertyMask,
};
use ryo_operators::compare::schema::{ExtractProgram, ExtractedRowList};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::interface::{
    DirectHitSinkServicePort, DirectMatchServicePort, DirectMatchStreamServicePort,
};
use ryo_operators::direct_match::schema::{
    DirectProgram, ExecutionProfile, FileContext, FileExecutionOutcome,
};
use ryo_operators::direct_match::types::{
    DirectExtractPlan, DirectMatchStreamBind, ProfiledStreamExecutionRequest,
    StreamExecutionRequest,
};
use ryo_operators::direct_walk::schema::WalkAction;

struct EmptyMatcher;

struct EmptyStreamSession<'a, H> {
    service: &'a mut EmptyMatcher,
    _sink: &'a mut H,
}

impl<'a, H> From<DirectMatchStreamBind<'a, EmptyMatcher, H>> for EmptyStreamSession<'a, H> {
    fn from(bind: DirectMatchStreamBind<'a, EmptyMatcher, H>) -> Self {
        Self {
            service: bind.service,
            _sink: bind.sink,
        }
    }
}

impl<H: DirectHitSinkServicePort> DirectMatchStreamServicePort for EmptyStreamSession<'_, H> {
    fn execute_and_extract_streaming(
        &mut self,
        request: StreamExecutionRequest<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.service.execute_and_extract(
            request.program,
            request.extract,
            request.file,
            request.source,
        )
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

impl DirectMatchServicePort for EmptyMatcher {
    type StreamSession<'a, H: DirectHitSinkServicePort + 'a>
        = EmptyStreamSession<'a, H>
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
        _source: ByteSlice<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        Ok(FileExecutionOutcome {
            acceptance: SyntaxAcceptance::Accepted,
            hits: Vec::new(),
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
        _profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.execute(program, file, source)
    }

    fn extract_rows(
        &mut self,
        _program: &ExtractProgram,
        _file: FileContext<'_>,
        _source: ByteSlice<'_>,
        _out: &mut ExtractedRowList,
    ) -> Result<(), WalkError> {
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
        extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        _profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.execute_and_extract(program, extract, file, source)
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
let program = compiler
    .compile_with_capabilities(&[], caps, &[])
    .expect("empty pack compiles");
let mut engine = ryo_engine::factory::new(program, EmptyMatcher, Off);
let input = FileInput {
    path: NameText::from("sample.txt"),
    source: ByteSlice::from(b"hello".as_slice()),
};
let result = engine
    .execute_and_extract(DirectExtractPlan::None, input)
    .expect("empty match succeeds");
assert!(result.hits.is_empty());
```
