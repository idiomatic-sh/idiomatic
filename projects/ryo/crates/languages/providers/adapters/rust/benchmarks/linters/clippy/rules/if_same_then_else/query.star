def no_let_cond(s):
    return s.no(field("condition", "let-expr"), field("condition").has(contains("let-expr")))

def match_pair(has_tail, is_else_if):
    t = field("then-branch", "block-expr")
    e = field("then-branch", "block-expr") if is_else_if else field("else-branch", "block-expr")
    t_sl = child("stmt-list").has(field("tail-expr")) if has_tail else child("stmt-list").no(field("tail-expr"))
    e_sl = child("stmt-list").has(field("tail-expr")) if has_tail else child("stmt-list").no(field("tail-expr"))
    e_branch = no_let_cond(field("else-branch", "if-expr").has(e.has(e_sl))) if is_else_if else e.has(e_sl)
    return no_let_cond(select.ast("if-expr").has(t.has(t_sl), e_branch)).has(t.expression_key.is_(e.expression_key)).emit(t)

def unless_tail_comment(t_has_extra, is_else_if):
    t = field("then-branch", "block-expr")
    e = field("then-branch", "block-expr") if is_else_if else field("else-branch", "block-expr")
    c = child("comment")
    t_tail = field("tail-expr")
    e_tail = field("tail-expr")
    if t_has_extra:
        t_sl = child("stmt-list").has(c, t_tail)
        e_sl = child("stmt-list").has(e_tail.no(after("comment", text = c.text)))
        e_branch = no_let_cond(field("else-branch", "if-expr").has(e.has(e_sl))) if is_else_if else e.has(e_sl)
        return no_let_cond(select.ast("if-expr").has(t.has(t_sl), e_branch)).has(
            t.expression_key.is_(e.expression_key),
            c.start.is_(lt(t_tail.start)),
        ).emit(t)
    t_sl = child("stmt-list").has(t_tail.no(after("comment", text = c.text)))
    e_sl = child("stmt-list").has(c, e_tail)
    e_branch = no_let_cond(field("else-branch", "if-expr").has(e.has(e_sl))) if is_else_if else e.has(e_sl)
    return no_let_cond(select.ast("if-expr").has(e_branch, t.has(t_sl))).has(
        t.expression_key.is_(e.expression_key),
        c.start.is_(lt(e_tail.start)),
    ).emit(t)

def unless_notail_comment(t_has_extra, is_else_if):
    t = field("then-branch", "block-expr")
    e = field("then-branch", "block-expr") if is_else_if else field("else-branch", "block-expr")
    c = child("comment")
    if t_has_extra:
        t_sl = child("stmt-list").has(c).no(field("tail-expr"))
        e_sl = child("stmt-list").no(field("tail-expr"), child("comment", text = c.text))
        e_branch = no_let_cond(field("else-branch", "if-expr").has(e.has(e_sl))) if is_else_if else e.has(e_sl)
        return no_let_cond(select.ast("if-expr").has(t.has(t_sl), e_branch)).has(t.expression_key.is_(e.expression_key)).emit(t)
    t_sl = child("stmt-list").no(field("tail-expr"), child("comment", text = c.text))
    e_sl = child("stmt-list").has(c).no(field("tail-expr"))
    e_branch = no_let_cond(field("else-branch", "if-expr").has(e.has(e_sl))) if is_else_if else e.has(e_sl)
    return no_let_cond(select.ast("if-expr").has(e_branch, t.has(t_sl))).has(t.expression_key.is_(e.expression_key)).emit(t)

QUERY = query(
    [
        match_pair(True, False),
        match_pair(True, True),
        match_pair(False, False),
        match_pair(False, True),
    ],
    unless = [
        unless_tail_comment(True, False),
        unless_tail_comment(False, False),
        unless_tail_comment(True, True),
        unless_tail_comment(False, True),
        unless_notail_comment(True, False),
        unless_notail_comment(False, False),
        unless_notail_comment(True, True),
        unless_notail_comment(False, True),
    ],
    suppress = suppress_scoped("clippy::if_same_then_else,clippy::style,clippy::all"),
)
