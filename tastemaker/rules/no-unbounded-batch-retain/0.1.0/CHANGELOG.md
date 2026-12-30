# no-unbounded-batch-retain 0.1.0

Forbid batch, cache, result, and summary structs from retaining raw `Vec<u8>`/`String` source buffers or per-file ASTs, and forbid nested batch buffer fields (`Vec<Vec<u8>>`, `*Map<*, Vec<u8>>`, or source-buffer `Vec<String>`/`*Map<*, String>`) in production Rust.
