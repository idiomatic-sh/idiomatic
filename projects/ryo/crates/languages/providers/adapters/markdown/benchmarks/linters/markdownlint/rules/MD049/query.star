load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    e = select.ast("emphasis")
    d = child("emphasis-delim")
    prv = prev("text", end = e.start)
    nxt = next("text", start = e.end)
    return e.has(d).no(prv.has(prv.static_name.matches(r"[A-Za-z0-9_]$")), nxt.has(nxt.static_name.matches(r"^[A-Za-z0-9_]"))).has(d.text.is_(not_(first_in_file(d.text)))).emit(d)

QUERY = query(
    arm0(),
    suppress = suppress(["MD049", "emphasis-style"]),
)
