load("markdown/vale/directives.star", "suppress")

def arm0():
    t = child("text")
    return select.ast("table-cell").has(ancestor("table-head"), t.has(t.static_name.matches(r"(?:[.:…]|\.\.\.)\s*$")).no(before()))

def arm1():
    t = child("text")
    return select.ast("table-cell").has(ancestor("table-head"), child("strong").has(t.has(t.static_name.matches(r"(?:[.:…]|\.\.\.)\s*$")).no(before())).no(before()))

def arm2():
    t = child("text")
    return select.ast("table-cell").has(ancestor("table-head"), child("emphasis").has(t.has(t.static_name.matches(r"(?:[.:…]|\.\.\.)\s*$")).no(before())).no(before()))

def arm3():
    t = child("text")
    return select.ast("table-cell").has(ancestor("table-head"), child("link").has(t.has(t.static_name.matches(r"(?:[.:…]|\.\.\.)\s*$")).no(before())).no(before()))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["Google.TableHeadingPunctuation"]),
)
