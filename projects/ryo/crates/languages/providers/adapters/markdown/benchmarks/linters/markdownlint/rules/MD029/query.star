load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    l = select.ast("list", op = [".", ")"], numeric_value = 1)
    second = next("list-item", numeric_value = 1)
    li = child("list-item", numeric_value = not_(1))
    return l.has(child("list-item").is_first().has(second).first(), li).emit(li)

def arm1():
    l = select.ast("list", op = [".", ")"])
    second = next("list-item", numeric_value = not_(1))
    li = child("list-item")
    return l.has(child("list-item").is_first().has(second).first(), li).has(
        li.numeric_value.is_(not_((l.numeric_value + li.field_index))),
    ).emit(li)

def arm2():
    l = select.ast("list", op = [".", ")"], numeric_value = not_(1))
    second = next("list-item")
    li = child("list-item")
    return l.has(child("list-item").is_first().has(second).first(), li).has(
        li.numeric_value.is_(not_((l.numeric_value + li.field_index))),
    ).emit(li)

QUERY = query(
    [arm0(), arm1(), arm2()],
    suppress = suppress(["MD029", "ol-prefix"]),
)
