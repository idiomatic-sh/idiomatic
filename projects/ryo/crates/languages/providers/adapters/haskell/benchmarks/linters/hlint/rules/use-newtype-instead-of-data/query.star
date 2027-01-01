load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("data-type").has(field("constructors", "data-constructors").has(field("constructor", "data-constructor").has(field("constructor", "prefix").count(field("field"), 1)).no(field("context"), field("forall"))).count(field("constructor"), 1)).no(field("context"), field("forall")),
        select.ast("data-type").has(field("constructors", "data-constructors").has(field("constructor", "data-constructor").has(field("constructor", "record").has(field("fields", "fields").count(field("field"), 1))).no(field("context"), field("forall"))).count(field("constructor"), 1)).no(field("context"), field("forall")),
    ],
    suppress = suppress(["Use newtype instead of data"]),
)
