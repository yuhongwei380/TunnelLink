// Patch only the checked-out, pinned engine. Preserve the original OptionList
// for non-participating sessions and the existing tunnel teardown actions.
export function routingPatch(header) {
  const replace = (key, change) => {
    if (header.split(key).length !== 2)
      throw Error('Unexpected OpenVPN routing builder layout: ' + key);
    header = header.replace(key, () => change);
  };
  const arg =
    'const OptionList &opt,\n                                  const EmulateExcludeRouteFactory *eer_factory,';
  replace(arg, arg.replace('&opt,', '&input,'));
  replace(
    '        // if eer_factory is defined, we must emulate exclude routes',
    String.raw`        const char *mode = std::getenv("TUNNEL_LINK_ROUTING_V2");
        const bool split = mode && !quiet;
        const bool local_default = mode && std::string(mode) == "include-only";
        OptionList managed;
        if (mode)
        {
            if (input.exists("block-outside-dns"))
                throw tun_prop_error("Split DNS conflicts with block-outside-dns");
            for (const auto &o : input)
            {
                if (o.empty())
                    continue;
                if (o.ref(0) == "redirect-gateway")
                {
                    for (size_t i = 1; i < o.size(); ++i)
                        if (o.ref(i) == "block-local")
                            throw tun_prop_error("Split routing conflicts with block-local");
                    continue;
                }
                managed.add_item(o);
            }
            if (!local_default)
                managed.add_item(Option("redirect-gateway", "def1", "bypass-dhcp", "ipv6"));
        }
        const OptionList &opt = mode ? managed : input;`,
  );
  const add =
    '        bool dns_option_added = add_dns_options(tb, opt, quiet, config.dhcp_search_domains_as_split_domains);';
  replace(
    add,
    add +
      String.raw`
        if (mode)
        {
            DnsOptionsParser upstream(opt, config.dhcp_search_domains_as_split_domains);
            DnsOptions resolver;
            resolver.search_domains = upstream.search_domains;
            const char *bound = std::getenv("TUNNEL_LINK_RESOLVER");
            const std::string listener = bound ? bound : "127.0.0.1";
            if (listener != "127.0.0.1" && listener != "127.0.0.2" &&
                listener != "127.0.0.3" && listener != "127.0.0.4")
                throw tun_prop_error("Invalid split DNS loopback");
            resolver.servers[0].addresses.emplace_back(DnsAddress(listener));
            std::string suffixes;
            const auto suffix = [&](const std::string &name) {
                if (name.find_first_not_of("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789._-") == std::string::npos)
                    suffixes += "," + name;
            };
            for (const auto &d : upstream.search_domains)
                suffix(d.domain);
            for (const auto &entry : upstream.servers)
            {
                const auto &server = entry.second;
                if (server.transport == DnsServer::Transport::HTTPS || server.transport == DnsServer::Transport::TLS || server.dnssec == DnsServer::Security::Yes)
                    throw tun_prop_error("Split DNS cannot downgrade encrypted DNS or required DNSSEC");
                for (const auto &d : server.domains)
                    suffix(d.domain);
            }
            if (!tb->tun_builder_set_dns_options(resolver))
                throw tun_prop_error("Cannot configure local split DNS");
            dns_option_added = true;
            if (split && state)
            {
                const char *session = std::getenv("TUNNEL_LINK_DNS_V1");
                const auto ip = [](const IP::Addr &addr) { return addr.defined() ? addr.to_string() : std::string(); };
                if (session)
                    std::fprintf(stderr, "\nTL-NET/2 %s %s,%s,%s,%s,%s%s\n", session,
                        ip(state->vpn_ip4_addr).c_str(), ip(state->vpn_ip4_gw).c_str(),
                        ip(state->vpn_ip6_addr).c_str(), ip(state->vpn_ip6_gw).c_str(),
                        ip(server_addr).c_str(), suffixes.c_str());
            }
        }`,
  );
  const route = '        const std::string addr_str = addr.to_string();\n        if (eer)';
  replace(
    route,
    String.raw`        const std::string addr_str = addr.to_string();
        if (add && prefix_length > 0 && std::getenv("TUNNEL_LINK_ROUTING_V2"))
        {
            const char *session = std::getenv("TUNNEL_LINK_DNS_V1");
            if (session)
                std::fprintf(stderr, "\nTL-PREFIX/2 %s %s/%d\n", session, addr_str.c_str(), prefix_length);
        }
        if (eer)`,
  );
  return header;
}
