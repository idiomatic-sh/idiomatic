# no-unbounded-fs-read

## 0.1.0

Report std::fs::read and read_to_string including same-file std and fs aliases and self, super and crate qualifications. Isolate sibling blocks, functions and modules and skip test-only declarations. File::open and reader methods are outside this helper check. Enforce a byte limit plus one on the reader to detect oversize input. Follow bare helper re-import chains and absolute standard library aliases.
