load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    h = select.ast("heading")
    return h.has(h.string_decoded.matches(r"[.,;:!。，；：！]\s*$"), h.string_decoded.matches(not_(r"&[a-zA-Z0-9#]+;\s*$")), h.string_decoded.matches(not_(r":[a-zA-Z0-9_+-]+:\s*$")))

QUERY = query(
    arm0(),
    suppress = suppress(["MD026", "no-trailing-punctuation"]),
)
