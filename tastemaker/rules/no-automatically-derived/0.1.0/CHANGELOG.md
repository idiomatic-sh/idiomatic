# no-automatically-derived

## 0.1.0

New. Reports hand-written `#[automatically_derived]` (via `"decorates"` where `target = "automatically_derived"`) and `#[cfg_attr(..., automatically_derived)]` attributes in production Rust source, since `#[automatically_derived]` is reserved for derive-macro expansion and silently disables Clippy and dead-code checks.
