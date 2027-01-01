load("markdown/vale/directives.star", "suppress")

def arm0():
    t = select.ast("text-span", capture = r"(\([^)]+\))")
    return t.has(t.text.matches(not_(r"^\([A-Z]{3,5}\)$")))

QUERY = query(
    arm0(),
    suppress = suppress(["Google.Parens"]),
)
