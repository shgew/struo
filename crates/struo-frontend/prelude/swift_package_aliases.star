def _swiftpm_alias_reach(roots, edges):
    reached = {root: 0 for root in roots}
    for _ in range(len(edges) + 1):
        changed = False
        for node, distance in list(reached.items()):
            for dependency, cost in edges.get(node) or []:
                next_distance = distance + cost
                if dependency not in reached or next_distance < reached[dependency]:
                    reached[dependency] = next_distance
                    changed = True
        if not changed:
            return reached
    fail("Swift package module alias reachability did not converge")

def _swiftpm_alias_graph(packages, resolved_traits, platform):
    modules = {}
    products = {}
    package_aliases = {}
    for package in packages:
        identity = package["identity"].lower()
        info = package["info"]
        package_aliases[identity] = _xcode_swift_package_dependency_aliases(info)
        for target in info.get("targets") or []:
            modules[(identity, target["name"])] = target
        for product in info.get("products") or []:
            products[(identity, product["name"])] = [(identity, name) for name in product.get("targets") or []]
        for target in info.get("targets") or []:
            if target.get("type") in ["test", "executable"]:
                products.setdefault((identity, target["name"]), [(identity, target["name"])])
    edges = {key: [] for key in modules}
    intra = {key: [] for key in modules}
    declarations = []
    for key, target in sorted(modules.items()):
        identity = key[0]
        for dependency in target.get("dependencies") or []:
            values = dependency.get("product") or dependency.get("target") or dependency.get("byName") or []
            condition = values[3] if dependency.get("product") and len(values) > 3 else (values[1] if not dependency.get("product") and len(values) > 1 else None)
            if not _xcode_package_condition_allows(condition, platform, resolved_traits.get(identity) or []):
                continue
            local = dependency.get("target") or dependency.get("byName")
            if local and (identity, local[0]) in modules:
                intra[key].append(((identity, local[0]), 0))
                edges[key].append(((identity, local[0]), 0))
                continue
            product = dependency.get("product") or dependency.get("byName")
            if not product:
                continue
            package_name = (product[1] or "").lower() if dependency.get("product") and len(product) > 1 else ""
            package_name = package_aliases[identity].get(package_name) or package_name
            matches = [(package_name, product[0])] if package_name else [p for p in products if p[1] == product[0] and p[0] != identity]
            if len(matches) != 1 or matches[0] not in products:
                if len(product) > 2 and product[2]:
                    fail("Swift package module aliases require an unambiguous selected product `" + product[0] + "`")
                continue
            product_key = matches[0]
            edges[key].extend([(module, 1) for module in products[product_key]])
            aliases = product[2] if dependency.get("product") and len(product) > 2 else None
            for old, new in sorted((aliases or {}).items()):
                declarations.append({"module": key, "product": product_key, "old": old, "new": new})
    if not declarations:
        return {"modules": modules, "declarations": []}
    intra_reach = {key: _swiftpm_alias_reach([key], intra) for key in modules}
    reach = {key: _swiftpm_alias_reach(direct, edges) for key, direct in products.items()}
    vending = {key: [product for product, direct in products.items() if any([key in intra_reach[module] for module in direct])] for key in modules}
    return {"modules": modules, "products": products, "edges": edges, "intra": intra_reach, "reach": reach, "vending": vending, "declarations": declarations}

def _swiftpm_alias_match(declaration, graph, links):
    matches = []
    fallback = []
    for key, distance in graph["reach"][declaration["product"]].items():
        if key[1] == declaration["old"]:
            (fallback if key in links else matches).append((distance, key, key[0]))
        for link in (links.get(key) or {}).values():
            if link["new"] == declaration["old"]:
                matches.append((distance, key, link["module"][0]))
    matches = matches or fallback
    if matches:
        distance = min([match[0] for match in matches])
        closest = _unique([match for match in matches if match[0] == distance])
        if len(closest) == 1:
            return closest[0][1:]
    return None

def _swiftpm_alias_declaration_order(declaration):
    return (declaration["depth"], declaration["module"], declaration["old"], declaration["new"])

def _swiftpm_alias_chains(graph):
    links = {}
    dependencies = {module[0]: {} for module in graph["modules"]}
    for module, edges in graph["edges"].items():
        for dependency, cost in edges:
            if cost:
                dependencies[module[0]][dependency[0]] = True
    order = {}
    for _ in range(len(dependencies) + 1):
        for identity in sorted(dependencies):
            if identity not in order and all([dependency in order for dependency in dependencies[identity]]):
                order[identity] = max([order[dependency] + 1 for dependency in dependencies[identity]] or [0])
    if len(order) != len(dependencies):
        fail("cyclic Swift package dependencies cannot be module-aliased")
    pending = sorted([dict(declaration, depth = order[declaration["module"][0]]) for declaration in graph["declarations"]], key = _swiftpm_alias_declaration_order)
    for _ in range(len(pending) + 1):
        remaining = []
        for declaration in pending:
            match = _swiftpm_alias_match(declaration, graph, links)
            if match == None:
                remaining.append(declaration)
                continue
            canonical, origin = match
            link = dict(declaration, previous = (origin, declaration["old"]))
            key = (declaration["module"][0], declaration["new"])
            registered = links.setdefault(canonical, {})
            existing = registered.get(key)
            if existing and existing["previous"] != link["previous"]:
                fail("conflicting Swift package module alias `" + declaration["new"] + "`")
            for other in registered.values():
                if other["previous"] == link["previous"] and other["module"][0] == key[0] and other["new"] != link["new"]:
                    fail("multiple Swift package module aliases for `" + declaration["old"] + "` in `" + key[0] + "`")
            registered[key] = link
        if len(remaining) == len(pending):
            break
        pending = remaining
    if pending:
        fail("unmatched or ambiguous Swift package module alias `" + pending[0]["old"] + "`")
    chains = {}
    for canonical, registered in links.items():
        continued = {link["previous"]: True for link in registered.values()}
        terminals = [key for key in registered if key not in continued]
        if not terminals:
            fail("cyclic Swift package module aliases for `" + canonical[1] + "`")
        chains[canonical] = []
        for terminal in terminals:
            chain = []
            key = terminal
            for _ in range(len(registered) + 1):
                link = registered.get(key)
                if link == None:
                    break
                if key in [entry[0] for entry in chain]:
                    fail("cyclic Swift package module alias `" + key[1] + "`")
                chain.append((key, link))
                key = link["previous"]
            chains[canonical].append(list(reversed(chain)))
    return chains

def _swiftpm_alias_candidates(candidates):
    unique = {}
    for candidate in candidates:
        chain = candidate["chain"]
        unique[(candidate["canonical"], chain[-1][0], chain[0][1]["module"] == chain[-1][1]["module"])] = candidate
    candidates = unique.values()
    result = []
    for canonical in _unique([candidate["canonical"] for candidate in candidates]):
        group = [candidate for candidate in candidates if candidate["canonical"] == canonical]
        continued = [candidate for candidate in group if candidate["chain"][0][1]["module"] != candidate["chain"][-1][1]["module"]]
        result.extend(continued or group)
    return result

def _swiftpm_alias_winner(module, name, candidates, graph, chains):
    self_renames = [candidate for candidate in candidates if candidate["canonical"] == module and name == module[1]]
    if self_renames:
        names = _unique([candidate["chain"][-1][1]["new"] for candidate in self_renames])
        if len(names) != 1:
            fail("divergent Swift package module alias chains for `" + module[1] + "` require separate compilation variants")
        return (names[0], False)
    vending = graph["vending"][module]
    if not vending or any([key[1] == name and key not in chains for product in vending for key in graph["reach"][product]]):
        return None
    own = [candidate for candidate in candidates if candidate["chain"][-1][1]["module"] == module]
    if len(own) > 1:
        return None
    if own and own[0]["chain"][0][1]["module"] != own[0]["chain"][-1][1]["module"]:
        return (own[0]["chain"][-1][1]["new"], False)
    distances = []
    for candidate in candidates:
        distance = [graph["reach"][product][candidate["canonical"]] for product in vending if candidate["canonical"] in graph["reach"][product]]
        if distance:
            distances.append((min(distance), candidate["chain"][-1][1]["new"]))
    if not distances:
        return None
    closest = min([entry[0] for entry in distances])
    winners = [entry for entry in distances if entry[0] == closest]
    return (winners[0][1], True) if len(winners) == 1 else None

def _swiftpm_module_alias_plan(packages, resolved_traits = {}, platform = "macos"):
    graph = _swiftpm_alias_graph(packages, resolved_traits, platform)
    if not graph["declarations"]:
        return {}
    chains = _swiftpm_alias_chains(graph)
    proposals = {key: {} for key in graph["modules"]}
    for canonical, alternatives in chains.items():
        for chain in alternatives:
            candidate = {"canonical": canonical, "chain": chain}
            for module in graph["modules"]:
                same_package = module[0] == canonical[0] and canonical in graph["intra"][module]
                cross_package = module[0] != canonical[0] and any([module in graph["products"][product] and canonical in graph["reach"][product] for product in graph["vending"][module]])
                if same_package or cross_package:
                    proposals[module].setdefault(canonical[1], []).append(candidate)
            for _, link in chain[:-1]:
                for product in graph["vending"][link["module"]]:
                    reachable = graph["reach"][product]
                    own = [distance for key, distance in reachable.items() if key[1] == link["old"] and key[0] == link["previous"][0]]
                    if own and any([key[1] == link["old"] and key[0] != link["previous"][0] and distance <= min(own) for key, distance in reachable.items()]):
                        proposals[link["module"]].setdefault(link["new"], []).append(candidate)
                        break
    pending = []
    direct = {}
    for module, by_name in sorted(proposals.items()):
        for name, raw_candidates in sorted(by_name.items()):
            candidates = _swiftpm_alias_candidates(raw_candidates)
            winner = _swiftpm_alias_winner(module, name, candidates, graph, chains)
            if winner:
                pending.append((module, name, winner, candidates))
            else:
                for candidate in candidates:
                    terminal = candidate["chain"][-1][1]
                    direct.setdefault(candidate["canonical"], []).append((module, candidate["canonical"][1], terminal["old"], terminal["new"]))
    plan = {key: {} for key in graph["modules"]}
    for module, name, winner, candidates in pending:
        dependencies = []
        for local in graph["intra"][module]:
            for dependency, cost in graph["edges"][local]:
                if cost:
                    dependencies.extend([key for key in graph["intra"][dependency] if key == dependency or (key, 0) in graph["edges"][dependency]])
        suppressed = winner[1] and any([reference[0] in dependencies and name in reference[1:] for candidate in candidates for reference in direct.get(candidate["canonical"]) or []])
        if not suppressed:
            plan[module][name] = winner[0]
    return plan
