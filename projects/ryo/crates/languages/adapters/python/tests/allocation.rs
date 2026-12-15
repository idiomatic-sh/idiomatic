//! The allocation row of the language contract: reading a file allocates no more than linear in
//! file count and input size, leaks zero retained memory, and reuses column vectors across fills.
//! It runs alone in its process, with `dhat` as the global allocator, so nothing else counts.
use dhat::Alloc;

/// Global DHAT allocator capturing exact heap allocations for this isolated test process.
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

/// Test support owned by this provider.
mod support;

fn main() {
    assert_eq!(
        support::run(
            "allocation",
            support::ManifestDir(env!("CARGO_MANIFEST_DIR"))
        ),
        Ok(()),
        "allocation checks must pass"
    );
}
