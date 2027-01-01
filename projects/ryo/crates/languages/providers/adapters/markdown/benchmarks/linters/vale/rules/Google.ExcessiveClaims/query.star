load("markdown/vale/directives.star", "suppress")

def arm0():
    t = select.ast("text-span", capture = r"((?i)\b(?:best(?: practices?)?|simplest|fastest|guarantees?)\b)")
    return t.has(t.text.matches(not_(r"(?i)^best practices?$")))

QUERY = query(
    arm0(),
    suppress = suppress(["Google.ExcessiveClaims"]),
)
