//! The allocation row of the language contract: reading a file allocates no more than the parser
//! library does on its own. It runs alone in its process, with `dhat` as the global allocator, so
//! nothing else counts.
use dhat::Alloc;

/// The allocator that counts every allocation the read makes.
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
