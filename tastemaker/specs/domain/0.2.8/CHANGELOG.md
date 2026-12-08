# 0.2.8

- Add `role-filenames` on `src/**` querying `filesystem.file` directly so manual `[[templates]]` entries in `tastemaker.toml` cannot bypass `concept#closed` to smuggle domain-named files (`service/classify.rs`, `schema/row.rs`, `types/refusal.rs`, nested pseudo-concepts, non-role collection helpers, or non-canonical test files) into a domain crate's `src/`.
