//! Isolated allocation guarantees for the packed dictionary.

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

mod suites {
    mod intern {
        mod allocations;
    }
}
