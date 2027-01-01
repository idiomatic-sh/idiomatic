load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("parens").has(parent(["apply", "infix"]), field("expression", "infix", op = "$").has(field("right-operand", ["apply", "infix", "conditional", "case", "lambda", "let-in", "do"]))),
    suppress = suppress(["Move brackets to avoid $"]),
)
