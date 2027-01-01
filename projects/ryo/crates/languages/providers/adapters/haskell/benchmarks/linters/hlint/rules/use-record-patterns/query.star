load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(ancestor(["patterns", "alternative"]), field("function", "apply").has(field("function", "apply").has(field("function", "constructor"), field("argument", "wildcard")), field("argument", "wildcard")), field("argument", "wildcard")).no(parent("apply")),
    suppress = suppress(["Use record patterns"]),
)
