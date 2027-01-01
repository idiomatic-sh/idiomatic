load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = select.ast("comment", matches = r"^#!")
    ws = child(["whitespace", "nl"], matches = r"^[ \t\r\n\x0c]+$")
    return c.has(parent("module").has(ws.first())).has(ws.start.is_(0), c.start.is_(gt(0)), between(ws, c).matches(r"^[ \t\r\n\x0c]*$")).emit(ws).span(ws.start, c.start)

QUERY = query(
    arm0(),
    suppress = suppress(["EXE004"]),
)
