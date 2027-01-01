SUPPRESS_NAME = "clippy::just_underscores_and_digits,clippy::style,clippy::all"
IDENT_RE = r"^(?:r#)?_[0-9_]+$"

def arm0():
    n = select.ast("ident", matches = IDENT_RE)
    p = ancestor(not_("ident-pat"))
    q = field("pat")
    body = child("block-expr")
    return n.has(
        parent("name").has(
            parent("ident-pat").has(
                p.has(
                    parent(["let-stmt", "match-arm"]).has(
                        q,
                        nearest(["fn", "const", "static"]).has(child("param-list").first(), body.first()),
                    ).no(ancestor("trait")),
                ).no(child("at")),
            ).no(ancestor("or-pat")),
        ),
    ).has(p.start.is_(q.start)).emit(n).suppress(suppress_scoped(SUPPRESS_NAME, scope = body))

def arm1():
    n = select.ast("ident", matches = IDENT_RE)
    p = ancestor(not_("ident-pat"))
    q = field("pat")
    owner = nearest(["fn", "closure-expr"])
    return n.has(
        parent("name").has(
            parent("ident-pat").has(
                p.has(
                    parent("param").has(
                        q,
                        owner.has(child("block-expr").first(), child("fn-kw").first()),
                    ).no(ancestor("trait")),
                ).no(child("at")),
            ).no(ancestor("or-pat")),
        ),
    ).has(p.start.is_(q.start)).emit(n).suppress(suppress_scoped(SUPPRESS_NAME, scope = owner))

def arm2():
    n = select.ast("ident", matches = IDENT_RE)
    me = parent("ident-pat")
    q = field("pat")
    body = child("block-expr")
    return n.has(
        parent("name").has(
            me.has(
                parent(["let-stmt", "match-arm"]).has(
                    q,
                    nearest(["fn", "const", "static"]).has(child("param-list").first(), body.first()),
                ).no(ancestor("trait")),
            ),
        ),
    ).has(me.start.is_(q.start)).emit(n).suppress(suppress_scoped(SUPPRESS_NAME, scope = body))

def arm3():
    n = select.ast("ident", matches = IDENT_RE)
    me = parent("ident-pat")
    q = field("pat")
    owner = nearest(["fn", "closure-expr"])
    return n.has(
        parent("name").has(
            me.has(
                parent("param").has(
                    q,
                    owner.has(child("block-expr").first(), child("fn-kw").first()),
                ).no(ancestor("trait")),
            ),
        ),
    ).has(me.start.is_(q.start)).emit(n).suppress(suppress_scoped(SUPPRESS_NAME, scope = owner))

def arm4():
    n = select.ast("ident", matches = IDENT_RE)
    first_pat = child().first()
    body = child("block-expr")
    return n.has(
        parent("name").has(
            parent("ident-pat").has(
                ancestor("or-pat").has(
                    first_pat,
                    parent(["let-stmt", "match-arm"]).has(
                        nearest(["fn", "const", "static"]).has(child("param-list").first(), body.first()),
                    ).no(ancestor("trait")),
                ),
            ),
        ),
    ).has(
        n.start.is_(ge(first_pat.start)),
        n.end.is_(le(first_pat.end)),
    ).emit(n).suppress(suppress_scoped(SUPPRESS_NAME, scope = body))

def arm5():
    n = select.ast("ident", matches = IDENT_RE)
    first_pat = child().first()
    body = child("block-expr")
    return n.has(
        parent("name").has(
            parent("ident-pat").has(
                ancestor("or-pat").has(
                    first_pat,
                    parent("paren-pat").has(
                        parent(["let-stmt", "match-arm"]).has(
                            nearest(["fn", "const", "static"]).has(child("param-list").first(), body.first()),
                        ).no(ancestor("trait")),
                    ),
                ),
            ),
        ),
    ).has(
        n.start.is_(ge(first_pat.start)),
        n.end.is_(le(first_pat.end)),
    ).emit(n).suppress(suppress_scoped(SUPPRESS_NAME, scope = body))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
    ],
)
