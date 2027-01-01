load("yaml/yamllint/yamllint-directives.star", "suppress")

QUERY = query(
    select.ast("document").no(child("doc-start")).emit_first(),
    suppress = suppress(["document-start"]),
)
