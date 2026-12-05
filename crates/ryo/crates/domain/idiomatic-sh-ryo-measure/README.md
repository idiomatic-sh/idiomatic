# idiomatic-sh-ryo-measure

Ryo services use the `Instruments` trait to report work at named points.

## Usage

The caller supplies an adapter. Use `InstrumentsOff` when running without measurement.

```rust
use ryo_measure::{Instruments, InstrumentsOff, PointName, RowsIn, RowsOut};

const SELECT: PointName = PointName::literal(b"example.select");
let instruments = InstrumentsOff::new();
let start = instruments.enter(SELECT);
let values = [2, 3, 8];
let selected = values.into_iter().filter(|value| *value > 2).count();
instruments.leave(start, RowsIn::from(3), RowsOut::from(selected as u64));
```

## Domains

### instruments

The `instruments` module defines the adapter interface, the Off service and the values they exchange.
