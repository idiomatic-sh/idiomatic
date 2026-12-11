---
name: interface-ownership
description: Use when designing or reviewing where data, decisions, and operations belong across a code boundary, or deciding whether to extend a shared interface.
---

# Interface ownership

Keep logic with the code that needs it. Give a shared concept a small interface for the operations its callers actually share. Apply this at any boundary, including two functions in the same module.

## Place the data and the decision

- Keep facts that describe the same thing together. A caller owns its filters, intermediate choices, and requested output fields.
- The provider owns its representation, invariants, and operations whose meaning holds across callers. In a codebase that uses plain records, a provider function can enforce an invariant while the record carries the data.
- Call a concrete function directly when it fits. When a caller needs an interface, describe the smallest set of operations it relies on. Callers that need the same contract can share it.

## Make each operation complete

- In interfaces and contracts we own, all parameters, fields, dependencies, and return values are required. A lookup returning all matches naturally returns an empty collection for a missing key. A measured service requires a recorder at construction, even when the chosen implementation does nothing.
- When absence changes a caller’s decision, model it as a named domain outcome. For example, represent a payment as `Pending` or `Settled(date)`. Avoid sentinel values and mode flags that make callers reconstruct the distinction.
- Keep signatures required by an external protocol, such as Rust’s `Iterator::next` returning `None` at exhaustion.

## Commit to one execution path

Do not introduce optional dual backends, opt-in fast/slow modes, or special-case execution paths that split built-in inputs from user-supplied inputs. Dual paths double maintenance and create confusing failure modes. Either commit fully to one unified design that serves every input, or do not add the mechanism.

## Configure dependencies at construction

Let the code that assembles the application (the composition root) read configuration, choose implementations, and inject the capability each service or adapter needs at construction. A constructor makes that dependency visible. A global or service locator hides it.

For example, let the profiling setting choose the recorder for `IndexBuilder::new(recorder)`. Then `builder.build(rows)` takes the data to index. A pure `lookup(index, key)` takes the key because it changes the answer. Keep the profiling switch and kit out of that call.

## Decide whether to extend the provider

Name the caller and the guarantee it needs before adding a method or option. Put the operation in the provider if it protects a provider invariant or gives existing callers the same guarantee. Keep a rule that changes with one caller’s purpose alongside that caller.

For example, a ledger can return entries for an account in posting order. A statement exporter owns its date filter and selected columns. A reconciliation job owns its rule for matching entries to receipts. Both can use the same lookup.

When reviewing a change, ask which code would need to change if just one caller changed its policy. In this example, adding an export column should touch the exporter alone when the ledger already supplies the underlying fact.

## Think systematically across instances

Whenever you change one instance of a family with multiple implementations (adapters, operators, workflows, checks), first ask whether the change is truly isolated to that instance or whether every instance should benefit from or uphold it.

If the guarantee, capability, or constraint applies across the family, invest in the owning interface contract first instead of patching concrete instances one by one. Express it once at the boundary and enforce it dynamically across every registered instance through the interface’s contract suite so no current or future instance can drift or be missed.
