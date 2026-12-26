# idiomatic-sh-ryo-operators

Zero-copy file-walk operators for Ryo covering pre-parse file screening, fused `DispatchTrie` node dispatch, structural axis matching with seal quantification, and single-pass predicate and flow-reachability evaluation.

## Usage example

```rust
use instrumentation::Off;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_operators::direct_match::concepts::compiler;
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_plan::pattern_plan::types::MatchPlan;

let compiler = compiler::factory::new(Off);
let program = compiler.compile(&MatchPlan::default(), &WalkVocabulary::default()).unwrap();
assert_eq!(program.profile.rules.0, 0);
```
