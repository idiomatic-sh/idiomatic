load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    s = select.ast("strong")
    d = child("strong-delim")
    prv = prev("text", end = s.start)
    nxt = next("text", start = s.end)
    return s.has(d).no(prv.has(prv.static_name.matches(r"[A-Za-z0-9_]$")), nxt.has(nxt.static_name.matches(r"^[A-Za-z0-9_]"))).has(d.text.is_(not_(first_in_file(d.text)))).emit(d)

QUERY = query(
    arm0(),
    suppress = suppress(["MD050", "strong-style"]),
)
