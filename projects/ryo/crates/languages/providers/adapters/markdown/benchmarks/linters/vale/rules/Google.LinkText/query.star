load("markdown/vale/directives.star", "suppress")

def arm0():
    l = select.ast("link")
    return l.has(l.string_decoded.matches(r"(?i)^\s*(?:click here|here|this (?:article|document|page)|read more)[.!]?\s*$"))

QUERY = query(
    arm0(),
    suppress = suppress(["Google.LinkText"]),
)
