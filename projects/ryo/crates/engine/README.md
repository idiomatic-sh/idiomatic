# idiomatic-sh-ryo-engine

Executes compiled structural programs over zero-copy source files using caller-selected match operators and instrumentation.

## Usage example

```rust
use instrumentation::Off;
use ryo_engine::execute::interface::ExecuteServicePort as _;
use ryo_engine::execute::types::FileInput;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{NameText, SyntaxAcceptance};
use ryo_operators::compare::schema::{ExtractProgram, ExtractedRow};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{
    DirectHitSink, DirectProgram, ExecutionOptions, ExecutionProfile, ExtractPlan, FileContext,
    FileExecutionOutcome, ScreenMode, StreamExecutionRequest,
};
use ryo_operators::direct_walk::schema::WalkAction;

struct EmptyMatcher;

impl DirectMatchServicePort for EmptyMatcher {
    type Scratch = ();

    fn new_scratch(&self) -> Self::Scratch {}

    fn enter_directory(
        &self,
        _program: &DirectProgram,
        _directory: NameText<'_>,
    ) -> Result<WalkAction, WalkError> {
        Ok(WalkAction::Descend)
    }

    fn execute(
        &self,
        _scratch: &mut Self::Scratch,
        _program: &DirectProgram,
        _file: FileContext<'_>,
        _source: ByteSlice<'_>,
        _mode: ScreenMode,
    ) -> Result<FileExecutionOutcome, WalkError> {
        Ok(FileExecutionOutcome {
            acceptance: SyntaxAcceptance::Accepted,
            hits: Vec::new(),
            diagnostics: Vec::new(),
        })
    }

    fn execute_profiled(
        &self,
        _scratch: &mut Self::Scratch,
        _program: &DirectProgram,
        _file: FileContext<'_>,
        _source: ByteSlice<'_>,
        _profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError> {
        Ok(FileExecutionOutcome {
            acceptance: SyntaxAcceptance::Accepted,
            hits: Vec::new(),
            diagnostics: Vec::new(),
        })
    }

    fn extract_rows(
        &self,
        _scratch: &mut Self::Scratch,
        _program: &ExtractProgram,
        _file: FileContext<'_>,
        _source: ByteSlice<'_>,
        _out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError> {
        Ok(())
    }

    fn execute_and_extract(
        &self,
        _scratch: &mut Self::Scratch,
        _program: &DirectProgram,
        _extract: ExtractPlan<'_>,
        _file: FileContext<'_>,
        _source: ByteSlice<'_>,
        _options: ExecutionOptions<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        Ok(FileExecutionOutcome {
            acceptance: SyntaxAcceptance::Accepted,
            hits: Vec::new(),
            diagnostics: Vec::new(),
        })
    }

    fn execute_and_extract_streaming<H>(
        &self,
        _scratch: &mut Self::Scratch,
        _request: StreamExecutionRequest<'_>,
        _hit_sink: &mut H,
    ) -> Result<FileExecutionOutcome, WalkError>
    where
        H: DirectHitSink,
    {
        Ok(FileExecutionOutcome {
            acceptance: SyntaxAcceptance::Accepted,
            hits: Vec::new(),
            diagnostics: Vec::new(),
        })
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
let engine = ryo_engine::factory::new(program, EmptyMatcher, Off);
let mut scratch = engine.new_scratch();
let input = FileInput {
    path: NameText::from("sample.txt"),
    source: ByteSlice::from(b"hello".as_slice()),
};
let result = engine.execute(&mut scratch, input).expect("empty match succeeds");
assert!(result.hits.is_empty());
```
