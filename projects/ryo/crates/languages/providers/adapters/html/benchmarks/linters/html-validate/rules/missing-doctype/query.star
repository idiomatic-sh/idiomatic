load("html/html-validate/html-validate-directives.star", "suppress")

QUERY = query(
    select.ast("document").no(child("document-type")),
    suppress = suppress(["missing-doctype"]),
)
