//! The allocation row of the language contract: reading a file allocates no more than linear in
//! file count and input size, leaks zero retained memory, and reuses column vectors across fills.
//! It runs alone in its process, with `dhat` as the global allocator, so nothing else counts.

/// Global DHAT allocator capturing exact heap allocations for this isolated test process.
#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;

/// Test support owned by this provider.
mod support;

fn main() {
    let linked = support::contract::FixtureLanguage::linked(support::contract::QuietKit);
    assert!(
        linked.is_ok(),
        "python language should link cleanly: {:?}",
        linked.err()
    );
    if let Ok(linked) = linked {
        support::run("allocation", Some(&linked), env!("CARGO_MANIFEST_DIR"));
    }
}
