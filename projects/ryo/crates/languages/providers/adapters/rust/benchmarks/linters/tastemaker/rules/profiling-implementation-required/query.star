SERVICE_GLOBS = ["src/**/service.rs", "**/src/**/service.rs", "src/service.rs", "**/src/service.rs"]

def arm0(branch):
    p = select.glob("crates/**").ast("path")
    base = p.no(parent("path"))
    if branch == 0:
        return base.has(p.qualified_name.is_(["std::time::Instant", "std::time::SystemTime"]))
    elif branch == 1:
        return base.has(p.qualified_name.starts_with("std::time::Instant::"))
    else:
        return base.has(p.qualified_name.starts_with("std::time::SystemTime::"))

def arm1():
    p = child("path")
    return select.glob("crates/**").ast("use-tree").has(p.has(child("path-segment").has(child("name-ref").has(child("ident", text = ["Instant", "SystemTime"]))), field("qualifier", "path").has(child("path-segment").has(child("name-ref").has(child("ident", text = "time"))), field("qualifier", "path").has(child("path-segment").has(child("name-ref").has(child("ident", text = "std"))))))).emit(p)

QUERY = query(
    [
        select.glob(SERVICE_GLOBS).ast("source-file").has(child("impl").has(child("for-kw"), field("trait", "path-type").has(contains("ident", ends_with = "ServicePort")))),
        select.glob(["src/**/*.rs", "**/src/**/*.rs"]).ast("ident", text = "_instruments"),
    ] + [arm0(branch) for branch in range(3)] + [arm1()],
    unless = select.glob(SERVICE_GLOBS).ast("source-file").has(contains("field-expr").has(child("name-ref").has(child("ident", text = "instruments")))),
)
