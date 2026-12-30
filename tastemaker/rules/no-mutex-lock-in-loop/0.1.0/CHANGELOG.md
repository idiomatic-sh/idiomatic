# no-mutex-lock-in-loop 0.1.0

Forbid `.lock()`, `.read()`, `.write()`, `.try_lock()`, `.try_read()`, `.try_write()`, and associated `Mutex`/`RwLock` acquisitions inside loops in production Rust.
