load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    t = select.ast("text-span", matches = r"^#{1,6}[^# \t\r\n]", line_head = True)
    return t.has(t.text.matches(not_(r"#\s*$")), parent("text").has(parent("paragraph")))

QUERY = query(
    arm0(),
    suppress = suppress(["MD018", "no-missing-space-atx"]),
)
