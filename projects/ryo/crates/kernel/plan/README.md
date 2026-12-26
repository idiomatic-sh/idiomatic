# idiomatic-sh-ryo-plan

Binds parsed structural RyoQL rules against a language's closed `KindVocabulary`, enforcing compile-time structural rails and producing a `MatchPlan` with static `EXPLAIN` cost profiles (`PlanProfile`).

## Usage example

```rust
use instrumentation::Off;
use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
use ryo_relations::description::types::{KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::pattern::types::PatternLibrary;

let tokens = ryo_ryoql::query_tokens::factory::new(Off);
let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::default(), Off);
let planner = ryo_plan::factory::new(parser, Off);
let vocabulary = KindVocabulary {
    grammar: Vec::new(),
    roots: Vec::new(),
    language: LanguageName::from("unit".to_owned()),
    kinds: vec![KindWord::from("item".to_owned())],
    fields: Vec::new(),
    fixed: Vec::new(),
};
let plan = planner
    .lower("match n: item; emit n;".into(), &vocabulary, 1_usize.into())
    .expect("valid plan");
assert_eq!(planner.explain(&plan).clauses, 1_usize.into());
```
