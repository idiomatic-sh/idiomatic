def make_arm(is_raw):
    b = select.ast("ident", matches = r"^_[^_]")
    b_param = parent("param")
    owner = parent(["fn", "closure-expr"])
    pl = parent("param-list")
    a = contains("ident", starts_with = not_("_"))
    p = parent("ident-pat")
    p_param = parent("param")
    pl2 = parent("param-list")
    rhs = concat("r#", strip_prefix(b.text, "_")) if is_raw else strip_prefix(b.text, "_")
    return b.has(
        parent("name").has(
            parent("ident-pat").no(child("at")).has(
                b_param.has(
                    pl.has(
                        owner,
                        a.has(parent("name").has(p.no(child("at")).has(p_param.has(pl2)))),
                    ),
                ),
            ),
        ),
    ).has(
        a.text.is_(rhs),
        pl2.start.is_(pl.start),
        p_param.start.is_(lt(b_param.start)),
    ).emit(p).suppress(suppress_scoped("clippy::duplicate_underscore_argument,clippy::style,clippy::all", scope = owner))

QUERY = query([make_arm(False), make_arm(True)])
