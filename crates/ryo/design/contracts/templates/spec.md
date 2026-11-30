# <crate>: Technical Requirements

<!-- TEMPLATE: spec.md. One per crate, at <folder>/<crate>/spec.md. What the crate is.
     Agreed with the owner, 30 Nov 2026: "we will just use these forever".
     Rules for every section:
     - State what is true now, once, in plain words. No history, change tags or dates. Bead ids go only in section 0.
     - Contracts as Rust snippets taken from api.txt, EVERY trait, method, type, field and variant with a `///` line
       saying what it is or does AND WHY it exists (the coverage rustc's missing_docs and clippy's
       missing_docs_in_private_items enforce in code; vale enforces it here).
     - Behaviour as Gherkin. Processes as numbered lists. Enumerations as tables. File lists as `tree` prints them,
       every entry with a `# what and why` comment.
     - Keep every section heading below, in this order, even when a section is short ("None." is a valid body).
     - Leak rule: no language name and no benchmark rule code anywhere, code blocks included.
     Delete these comments when filling the template. -->

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-<id> | the spec work for this crate (drafting, review, owner audit) | open / closed |
| ryo-<id> | the crate's build | open / closed |

## 1. Purpose

One paragraph: what the crate owns, and why it exists as its own crate.

## 2. Scope

| In | Out |
|---|---|
| what this crate does | what it deliberately does not do, and which crate does |

## 3. Definitions

| Term | Meaning |
|---|---|
| every term a newcomer would not know | one sentence |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, symbols, measure | regex =1.13.1 | execute, project | file |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// What the crate offers its callers: <one sentence on the capability>.
pub trait ExampleUseCase {
    /// <What it does, in one sentence>. Takes <input and what it holds>; returns <what the report holds>,
    /// or <ExampleError> when <the condition>. Called once per <request/file/step> by <caller>.
    fn example(&self, input: ExampleInput) -> Result<ExampleReport, ExampleError>;
}
```

### 5.2 Ports (what the crate needs or implements)

```rust
/// What this crate needs from outside: <one sentence>. Implemented by <crate or adapter>.
pub trait ExamplePort {
    /// <What the call answers or does>; <what each argument means>; <what comes back>.
    fn fetch(&self, key: ExampleKey) -> ExampleAnswer;
}
```

### 5.3 Factories (how an edge builds it)

```rust
impl<P: ExamplePort, I: Instruments> ExampleService<P, I> {
    /// Builds the service from what it is handed: `port` <what it is for>, `instruments` the measuring kit
    /// (`InstrumentsOff` in default builds). Called once by the edge that composes the crate.
    pub fn new(port: P, instruments: I) -> Self;
}
```

### 5.4 Key types

```rust
/// <What the value stands for>, <its unit or range>. Named newtype: no Option, no bare primitive.
pub struct ExampleInput(/* ... */);

/// <What the enum decides>.
pub enum ExampleAnswer {
    /// <When this variant is returned and what it carries>.
    Found(ExampleValue),
    /// <When this variant is returned>.
    Absent,
}
```

## 6. Requirements

<!-- Numbered promises. tests.tsv cites them as [promise N], so numbering is stable: append, never renumber. -->

| ID | Requirement | Verified by |
|---|---|---|
| REQ-<CRATE>-01 | The crate MUST ... | test `name` / check / bench |
| REQ-<CRATE>-02 | The crate MUST NOT ... | ... |

## 7. Behaviour

```gherkin
Feature: <use case>

  Scenario: <the normal case>
    Given <state>
    When <call>
    Then <observable result>

  Scenario: <a refusal>
    Given <state>
    When <call>
    Then <the error variant>
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| shared prepared plan | `prepare/service.rs` | `Prepared` held once per worker |

| Mechanism it must not change | Why |
|---|---|
| M<n>: <name> | the measured gain it carries |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in this crate | measured beside the new tree | +0.2% or less |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `ExampleService::new` | `P: ExamplePort`, `I: Instruments` | sdk, cli |

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store, a clock, a scheduler, another crate's service, a global | through `new` |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| `VEC_*` env switch / cargo feature / mode argument | adapter passed through `new` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| `<crate>.<concept>.<phase>` | `service.rs`, around ... | yes / no |

Places with deliberately no point (per cell, row, element or token): list them.

## 10. Decisions

<!-- One row per decision. checks/decisions.py reads the State word:
     one of: Accepted, Made, Settled, Measured or Precondition. -->

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | ... | ... | Accepted | ... |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| None. | | |
