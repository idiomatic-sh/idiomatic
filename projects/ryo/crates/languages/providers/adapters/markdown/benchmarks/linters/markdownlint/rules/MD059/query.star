load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    l = select.ast("link")
    return l.has(l.string_decoded.matches(r"(?i)^\s*(?:click here|here|link|more)\s*$"))

QUERY = query(
    arm0(),
    suppress = suppress(["MD059", "descriptive-link-text"]),
)
