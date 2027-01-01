load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    p = select.ast("paragraph")
    t = child("text-span")
    return p.has(child(["emphasis", "strong"]).has(child("text").has(t))).no(ancestor("blockquote"), ancestor("list-item")).count(child(), 1).has(p.line.is_(p.end_line), t.text.matches(not_(r"[.,;:!?。，；：！？]\s*$")))

QUERY = query(
    arm0(),
    suppress = suppress(["MD036", "no-emphasis-as-heading"]),
)
