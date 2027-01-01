def arm0():
    u = select.ast("use-tree")
    p = child("path")
    return u.has(p.has(child("path-segment").has(child("name-ref").has(child("ident", text = ["Instant", "SystemTime"]))), field("qualifier", "path").has(child("path-segment").has(child("name-ref").has(child("ident", text = "time"))), field("qualifier", "path").has(child("path-segment").has(child("name-ref").has(child("ident", text = "std"))))))).has(u.file.is_(not_("src/collector.rs"))).emit(p)

def arm1():
    u = select.ast("use-tree")
    p = child("path")
    return u.has(p.has(child("path-segment").has(child("name-ref").has(child("ident", text = "SystemTime"))), field("qualifier", "path").has(child("path-segment").has(child("name-ref").has(child("ident", text = "time"))), field("qualifier", "path").has(child("path-segment").has(child("name-ref").has(child("ident", text = "std"))))))).has(u.file.is_("src/collector.rs")).emit(p)

def arm2():
    u = select.ast("use-tree")
    p = child("path")
    return u.has(p.has(field("qualifier", "path").has(child("path-segment").has(child("name-ref").has(child("ident", text = ["cpu_time", "rayon"])))))).has(u.file.is_(not_("src/collector.rs"))).emit(p)

def arm3():
    u = select.ast("use-tree")
    p = child("path")
    return u.has(p.has(child("path-segment").has(child("name-ref").has(child("ident", text = not_("ThreadTime")))), field("qualifier", "path").has(child("path-segment").has(child("name-ref").has(child("ident", text = "cpu_time")))))).has(u.file.is_("src/collector.rs")).emit(p)

def arm4(branch):
    p = select.ast("path")
    base = p.no(parent("path"), ancestor("use")).has(p.file.is_(not_("src/collector.rs")))
    if branch == 0:
        return base.has(p.qualified_name.is_(["std::time::Instant", "std::time::SystemTime"]))
    elif branch == 1:
        return base.has(p.qualified_name.starts_with("cpu_time::"))
    else:
        return base.has(p.qualified_name.starts_with("rayon::"))

QUERY = query([arm0(), arm1(), arm2(), arm3()] + [arm4(branch) for branch in range(3)])
