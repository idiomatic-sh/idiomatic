# reset-clears-every-field 0.1.0

Require inherent reset and clear methods on mutably borrowed nonempty structs to list every field.
Follow local type aliases and recognize named or `Self` patterns, tuple fields, receiver reborrows,
parentheses and complete literal assignments. Reject conditional witnesses, rest patterns, functional
updates and `Self::default()` because the reset site must account for retained configuration as well as buffers.

Inspect explicit mutable borrows under parentheses and `Pin`. Resolve qualified aliases through the
imports used by implementation and alias types. Check the method body locally before applying the
struct's field shape. Only tuple structs can use a constructor call as a complete replacement.

Resolve method-local imports before accepting a tuple constructor. An unqualified impl can use
the struct's own module path for a complete replacement.

Accept a tuple constructor imported through `super` when the path names the declaring inline
or file module and the struct.
