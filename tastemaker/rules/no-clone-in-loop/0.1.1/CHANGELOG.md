# no-clone-in-loop 0.1.1

Also forbid `Cow::Owned(..)` (unqualified, path-qualified, and type-anchored), `ToOwned::to_owned(..)`, UFCS `<T as Clone>::clone(..)` / `<T as ToOwned>::to_owned(..)`, and raw-identifier `.r#clone()` calls inside production loops, while properly excluding calls directly annotated with `#[cfg(test)]`. Pattern matching `Cow::Owned(v)` and borrowing `Cow::Borrowed(..)` remain allowed. (Method-form `.to_owned()` and `.to_vec()` remain owned by `no-string-alloc-in-loop` and `no-prefix-slice-copy-in-loop`.)

# no-clone-in-loop 0.1.0

Initial release forbidding `.clone()` and `Clone::clone(..)` inside production loops.
