//! Isolated allocation guarantees for the packed dictionary.
#![cfg(test)]
#![expect(
    clippy::inline_modules,
    reason = "native modules connect the package's prescribed Cargo suite and support paths"
)]

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

mod suites {
    mod intern {
        mod allocations;
    }
}
