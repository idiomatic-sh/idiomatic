load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.not"), field("argument", "parens").has(field("expression", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.notElem"))))),
        select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.not"), field("argument", "parens").has(field("expression", "infix").has(field("operator", "infix-id").has(child("variable", qualified_name = "Prelude.notElem"))))),
    ],
    suppress = suppress(["Use elem"]),
)
