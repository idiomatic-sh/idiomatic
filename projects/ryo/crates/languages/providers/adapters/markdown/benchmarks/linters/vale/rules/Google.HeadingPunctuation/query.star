load("markdown/vale/directives.star", "suppress")

def arm0():
    h = select.ast("heading")
    return h.has(h.string_decoded.matches(r"[a-z0-9]\.\s*$"))

QUERY = query(
    arm0(),
    suppress = suppress(["Google.HeadingPunctuation"]),
)
