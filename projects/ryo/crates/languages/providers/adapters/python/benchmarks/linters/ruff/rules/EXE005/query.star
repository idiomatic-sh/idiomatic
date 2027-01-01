load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = contains("comment", matches = r"^#!")
    return select.ast("module").has(c).has(c.start.is_(gt(0))).emit(c)

def arm1():
    ws = child(["whitespace", "nl"], matches = r"^[ \t\r\n\x0c]+$")
    c = child("comment", matches = r"^#!")
    return select.ast("module").has(ws.first(), c).has(ws.start.is_(0), c.start.is_(gt(0)), between(ws, c).matches(r"^[ \t\r\n\x0c]*$")).emit(c)

QUERY = query(
    arm0(),
    unless = arm1(),
    suppress = suppress(["EXE005"]),
)
