# no-tuple-enum-wildcard 0.1.0

Report unguarded catch-alls in tuple matches that inspect project variants. Recognize wildcard,
binding, rest, tuple and parenthesized patterns. Connect written and imported constructors to enum
declarations by scope or module path. An operand annotation alone never establishes variant dispatch,
so repeated references and shadowed bindings do not change the decision.

Resolve parent imports in file and inline modules. Match local Cargo dependencies by their binding
or library name and the declaring module. Check borrowed tuples, individual alternatives in an
or-pattern and pairs that cover both values of a boolean flag.

A wildcard alternative in a tuple field accepts every value of that field. Check the remaining
fields and the arm guard before reporting a catch-all.
