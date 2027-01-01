load("yaml/yamllint/yamllint-directives.star", "suppress")

QUERY = query(
    select.ast("document").no(child("doc-end")),
    suppress = suppress(["document-end"]),
)
