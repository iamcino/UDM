"""Which Rust tests does a changed file concern?

Three groups, and nothing further away:
  - the tests inside the changed module (and in its parent, if it is private),
  - the tests of every module that names it directly, in any crate,
  - the integration tests that name it, carry its name (`media` is in
    media_task.rs) or start the program it is in.

A .slint file concerns the Rust modules that name what it exports, or what the
nearest screen built from it exports. A picture or data file concerns whoever
names the file. None of this is a list to maintain: it is read from the
sources. A file nobody names selects everything in its crate.
"""

import functools
import re
from pathlib import Path

# directory -> name in Rust paths
CRATES = {"core": "usagi", "host": "udm_host", "cli": "udm_cli", "gui": "udm_gui"}
GENERATED = "crates/gui/src/slint_generated.rs"
ALL = True
COMMENT = re.compile(r"//[^\n]*")


def expand_use(tree):
    """'a::{b, c::{d, self}}' -> ['a::b', 'a::c::d', 'a::c']"""
    tree = tree.strip()
    brace = tree.find("{")
    if brace < 0:
        return [re.sub(r"\s+as\s+\w+$", "", tree)] if tree else []
    head, body = tree[:brace], tree[brace + 1:tree.rfind("}")]
    parts, depth, start = [], 0, 0
    for at, char in enumerate(body):
        depth += (char == "{") - (char == "}")
        if char == "," and depth == 0:
            parts.append(body[start:at])
            start = at + 1
    parts.append(body[start:])
    names = [head + name for part in parts for name in expand_use(part)]
    return [name[:-6] if name.endswith("::self") else name for name in names]


class Sources:
    def __init__(self, root):
        self.root = Path(root)
        self.text = {}      # path -> text, for .rs and .slint
        self.module = {}    # source file -> (crate, "a", "b")
        self.file = {}      # the reverse
        self.tests = []     # integration test files
        for path in sorted((self.root / "crates").rglob("*")):
            name = path.relative_to(self.root).as_posix()
            if path.suffix not in (".rs", ".slint") or name == GENERATED:
                continue
            match = re.match(r"crates/(\w+)/(src|tests)/(.+)\.rs$", name)
            if path.suffix == ".rs" and not match:
                continue
            self.text[name] = path.read_text(encoding="utf-8")
            if match and match.group(2) == "src":
                parts = match.group(3).split("/")
                if parts[-1] in ("mod", "lib", "main"):
                    parts.pop()
                self.module[name] = (CRATES[match.group(1)], *parts)
            elif match and "/" not in match.group(3):
                self.tests.append(name)
        # `#[path = "x.rs"] mod y;` puts a file somewhere else in the tree
        for name, module in list(self.module.items()):
            for other, inner in re.findall(
                r'#\[path = "([\w/.]+)"\]\s*(?:pub(?:\([^)]*\))? )?mod (\w+);', self.text[name]
            ):
                target = (Path(name).parent / other).as_posix()
                if target in self.module:
                    self.module[target] = (*module, inner)
        # host has both lib.rs and main.rs: the library is what others name
        for name, module in self.module.items():
            if module not in self.file or name.endswith("/lib.rs"):
                self.file[module] = name
        self.uses = {name: self._uses(name) for name in self.text if name.endswith(".rs")}

    def _resolve(self, path, seen=()):
        """A Rust path -> the files of the modules it goes through."""
        for size in range(len(path), 0, -1):
            name = self.file.get(tuple(path[:size]))
            if not name:
                continue
            if size == len(path):
                return {name}
            # the app's root also holds the generated screens: only what its
            # own text defines counts as using it
            if size == 1 and not re.search(
                rf"\b(?:fn|struct|enum|trait|type|const|static|mod|use)\b[^;\n]*\b{re.escape(path[1])}\b",
                self.text[name],
            ):
                return set()
            # `pub use child::Name` in a parent module
            item, found = path[size], {name}
            for tree in re.findall(r"^pub(?:\([^)]*\))? use ([^;]+);", self.text[name], re.M):
                for full in expand_use(tree):
                    parts = full.split("::")
                    if parts[-1] != item or (name, item) in seen:
                        continue
                    base = path[:1] if parts[0] == "crate" else path[:size]
                    parts = [p for p in parts if p not in ("crate", "self")]
                    found = self._resolve((*base, *parts), (*seen, (name, item)))
            return found
        return set()

    def _uses(self, name):
        text = COMMENT.sub("", self.text[name])
        here = self.module.get(name, ())
        trees = re.findall(r"\buse ([^;]+);", text)
        paths = [p for tree in trees for p in expand_use(re.sub(r"\s+", " ", tree))]
        paths += re.findall(r"(?<![\w:])\w+(?:::\w+)+", text)
        found = set()
        for path in paths:
            parts = path.replace(" ", "").split("::")
            if parts[0] in CRATES.values():
                found |= self._resolve(tuple(parts))
            elif here and parts[0] == "crate":
                found |= self._resolve((here[0], *parts[1:]))
            elif here and parts[0] == "super":
                # inside `mod tests` the first super is the file itself
                for up in (here, here[:-1]):
                    rest = parts[1:]
                    while rest and rest[0] == "super":
                        up, rest = up[:-1], rest[1:]
                    if up and rest and (*up, rest[0]) in self.file:
                        found |= self._resolve((*up, *rest))
            elif here and (*here, parts[0]) in self.file:
                found |= self._resolve((*here, *parts))
        return found - {name}

    # --------------------------------------------------------- the question

    def concerned(self, changed):
        """changed files -> (source files, integration tests), or ALL"""
        direct, reached = set(), set()
        for path in changed:
            if path in self.module:
                direct.add(path)
            elif path in self.tests:
                reached.add(path)
            elif path == GENERATED:
                # rebuilt from the .slint files, which speak for themselves
                if not any(p.endswith(".slint") for p in changed):
                    return ALL
            else:
                names = (self._named_by_slint if path.endswith(".slint") else self._naming)(path)
                if not names:
                    return ALL
                reached |= names
        # What a private module does shows in its parent
        todo = list(direct)
        while todo:
            module = self.module[todo.pop()]
            parent = self.file.get(module[:-1])
            if len(module) > 2 and parent and parent not in direct and not re.search(
                rf"^pub mod {module[-1]};", self.text[parent], re.M
            ):
                direct.add(parent)
                todo.append(parent)
        for name, uses in self.uses.items():
            if uses & direct or any(self._mentions(name, path) for path in direct):
                reached.add(name)
        reached |= direct
        return {n for n in reached if n in self.module}, {n for n in reached if n in self.tests}

    def _mentions(self, name, path):
        """An integration test that reads this source file as text, is named
        after its module, or starts the program it belongs to."""
        if name not in self.tests:
            return False
        crate, source = re.match(r"(crates/\w+/)(.+)", path).groups()
        text, module = self.text[name], self.module[path]
        return (
            source in text
            or len(module) > 1 and module[-1] in Path(name).stem.split("_")
            or name.startswith(crate) and "CARGO_BIN_EXE" in text
        )

    def _naming(self, path):
        """Rust files that name this file, or the nearest folder that is
        named. A name in a .slint file leads to the screens built from it."""
        crate = "/".join(path.split("/")[:2]) + "/"
        *folders, file = path[len(crate):].split("/")
        words = [file]
        if folders[:1] == ["tests"]:
            # helpers are named as modules: `mod common;`
            words = ([] if file == "mod.rs" else [file, file.split(".")[0]]) + folders[:0:-1]
        else:
            words += ["/".join(folders[:size]) for size in range(len(folders), 1, -1)]
        for word in words:
            named = re.compile(rf"(?<![\w.]){re.escape(word)}(?!\w)")
            by = {n for n, text in self.text.items() if n.startswith(crate) and named.search(COMMENT.sub("", text))}
            by.discard(path)
            if folders[:1] == ["tests"]:
                found = by & set(self.tests)
            else:
                found = {n for n in by if n in self.module or n in self.tests}
                for screen in by:
                    if screen.endswith(".slint"):
                        found |= self._named_by_slint(screen)
            if found:
                return found
        return set()

    def _named_by_slint(self, path):
        """Rust files that name an export of this .slint file, else of the
        files that import it, and so on up to a window."""
        level, seen = {path}, set()
        while level:
            names = {
                name for file in level for name in re.findall(
                    r"^\s*export (?:global|struct|enum|component) (\w+)", self.text[file], re.M)
            }
            found = {
                n for n in self.module if n.startswith("crates/gui/")
                and names & set(re.findall(r"\w+", self.text[n]))
            }
            if found:
                return found
            seen |= level
            level = {
                n for n, text in self.text.items() if n.endswith(".slint") and n not in seen
                for imported in re.findall(r'from "([^"]+)"', text)
                if (self.root / n).parent.joinpath(imported).resolve()
                in {(self.root / f).resolve() for f in level}
            }
        return set()

    def filters(self, files):
        """Test name prefixes of these source files that have tests."""
        out = set()
        for name in files:
            if not re.search(r"#\[(?:\w+::)?test\b", self.text[name]):
                continue
            module = self.module[name][1:]
            if module:
                out.add("::".join(module) + "::")
            else:
                out |= {m + "::" for m in re.findall(r"^mod (\w+) \{", self.text[name], re.M)}
        # a:: already selects a::b::
        return sorted(f for f in out if not any(f != g and f.startswith(g) for g in out))


@functools.lru_cache
def sources_of(root):
    return Sources(root)


def select(root, changed):
    """(unit test filters, integration test names) for the engine side and for
    the app; ALL instead of a list means every test."""
    sources = sources_of(root)
    plan = {}
    app = [p for p in changed if p.startswith("crates/gui/")]
    engine = [p for p in changed if p not in app]
    from_engine = sources.concerned(engine) if engine else (set(), set())
    from_app = sources.concerned(app) if app else (set(), set())
    for side, wanted in (("engine", ("core", "host", "cli")), ("gui", ("gui",))):
        prefixes = tuple(f"crates/{crate}/" for crate in wanted)
        if from_engine is ALL or side == "gui" and from_app is ALL:
            plan[side] = {"unit": ALL, "tests": ALL}
            continue
        files, tests = from_engine if from_app is ALL else (
            from_engine[0] | from_app[0], from_engine[1] | from_app[1])
        plan[side] = {
            "unit": sources.filters(f for f in files if f.startswith(prefixes)),
            "tests": sorted(Path(t).stem for t in tests if t.startswith(prefixes)),
        }
    return plan
