load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    h = select.ast("heading")
    return h.no(ancestor("blockquote"), ancestor("list-item")).has(h.column.is_(gt(1)))

QUERY = query(
    arm0(),
    suppress = suppress(["MD023", "heading-start-left"]),
)
