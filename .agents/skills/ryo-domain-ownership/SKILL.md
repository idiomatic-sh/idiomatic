---
name: ryo-domain-ownership
description: Decide who owns data and operations when designing, refactoring, or reviewing Ryo domain crates and their callers.
---

# Ryo domain ownership

For each proposed operation, name the data it reads, the decision it makes, and the use case that needs that decision. Trace its callers in source. When a downstream crate is still on the release plan, distinguish its contract or fit probe from a current caller. Keep a workflow decision in the crate that performs the workflow. Sharing a data type across crates does not give every operation on that type the same owner.

For example, `ColumnIndex` represents ordered row postings. The table's row lookup concept owns the common lookup guarantee and its representation. An execute join owns its choice of probe side, which matches to keep, and what rows to emit. Putting all of these functions in a service named for `ColumnIndex` would still mix two responsibilities.

Create a concept directory when its responsibilities have a domain name. Give it only the role files it needs. Keep named data, derives, and direct representation conversions or borrows (`From`, `Into`, `AsRef`, `AsMut`) in `types.rs`. A parent-visible free function can also construct a private single-field representation directly in const contexts or directly project its field. Place manual comparisons, hashing, and conversions that call other operations with the responsibility that owns them. Use `schema.rs` to describe data structure. Place schema accessors and lookup logic in the service that performs those operations. Define domain traits in `interface.rs`. Implement existing trait contracts where required. Expose pure operations as module functions. When a measured operation needs a collaborator across calls, construct a concrete service in `service.rs` with the injected capability and keep its ordinary method arguments specific to the operation. Keep named constants at module scope. Start helpers private. Expose an operation across crates only when an actual caller or an explicit release contract needs that shared guarantee.

In interfaces and contracts we own, all parameters, fields, dependencies and return values are required. A missing lookup key yields empty postings. If absence changes a caller’s decision, model it as a named domain outcome and put each fact on the outcome that owns it. Avoid sentinel values and mode flags. Keep signatures required by standard Rust traits.

Run the placed Tastemaker checks for file roles, conversion bodies and inherent methods. During review, follow the call sites to judge whether the operation belongs here and whether its visibility matches those callers. A clean structure check cannot decide who owns a join.

[Domain roles and operation ownership](../../../crates/ryo/design/contracts/PATTERN.md#62-domain-roles-and-operation-ownership) · [Domain checks](../../../tastemaker/specs/domain/0.2.5/spec.toml) · [Concept file roles](../../../tastemaker/specs/concept/0.3.1/spec.toml)
