# no-ok-on-result 0.2.0

Keep reporting zero-argument `.ok()` methods on any receiver and `Result::ok` conversions, including
function values. Recognize raw identifiers, imported and local Result aliases and qualified type anchors.

Extend the description and rationale to silent `let-else` exits. Check nested `Ok` patterns once per statement
for break, continue and fallback returns. Distinguish explicit `Err`, original Result paths and `map_err`.
Exclude unrelated imported `Ok` constructors and exits owned by inner loops, functions, closures or async blocks.
Ordinary match arms and macro expansion remain outside the pattern check.

The diagnostic now covers both conversions and fallback exits. Its help recommends propagation,
explicit translation or matching the particular error that represents absence.

Follow chains of type aliases. Check record patterns, nested failure handlers and `if let` with an
else block. A new binding can shadow the original result. Recognize renamed error constructors
and error propagation through `context`, `map` and `and_then`.

Follow imports of both constructors through a Result alias. Check for reassignment in the failure
block before treating a return of the original name as error propagation.

Follow assignments in nested failure blocks. Ignore writes to shadowed bindings and preserve
translations of the original result. Resolve constructor imports through aliases in the enclosing
blocks and module.
