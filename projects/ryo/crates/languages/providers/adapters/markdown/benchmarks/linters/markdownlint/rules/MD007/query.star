load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    l = select.ast("list")
    li = child("list-item")
    m = child("bullet-marker")
    return l.has(li.has(m.first())).no(ancestor("blockquote"), ancestor("footnote-definition"), ancestor("list", static_name = not_(["-", "*", "+"]))).has(l.static_name.is_(["-", "*", "+"]), m.column.is_(not_(((ancestor_count(li, "list") + ancestor_count(li, "list")) - 1)))).emit(li)

QUERY = query(
    arm0(),
    suppress = suppress(["MD007", "ul-indent"]),
)
