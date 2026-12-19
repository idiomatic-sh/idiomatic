# port-contract-test 0.2.1

- Reject adapter contract tests that substitute the port's `<Port>Fake` or a sibling adapter (`adapters::<other>`) inside the active contract test function, closing subject-substitution loopholes without requiring runtime stderr receipt scraping.

# port-contract-test 0.2.0

- Require every outbound adapter and port fake to have its own active test calling the port's shared behavior checker.
