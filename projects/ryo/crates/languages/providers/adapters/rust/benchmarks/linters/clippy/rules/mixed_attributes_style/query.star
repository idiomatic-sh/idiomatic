def arm0():
    head = child(["comment", "attr"])
    a = child("attr")
    c = child("attr")
    b = child("attr")
    return select.ast("fn").has(head.first(), a.no(child("bang")), child("block-expr").has(child("stmt-list").has(c.has(child("bang")), b.has(child("bang")).last()))).no(parent(["assoc-item-list", "extern-item-list"])).has(a.decoration_target.is_(c.decoration_target)).emit(head).span(head, b)

def arm1():
    head = child(["comment", "attr"])
    b = child("comment", matches = r"^(?://!|/\*!)")
    return select.ast("fn").has(head.first(), child("comment", matches = r"^(?:///|/\*\*)"), child("block-expr").has(child("stmt-list").has(b.last()))).no(parent(["assoc-item-list", "extern-item-list"])).emit(head).span(head, b)

def arm2():
    head = child(["comment", "attr"])
    a = child("attr")
    c = child("attr")
    b = child("attr")
    return select.ast(["module", "trait", "extern-block", "impl"]).has(head.first(), a.no(child("bang")), child(["item-list", "assoc-item-list", "extern-item-list"]).has(c.has(child("bang")), b.has(child("bang")).last())).no(parent(["assoc-item-list", "extern-item-list"])).has(a.decoration_target.is_(c.decoration_target)).emit(head).span(head, b)

def arm3():
    head = child(["comment", "attr"])
    b = child("comment", matches = r"^(?://!|/\*!)")
    return select.ast(["module", "trait", "extern-block", "impl"]).has(head.first(), child("comment", matches = r"^(?:///|/\*\*)"), child(["item-list", "assoc-item-list", "extern-item-list"]).has(b.last())).no(parent(["assoc-item-list", "extern-item-list"])).emit(head).span(head, b)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress_scoped("clippy::mixed_attributes_style,clippy::style,clippy::all"),
)
