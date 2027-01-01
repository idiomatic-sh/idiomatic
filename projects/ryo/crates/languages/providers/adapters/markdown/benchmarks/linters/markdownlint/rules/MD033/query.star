load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    h = select.ast("inline-html")
    return h.has(h.static_name.matches(r"^[a-z]"))

QUERY = query(
    [
        arm0(),
        select.ast("html-line", capture = r"(<[a-zA-Z][a-zA-Z0-9-]*(?:[\s/>]|$))"),
    ],
    suppress = suppress(["MD033", "no-inline-html"]),
)
