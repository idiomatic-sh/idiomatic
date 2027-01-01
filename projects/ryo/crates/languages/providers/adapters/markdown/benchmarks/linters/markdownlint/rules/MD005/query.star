load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    first_li = child("list-item")
    first_m = child("bullet-marker")
    li = child("list-item")
    m = child("bullet-marker")
    return select.ast("list").has(first_li.has(first_m.first()).first(), li.has(m.first())).has(first_li.field_index.is_(0), m.column.is_(not_(first_m.column))).emit(li)

def arm1():
    first_li = child("list-item")
    first_m = child("ordered-marker")
    li = child("list-item")
    m = child("ordered-marker")
    return select.ast("list").has(first_li.has(first_m.first()).first(), li.has(m.first())).has(first_li.field_index.is_(0), m.column.is_(not_(first_m.column)), (m.column + (m.end - m.start)).is_(not_((first_m.column + (first_m.end - first_m.start))))).emit(li)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["MD005", "list-indent"]),
)
