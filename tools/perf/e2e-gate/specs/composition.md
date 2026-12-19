# Swapping a component from the edge

A component is replaceable by the final caller when that caller can supply a different instance to the same production entry. The caller needs the trait, the values on its signature and a way to construct a conforming instance. Concrete types stay private.

## Construction

This experiment takes the [Atlas example](workflow.md) and separates the weighing domain from its storage adapter. Both the workflow and the adapter depend on the domain contracts. The domain builds without either of them. The external caller can now replace either service independently. This split illustrates the ownership rule. The number of crates is specific to this experiment.

```text
edge
├── storage::factory::new(client, position, kit)     → impl ArchiveServicePort
├── weighing::factory::new(archive, kit)             → impl WeighServicePort
└── atlas::factory::new(operation, kit)              → impl PlanUseCase
```

```rust
let archive = storage::factory::new(source, ArchivePosition(1), kit.clone());
let operation = weighing::factory::new(archive, kit.clone());
let plan = atlas::factory::new(operation, kit.clone());
let result = plan.plan(PlanRequest { record: RecordId(0) });
```

The weighing domain owns the archive contract it requires. The storage adapter implements it. The workflow imports the weighing contract and has no dependency on the storage crate. Only the edge imports all three.

```text
edge → atlas → weighing
edge → storage → weighing
edge → weighing
```

`storage` exposes one public constructor. Only its private archive implementation knows the positional adapter.

```rust
// storage/src/factory.rs
use weighing::archive::{interface::ArchiveServicePort, types::ArchivePosition};
use instrumentation::Instruments;

pub fn new(client: impl std::io::Read + std::io::Seek, start: ArchivePosition, kit: impl Instruments) -> impl ArchiveServicePort {
    crate::archive::factory::new(client, start, kit)
}
```

`weighing` accepts that exact contract. Its private service computes a weight and translates archive failures into its own typed errors.

```rust
// weighing/src/factory.rs
use crate::weigh::interface::WeighServicePort;
use crate::archive::interface::ArchiveServicePort;
use instrumentation::Instruments;

pub fn new(archive: impl ArchiveServicePort, kit: impl Instruments) -> impl WeighServicePort {
    crate::weigh::factory::new(archive, kit)
}
```

`atlas` accepts the actual weighing service instance. Its private use case maps `WeighError` to the public `PlanError`. Atlas has no dependency on the concrete storage adapter.

```rust
// atlas/src/factory.rs
use crate::inbound::use_cases::plan::{self, interface::PlanUseCase};
use weighing::weigh::interface::WeighServicePort;
use instrumentation::Instruments;

pub fn new(operation: impl WeighServicePort, kit: impl Instruments) -> impl PlanUseCase {
    plan::factory::new(operation, kit)
}
```

## Same inputs and expectations at three depths

The external test crate supplies the two substitutes. Each implements the production contract. Neither changes how the consumer runs.

The test recorder marks each real call and each injected substitute. An unobserved default that happens to return the correct answer still fails. The caller below uses the repository's [instrumentation trait](../../instrumentation/interface/src/interface.rs).

```rust
use atlas::inbound::use_cases::plan::{
    errors::PlanError, interface::PlanUseCase, types::{PlanRequest, PlanReport, RecordId, Weight},
};
use weighing::archive::{
    errors::ArchiveError, interface::ArchiveServicePort, types::{ArchivePosition, ArchiveRequest, ArchiveReport},
};
use weighing::weigh::{
    errors::WeighError, interface::WeighServicePort, types::{WeighReport, WeighRequest},
};
use instrumentation::{Instruments, MeasurementCount, PointName, OutcomeName};
use std::sync::{Arc,Mutex};

#[derive(Clone, Default)]
struct Trace(Arc<Mutex<Vec<&'static str>>>);
impl Instruments for Trace {
    type Start = ();
    fn enter(&self, point: PointName) { self.0.lock().unwrap().push(point.into()); }
    fn leave(&self, _: (), _: &[MeasurementCount]) {}
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct ArchiveStub(Trace);
impl ArchiveServicePort for ArchiveStub {
    fn archive(&self, request: ArchiveRequest) -> Result<ArchiveReport, ArchiveError> {
        self.0.enter("fake.archive".into());
        match request.0 {
            0 => Ok(ArchiveReport(42)),
            _ => Err(ArchiveError::Failure(std::io::ErrorKind::UnexpectedEof)),
        }
    }
}

struct WeighStub(Trace);
impl WeighServicePort for WeighStub {
    fn weigh(&self, request: WeighRequest) -> Result<WeighReport, WeighError> {
        self.0.enter("fake.weigh".into());
        match request.0 {
            0 => Ok(WeighReport(84)),
            _ => Err(WeighError::Missing),
        }
    }
}

fn verify(plan: impl PlanUseCase, kit: Trace, expected: &[&'static str]) {
    for (record, result) in [
        (RecordId(0), Ok(PlanReport { weight: Weight(84) })),
        (RecordId(1), Err(PlanError::Missing)),
    ] {
        assert_eq!(plan.plan(PlanRequest { record }), result);
        assert_eq!(&*kit.0.lock().unwrap(), expected);
        kit.0.lock().unwrap().clear();
    }
    println!("{expected:?}");
}

fn main() {
    let kit = Trace::default();
    let source = std::io::Cursor::new([17,42]);
    let archive = storage::factory::new(source, ArchivePosition(1), kit.clone());
    let service = weighing::factory::new(archive, kit.clone());
    let plan = atlas::factory::new(service, kit.clone());
    verify(plan, kit, &["archive.plan", "archive.weigh", "archive.read"]);

    let kit = Trace::default();
    let service = weighing::factory::new(ArchiveStub(kit.clone()), kit.clone());
    let plan = atlas::factory::new(service, kit.clone());
    verify(plan, kit, &["archive.plan", "archive.weigh", "fake.archive"]);

    let kit = Trace::default();
    let weigh_stub = WeighStub(kit.clone());
    let service = weigh_stub;
    let plan = atlas::factory::new(service, kit.clone());
    verify(plan, kit, &["archive.plan", "fake.weigh"]);
}
```

## Evidence and limits

The local Rust 2024 trial compiled three libraries and one external caller with warnings denied. Only the caller changed its bindings. The six checks used the same three compiled libraries and the repository’s instrumentation trait.

| Edge binding | Record 0 | Record 1 | Observed calls per request |
|---|---|---|---|
| Cursor over bytes 17 and 42 at offset 1 | Weight 84 | Missing | plan → weigh → read |
| Archive substitute | Weight 84 | Missing | plan → weigh → fake.archive |
| Weighing substitute | Weight 84 | Missing | plan → fake.weigh |

A substitution returning 85 failed the result check. Injecting `Off` just into the weighing service removed its measurement and failed the trace check. Bypassing the weighing substitute ran an extra component and also failed the trace check. A different substitute returning the correct value failed on its unexpected trace marker. Five direct imports of private modules failed with Rust E0603.

This is an isolated composition proof. The three-library split has not been applied to Ryo or validated against every TM spec. A test double can simulate an expected response. A saved replay is separate evidence that a real implementation produces a reference result on a captured workload.
