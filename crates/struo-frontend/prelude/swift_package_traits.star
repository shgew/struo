def _xcode_swift_package_resolved_traits(package_infos, root_identities = None):
    packages = {package["identity"].lower(): package for package in package_infos}
    dependencies = {}
    referenced = {}
    budget = len(packages) + 1
    for identity, package in packages.items():
        entries = []
        budget += len(package["info"].get("traits") or [])
        for dependency in package["info"].get("dependencies") or []:
            for kind in ["sourceControl", "fileSystem", "registry"]:
                for entry in dependency.get(kind) or []:
                    dependency_identity = (entry.get("identity") or "").lower()
                    if dependency_identity not in packages:
                        continue
                    requests = entry.get("traits")
                    if requests == None:
                        requests = [{"name": "default"}]
                    entries.append((dependency_identity, requests))
                    referenced[dependency_identity] = True
                    budget += len(requests)
        dependencies[identity] = entries
    roots = [identity.lower() for identity in root_identities] if root_identities != None else [identity for identity in packages if identity not in referenced]
    enabled = {identity: {"default": True} if identity in roots else {} for identity in packages}
    # Each pass adds a trait or stops, including traits enabled across packages.
    for _ in range(budget):
        changed = False
        for identity, package in packages.items():
            active = enabled[identity]
            for declaration in package["info"].get("traits") or []:
                if declaration.get("name") not in active:
                    continue
                for trait in declaration.get("enabledTraits") or []:
                    if trait not in active:
                        active[trait] = True
                        changed = True
            for dependency_identity, requests in dependencies[identity]:
                for request in requests:
                    conditions = (request.get("condition") or {}).get("traits")
                    if conditions != None and not any([trait in active for trait in conditions]):
                        continue
                    trait = request.get("name") or ""
                    if trait and trait not in enabled[dependency_identity]:
                        enabled[dependency_identity][trait] = True
                        changed = True
        if not changed:
            return {identity: sorted([trait for trait in traits if trait != "default"]) for identity, traits in enabled.items()}
    fail("Swift package trait resolution did not converge")
