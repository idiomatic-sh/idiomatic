# no-pointer-identity

## 0.1.0

New. Flags raw pointer identity anti-patterns in production Rust code: casting raw pointers (`*const`/`*mut`) or pointer-producing calls (`as_ptr`, `as_mut_ptr`, `into_raw`, `from_ref`, `from_mut`) to integer types (`usize`, `isize`, `u64`, `u128`, `i64`, `i128`), calling `.addr()` / `.expose_addr()` / `.expose_provenance()` / `ptr::addr_eq`, and invoking `as_ptr`-family calls inside `Hash`, `Ord`, `PartialOrd`, or `PartialEq` trait implementations, while permitting safe `slice.as_ptr()` usage and plain integer casts.
