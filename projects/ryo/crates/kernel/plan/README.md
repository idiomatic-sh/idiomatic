# idiomatic-sh-ryo-plan

This crate turns checked RyoQL rules into query plans. It maps each rule’s steps to nodes in a shared program so several rules can reuse the same computation.

## Usage example

```rust
use ryo_operators::{PlanNodeId, StepNumber};
use ryo_plan::{
    BindingNumber,
    lower::service::{node, step_nodes},
};

let first = BindingNumber(0.into());
let second = BindingNumber(1.into());
let shared = PlanNodeId::from(0);
let nodes = step_nodes([(first, vec![shared]), (second, vec![shared])].into());
let start = StepNumber::from(0_usize);
assert_eq!(node(&nodes, first, start), node(&nodes, second, start));
```
