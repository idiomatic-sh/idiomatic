# idiomatic-sh-ryo-engine

Executes compiled structural programs over zero-copy source files using caller-selected match operators and instrumentation.

## Usage example

```rust
use instrumentation::Off;
use ryo_engine::execute::interface::ExecuteServicePort as _;
use ryo_engine::execute::types::FileInput;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::{ByteSpan, NameText};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{DirectHit, DirectProgram, ExecutionProfile};
use ryo_operators::direct_walk::schema::WalkAction;

struct EmptyMatcher;

impl DirectMatchServicePort for EmptyMatcher {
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
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        Ok(Vec::new())
    }

    fn execute_profiled(
        &mut self,
        _program: &DirectProgram,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
        _profile: &mut ExecutionProfile,
    ) -> Result<Vec<DirectHit>, WalkError> {
        Ok(Vec::new())
    }

    fn execute_diagnosed(
        &mut self,
        _program: &DirectProgram,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
        _diagnostics: &mut Vec<ByteSpan>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        Ok(Vec::new())
    }
}

let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
let program = compiler.compile(&[], &[]).expect("empty pack compiles");
let mut engine = ryo_engine::factory::new(program, EmptyMatcher, Off);
let input = FileInput {
    path: NameText::from("sample.txt"),
    source: ByteSlice::from(b"hello".as_slice()),
};
let result = engine.execute(input).expect("empty match succeeds");
assert!(result.hits.is_empty());
```
