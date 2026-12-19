# python conformance

## Differences from the standard

The standard is `CPython` 3.15.0rc2's `ast` and `token` (`tests/fixtures/standard/README.md`). Our trees are `ruff_python_parser`'s, kept whole with their tokens; projected onto the standard they have its nodes, in every pinned file, but for these differences.

- One kind where the standard has two: `async def`, `async for`, `async with` and `except*` are `FunctionDef`, `For`, `With` and `Try`, the `async` or `*` token saying which; the standard has `AsyncFunctionDef`, `AsyncFor`, `AsyncWith` and `TryStar`.
- One `Constant` for strings, bytes, numbers, booleans, `None` and `...`: the library has six kinds and the tree keeps the one `Constant` with its token; the standard's `Constant.kind` and value are the token's text.
- Operators, expression contexts and type comments are not nodes: `Add`, `And`, `Load`, `Store`, `Del`, `TypeIgnore` and the rest are the tokens of the operator or nothing; the standard prints them as nodes.
- Extras, kinds the standard has no node for: identifiers, decorators, `elif` and `else` clauses, call arguments, a parameter with its default, type parameter brackets, class pattern arguments and keywords, the parts of an implicit string concatenation, and `IPython` escape commands. Each holds tokens or a place the standard keeps in a field; the projection drops them.
- An `elif` is a flat clause of its `if`; the standard nests it as an `If` in `orelse`. The projection nests it.
- A lambda with no parameters has no `arguments` node; the standard has an empty one. The projection adds it.
- The text of a self-documenting interpolation, `{x=}`, is tokens of the interpolation; the standard prints a `Constant` before it. The projection adds it.
- Tokens: a keyword is a `NAME` as Python's tokenizer gives it; the white space the tokenizer gives no token for is a `whitespace` extra, so the tokens spell the file; `?`, an unknown character and an `IPython` escape are `ERRORTOKEN`.
- Stated exception, `suite/valid/inline/unary_plus_py315.py`: `CPython` folds the key `+1` of a mapping pattern into a `Constant`; the library keeps the `UnaryOp` written, so the tree has one node more than the standard's there. It is the one pinned file whose projected tree is not the standard's.
- Accepted where `CPython` refuses: a `try` with `else` and no `except`, and an unknown `__future__` feature. The library reads both without an error; the language reports `CPython`'s message on the same line (`tests/fixtures/standard/refused/`).

`qualified-name` describes lexical source provenance for load names and attribute expressions,
including nested prefixes. `path` is a canonical import path or `builtins.<name>`; `provenance`
is `import`, `builtin`, `local`, `unresolved`, or `ambiguous`. A local value or dynamic receiver
has an unknown path, not a guessed name. Wildcard imports and intervening deletion preserve
explicit uncertainty. Ordinary unknown expressions do not make unrelated proven origins partial;
only an incomplete syntax tree makes the relation incomplete. The relation describes lexical
origin, not runtime object identity or the absence of monkey-patching.

The numeric `since-major` and `since-minor` columns say when a builtin root binding entered the language. These do not assert when an attribute
of that builtin was introduced, or whether any named attribute exists.
Consumers must compare both components with their target version: the provider's parser version
is not a linter's target version. Non-builtin origins carry zero components, which mean
inapplicable, not proof of availability. Imported builtin aliases retain import provenance;
their lexical import path is independent of whether executing that import would succeed on a
particular runtime. The first query consumers target Python 3.10; newer builtin identities must
therefore be filtered by these columns.

The shared parse contract rejects invented local paths, missing builtin availability, unknown
provenance labels, and versioned import rows. Provider tests independently cover aliases,
shadowing, scope timing, deletes, wildcard uncertainty, mixed dynamic/known calls, and model
reuse. All languages inherit the row contract and must either implement the reader or declare
it not yet read where the construct applies.

The `identifier` relation exposes Python's parser-normalized lexical names while `syntax-tree` tokens preserve the original spelling. Its occurrence is the `Name` expression or identifier field node (including attribute names and import aliases); spans always describe source bytes before NFKC normalization. Dotted import fields retain their full canonical path, and wildcard imports are not identifiers. This relation does not resolve bindings. Shared conformance rejects unknown or empty names and non-source spans; Python cases exercise normalized aliases, builtin shadowing, attributes, raw token preservation, and model reuse.

Qualified names follow static lexical binding provenance: wildcard imports do not erase an explicitly known binding or builtin fallback. An unresolved name under a wildcard remains ambiguous, and explicit assignments or deletions still change provenance. This contract does not claim the runtime value imported by a wildcard cannot replace that binding.

### Embedded annotation expressions

`syntax-tree` and `syntax-child` retain the physical, lossless Python tree. The
explicit `semantic-syntax` and `semantic-child` projection also includes parsed
quoted type expressions. `embedded-expression` relates each parsed root to its
source carrier and records its evaluation context and source-map fidelity.
Identifiers, lexical qualified names, string literals, and source coordinates
use the same occurrence identities in this view.

A single string whose raw content equals its decoded value has precise content
coordinates. Escaped or implicitly concatenated strings retain decoded logical
tokens but map every embedded diagnostic interval to the whole source carrier.
Different occurrences can therefore have identical physical spans; consumers
must retain occurrence identity when preserving diagnostic multiplicity.

Explicit annotation fields and resolved `typing`/`typing_extensions` cast,
NewType, TypeVar, and explicit TypeAlias operands establish type context.
Literal arguments and Annotated metadata remain values. Callable shadowing is
resolved through lexical provenance, and ordinary strings never become visible
semantic expressions merely because their contents parse. An invalid quoted
expression contributes no fabricated AST and does not make unrelated native
syntax incomplete. Other typing API contexts remain outside this initial
implementation.

The shared provider contract checks native projection equality, physical span
bounds, matching source coordinates, and field-predicate equivalence. The core
visit tests require semantic child field predicates to request role metadata.
Python examples independently cover decoding, deferred imports, literal and
metadata exclusions, callable shadowing, and valid/invalid/empty model reuse.
The parser-baseline contract also checks that a discarding builder traverses an
embedded expression without dereferencing a nonexistent stored carrier.
