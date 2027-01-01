load("html/html-validate/html-validate-directives.star", "suppress")

QUERY = query(
    select.ast("end-tag", matches = r"^</[^\s>]+\s+[^\s>]"),
    suppress = suppress(["close-attr"]),
)
