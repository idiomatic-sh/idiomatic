# collection-contract-test 0.2.3

- Reject collection member contract tests that substitute a sibling member's `factory`, `item`, or `adapter` inside the contract test function, closing cross-member substitution loopholes natively in Tastemaker.

# collection-contract-test 0.2.2

- Discover every production collection member (`item.rs` / `adapter.rs`) and require its active sibling contract test to invoke the configured shared checker with a subject argument.
