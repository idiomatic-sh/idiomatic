# no-nested-iterator-closure-scan 0.1.0

Forbid linear-scan methods (`.any`, `.all`, `.find`, `.find_map`, `.position`, `.rposition`, `.retain`, `.retain_mut`, and non-set/range `.contains`) inside iterator combinator closures in production Rust to prevent closure-hidden O(N*M) scans.
