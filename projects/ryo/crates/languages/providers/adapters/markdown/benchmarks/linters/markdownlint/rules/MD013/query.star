load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    l = select.line(outside = ["link-definition", "front-matter"], matches = r"^.{79,}\s")
    return l.has(l.text.matches(not_(r"^\s*(?:\[[^\]]*\]\([^)]*\)|<https?://[^>]+>)\s*$")))

QUERY = query(
    arm0(),
    suppress = suppress(["MD013", "line-length"]),
)
