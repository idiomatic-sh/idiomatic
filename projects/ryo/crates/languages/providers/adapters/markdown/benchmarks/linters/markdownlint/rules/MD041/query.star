load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    h = select.ast("heading")
    return h.has(parent("document")).no(prior()).has(h.numeric_value.is_(not_(1)))

def arm1():
    h = select.ast("heading")
    fm = prior("front-matter")
    return h.has(parent("document"), fm).has(h.numeric_value.is_(not_(1)), fm.static_name.matches(not_(r"(?im)^\s*title\s*:")))

def arm2():
    fm = prior("front-matter")
    return select.ast(["paragraph", "blockquote", "list", "fenced-code-block", "indented-code-block", "thematic-break", "table"]).has(parent("document"), fm).has(fm.static_name.matches(not_(r"(?im)^\s*title\s*:")))

QUERY = query(
    [
        arm0(),
        select.ast(["paragraph", "blockquote", "list", "fenced-code-block", "indented-code-block", "thematic-break", "table"]).has(parent("document")).no(prior()),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["MD041", "first-line-heading", "first-line-h1"]),
)
