def arm0(branch):
    c = select.glob("crates/**").ast("comment", matches = r"(?:(?i:(?:^|[^a-zA-Z0-9])(?:python|rust)(?:$|[^a-zA-Z0-9]))|(?:^|[^a-zA-Z0-9])Go(?:$|[^a-zA-Z0-9])|JavaScript)")
    base = c.has(c.text.matches(not_(r"^/+[ \t]*tastemaker-ignore\\[[^\]\s]+\\]:")))
    if branch == 0:
        return base.has(c.file.glob(not_("**/languages/**")))
    else:
        return base.has(c.file.glob("**/src/**/languages/**"))

def arm1(branch):
    s = select.glob("crates/**").ast("string", matches = r"(?:(?i:(?:^|[^a-zA-Z0-9])(?:python|rust|go)(?:$|[^a-zA-Z0-9]))|JavaScript)")
    base = s
    if branch == 0:
        return base.has(s.file.glob(not_("**/languages/**")))
    else:
        return base.has(s.file.glob("**/src/**/languages/**"))

def arm2(branch):
    l = select.glob(["**/src/domain/**", "**/src/application/**", "**/src/inbound/**", "src/domain/**", "src/application/**", "src/inbound/**"]).ast("literal")
    s = child("string")
    base = l.has(s).has(l.string_decoded.is_(not_(".git")), l.string_decoded.matches(r"^\.[a-z][a-z0-9]{1,3}$"))
    if branch == 0:
        return base.has(l.file.glob(not_("**/languages/**"))).emit(s)
    else:
        return base.has(l.file.glob("**/src/**/languages/**")).emit(s)

def arm3(branch):
    l = select.glob(["src/**", "**/src/**"], exclude = ["**/*_test.*", "**/tests/**", "**/fixtures/**", "**/fixtures.*", "**/benches/**"]).ast("literal")
    s = child("string")
    base = l.has(s).no(ancestor("source-file").has(child("attr").has(child("bang"), child("cfg-meta").has(child("cfg-atom").has(child("ident", text = "test")).no(child("eq")))))).has(l.string_decoded.matches(not_(r"^[^/]+_test\.[^/]+$")), l.string_decoded.matches(r"(?:\.(?:rs|py|tsx?|js|go)(?:$|[^a-zA-Z0-9_])|Cargo\.(?:toml|lock)|crate::|go\.(?:mod|sum)(?:$|[^a-zA-Z0-9_])|package\.json|pyproject\.toml)"))
    if branch == 0:
        return base.has(l.file.glob(not_("**/languages/**"))).emit(s)
    else:
        return base.has(l.file.glob("**/src/**/languages/**")).emit(s)

QUERY = query(
    [arm0(branch) for branch in range(2)] + [arm1(branch) for branch in range(2)] + [arm2(branch) for branch in range(2)] + [arm3(branch) for branch in range(2)],
)
