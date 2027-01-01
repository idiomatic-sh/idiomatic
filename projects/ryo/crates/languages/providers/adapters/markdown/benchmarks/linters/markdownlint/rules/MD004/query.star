load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    li = select.ast("list-item")
    return li.has(li.static_name.is_(["-", "*", "+"]), li.static_name.is_(not_(first_in_file(li.static_name))))

QUERY = query(
    arm0(),
    suppress = suppress(["MD004", "ul-style"]),
)
