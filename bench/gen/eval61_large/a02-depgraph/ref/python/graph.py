def missing(g):
    for name in sorted(g):
        for d in g[name]:
            if d not in g:
                return d, name
    return None


def find_cycle(g, roots):
    state = {}
    path = []

    def dfs(n):
        state[n] = 1
        path.append(n)
        for d in g[n]:
            s = state.get(d, 0)
            if s == 1:
                return path[path.index(d):] + [d]
            if s == 0:
                found = dfs(d)
                if found:
                    return found
        state[n] = 2
        path.pop()
        return None

    for r in roots:
        if state.get(r, 0) == 0:
            found = dfs(r)
            if found:
                return found
    return None


def install_order(g, target):
    need = set()
    stack = [target]
    while stack:
        n = stack.pop()
        if n not in need:
            need.add(n)
            stack.extend(g[n])
    done = []
    while len(done) < len(need):
        done.append(min(n for n in need if n not in done and all(d in done for d in g[n])))
    return done


def rdeps(g, pkg):
    found = set()
    changed = True
    while changed:
        changed = False
        for name, deps in g.items():
            if name not in found and any(d == pkg or d in found for d in deps):
                found.add(name)
                changed = True
    return sorted(found)
