# domain 0.2.1

A concept may construct or project its own private tuple representation through a parent-visible free function in `types.rs`. Construction must be const and contain only the direct, single-input wrap. Validation, fallbacks, method calls and foreign projections belong outside that file.
