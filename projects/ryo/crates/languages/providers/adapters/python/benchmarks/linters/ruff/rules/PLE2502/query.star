load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    l = select.line(matches = r"[\x{202A}\x{202B}\x{202C}\x{202D}\x{202E}\x{2066}\x{2067}\x{2068}\x{2069}\x{200F}\x{061C}]")
    return l.span(l.start, l.next_line)

QUERY = query(
    arm0(),
    suppress = suppress(["PLE2502"]),
)
