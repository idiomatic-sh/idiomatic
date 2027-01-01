load("python/ruff/noqa-directives.star", "suppress")

EMPTY_RE = r"^#[ \t\x0c]*$"

def arm0():
    c = select.ast("comment", matches = EMPTY_RE, line_head = True)
    adj = after("comment", matches = not_(EMPTY_RE), line_head = True)
    return c.has(parent("module"), adj.last()).has(adj.line.is_((c.line - 1)), adj.column.is_(c.column))

def arm1():
    c = select.ast("comment", matches = EMPTY_RE, line_head = True)
    adj = before("comment", matches = not_(EMPTY_RE), line_head = True)
    return c.has(parent("module"), adj.first()).has(adj.line.is_((c.line + 1)), adj.column.is_(c.column))

def arm2():
    c = select.ast("comment", matches = EMPTY_RE, line_head = True)
    mid = after("comment", matches = EMPTY_RE, line_head = True)
    adj = after("comment", matches = not_(EMPTY_RE), line_head = True)
    return c.has(parent("module"), mid.last(), adj.last()).has(mid.column.is_(c.column), adj.column.is_(c.column), mid.line.is_((c.line - 1)), adj.line.is_((c.line - 2)))

def arm3():
    c = select.ast("comment", matches = EMPTY_RE, line_head = True)
    mid = before("comment", matches = EMPTY_RE, line_head = True)
    adj = before("comment", matches = not_(EMPTY_RE), line_head = True)
    return c.has(parent("module"), mid.first(), adj.first()).has(mid.column.is_(c.column), adj.column.is_(c.column), mid.line.is_((c.line + 1)), adj.line.is_((c.line + 2)))

QUERY = query(
    select.ast("comment", matches = EMPTY_RE),
    unless = [arm0(), arm1(), arm2(), arm3()],
    suppress = suppress(["PLR2044"]),
)
