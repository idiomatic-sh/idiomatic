load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("import").has(before_same("static_name", "import")),
    suppress = suppress(["Use fewer imports"]),
)
