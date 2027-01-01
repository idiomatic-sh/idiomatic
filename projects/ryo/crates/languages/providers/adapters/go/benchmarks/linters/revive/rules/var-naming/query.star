load("go/revive/revive-directives.star", "suppress")

def arm0(branch):
    id = field("name", ["identifier", "type-identifier", "field-identifier"])
    base = select.ast(["var-spec", "const-spec", "function-declaration", "method-declaration", "type-spec", "type-alias", "parameter-declaration"]).has(id).has(id.text.is_(not_("_")), id.text.starts_with(not_("_C")), id.static_name.matches(r"[ACDEGHIJLQRSTUVX_]"))
    if branch == 0:
        return base.has(id.static_name.matches(r"_"), id.static_name.matches(not_(r"^(?:Test|Benchmark|Example|Fuzz)_"))).emit(id)
    elif branch == 1:
        return base.has(id.static_name.matches(r"_"), id.static_name.matches(r"(?:^|[a-z0-9])(?:Acl|Api|Ascii|Cpu|Css|Dns|Eof|Guid|Html|Http|Https|Id|Ip|Json|Lhs|Qps|Ram|Rhs|Rpc|Sla|Smtp|Sql|Ssh|Tcp|Tls|Ttl|Udp|Ui|Uid|Uuid|Uri|Url|Utf8|Vm|Xml|Xmpp|Xsrf|Xss)(?:[A-Z0-9]|$)")).emit(id)
    elif branch == 2:
        return base.has(id.static_name.matches(r"(?:^|[a-z0-9])(?:Acl|Api|Ascii|Cpu|Css|Dns|Eof|Guid|Html|Http|Https|Id|Ip|Json|Lhs|Qps|Ram|Rhs|Rpc|Sla|Smtp|Sql|Ssh|Tcp|Tls|Ttl|Udp|Ui|Uid|Uuid|Uri|Url|Utf8|Vm|Xml|Xmpp|Xsrf|Xss)(?:[A-Z0-9]|$)"), id.static_name.matches(not_(r"^(?:Test|Benchmark|Example|Fuzz)_"))).emit(id)
    else:
        return base.has(id.static_name.matches(r"(?:^|[a-z0-9])(?:Acl|Api|Ascii|Cpu|Css|Dns|Eof|Guid|Html|Http|Https|Id|Ip|Json|Lhs|Qps|Ram|Rhs|Rpc|Sla|Smtp|Sql|Ssh|Tcp|Tls|Ttl|Udp|Ui|Uid|Uuid|Uri|Url|Utf8|Vm|Xml|Xmpp|Xsrf|Xss)(?:[A-Z0-9]|$)"), id.static_name.matches(r"(?:^|[a-z0-9])(?:Acl|Api|Ascii|Cpu|Css|Dns|Eof|Guid|Html|Http|Https|Id|Ip|Json|Lhs|Qps|Ram|Rhs|Rpc|Sla|Smtp|Sql|Ssh|Tcp|Tls|Ttl|Udp|Ui|Uid|Uuid|Uri|Url|Utf8|Vm|Xml|Xmpp|Xsrf|Xss)(?:[A-Z0-9]|$)")).emit(id)

def arm1(branch):
    id = child("identifier")
    base = select.ast("short-var-declaration").has(field("left", "expression-list").has(id)).has(id.text.is_(not_("_")), id.static_name.matches(r"[ACDEGHIJLQRSTUVX_]"), id.binding_access.is_("declaration"))
    if branch == 0:
        return base.has(id.static_name.matches(r"_")).emit(id)
    else:
        return base.has(id.static_name.matches(r"(?:^|[a-z0-9])(?:Acl|Api|Ascii|Cpu|Css|Dns|Eof|Guid|Html|Http|Https|Id|Ip|Json|Lhs|Qps|Ram|Rhs|Rpc|Sla|Smtp|Sql|Ssh|Tcp|Tls|Ttl|Udp|Ui|Uid|Uuid|Uri|Url|Utf8|Vm|Xml|Xmpp|Xsrf|Xss)(?:[A-Z0-9]|$)")).emit(id)

def arm2(branch):
    id = field("name", "field-identifier")
    base = select.ast("field-declaration").has(id).has(id.text.is_(not_("_")), id.static_name.matches(r"[ACDEGHIJLQRSTUVX_]"))
    if branch == 0:
        return base.has(id.static_name.matches(r"_")).emit(id)
    else:
        return base.has(id.static_name.matches(r"(?:^|[a-z0-9])(?:Acl|Api|Ascii|Cpu|Css|Dns|Eof|Guid|Html|Http|Https|Id|Ip|Json|Lhs|Qps|Ram|Rhs|Rpc|Sla|Smtp|Sql|Ssh|Tcp|Tls|Ttl|Udp|Ui|Uid|Uuid|Uri|Url|Utf8|Vm|Xml|Xmpp|Xsrf|Xss)(?:[A-Z0-9]|$)")).emit(id)

QUERY = query(
    [arm0(branch) for branch in range(4)] + [arm1(branch) for branch in range(2)] + [arm2(branch) for branch in range(2)],
    suppress = suppress(["var-naming"]),
)
