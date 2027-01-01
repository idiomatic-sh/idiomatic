load("markdown/vale/directives.star", "suppress")

def arm0():
    t = select.ast("text-span", capture = r"(\b(?:and/or|c/o|w/o?)\w?)")
    return t.has(t.text.is_(["and/or", "c/o", "w/o", "w/"]))

def arm1():
    t = select.ast("text-span", capture = r"([\w./:@~-]*(?:\d+/\d+|[a-z]{3,}/[a-z]{3,})[\w/.:-]*)")
    return t.has(t.text.matches(r"^(?:\d+/\d+|[a-z]{3,}/[a-z]{3,})$"), t.text.is_(not_(["client/server", "input/output", "read/write"])))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["Google.Slashes"]),
)
