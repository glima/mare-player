#!/usr/bin/env python3
"""Hold every function to a ceiling on its cyclomatic complexity.

rust-code-analysis-cli measures and has no threshold: it writes one JSON
file of numbers for each source file, and exits 0 whatever they are. This
reads those files and turns them into an exit status.

    rust-code-analysis-cli --metrics --paths src --output-format json --output OUT
    python3 tools/complexity/check.py OUT

A function's number is its own: what a closure or a function inside it
comes to is that one's, which is held to the ceiling in its own right.

The functions that are over the ceiling and are let be are listed in
`exempt.toml`, beside this file, each with why. An entry with nothing
left to excuse fails the check as a function over the ceiling does, so
the list says no more than is so.
"""

import argparse
import json
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path

# What radon grades C at the worst, and `pr-review` fails anything past.
CEILING = 20

EXEMPT = Path(__file__).with_name("exempt.toml")


@dataclass(frozen=True)
class Function:
    path: str
    line: int
    name: str
    complexity: int

    def __str__(self):
        return f"{self.complexity:4d}  {self.path}:{self.line} {self.name}"


@dataclass(frozen=True)
class Entry:
    path: str
    name: str
    why: str


def functions(unit):
    """The functions and closures of one file's metrics, each with its own
    cyclomatic complexity and the names of what it is inside of."""

    def inside(space, names):
        for inner in space["spaces"]:
            closure = inner["name"] in (None, "<anonymous>")
            named = names + ["{closure}" if closure else inner["name"]]
            if inner["kind"] == "function":
                # The sum is of the function and everything in it.
                whole = inner["metrics"]["cyclomatic"]["sum"]
                nested = sum(s["metrics"]["cyclomatic"]["sum"] for s in inner["spaces"])
                yield Function(unit["name"], inner["start_line"], "::".join(named), round(whole - nested))
            yield from inside(inner, named)

    yield from inside(unit, [])


def measured(directory):
    """Every function the metrics under `directory` are of, the most
    tangled first."""
    found = []
    for path in sorted(Path(directory).rglob("*.json")):
        found.extend(functions(json.loads(path.read_text(encoding="utf-8"))))
    return sorted(found, key=lambda f: (-f.complexity, f.path, f.line))


def exempt(path):
    """The entries of the list at `path`."""
    entries = []
    for said in tomllib.loads(Path(path).read_text(encoding="utf-8")).get("exempt", []):
        if set(said) != {"path", "name", "why"} or not all(isinstance(value, str) and value for value in said.values()):
            raise ValueError(f"an entry is a path, a name and a why, and no more: {said}")
        if any((known.path, known.name) == (said["path"], said["name"]) for known in entries):
            raise ValueError(f"{said['path']} {said['name']}: listed twice")
        entries.append(Entry(said["path"], said["name"], said["why"]))
    return entries


def check(found, entries, ceiling=CEILING):
    """The functions over the ceiling that are to come down; those that
    are over it and let be; and the entries that excuse nothing, each with
    why it doesn't."""
    listed = {(entry.path, entry.name) for entry in entries}
    over = [function for function in found if function.complexity > ceiling]
    wrong = [function for function in over if (function.path, function.name) not in listed]
    let_be = [function for function in over if (function.path, function.name) in listed]
    stale = []
    for entry in entries:
        named = [function.complexity for function in found if (function.path, function.name) == (entry.path, entry.name)]
        if not named:
            stale.append(f"{entry.path} {entry.name}: no function is called that there")
        elif max(named) <= ceiling:
            stale.append(f"{entry.path} {entry.name}: at {max(named)} it is within the ceiling")
    return wrong, let_be, stale


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("metrics", help="the directory rust-code-analysis-cli wrote its JSON to")
    parser.add_argument("--ceiling", type=int, default=CEILING, help=f"what a function is held to (default: {CEILING})")
    parser.add_argument("--exempt", default=EXEMPT, help="the list of those that are let be")
    parser.add_argument("--list", type=int, metavar="N", help="also list every function at N or above")
    args = parser.parse_args(argv)

    found = measured(args.metrics)
    if not found:
        print(f"complexity: no function was measured under {args.metrics}", file=sys.stderr)
        return 2
    try:
        entries = exempt(args.exempt)
    except (OSError, ValueError) as e:
        print(f"complexity: {args.exempt} could not be read: {e}", file=sys.stderr)
        return 2
    wrong, let_be, stale = check(found, entries, args.ceiling)

    if args.list is not None:
        print(f"  At {args.list} or above:")
        for function in found:
            if function.complexity >= args.list:
                print(f"  {function}")
    print(f"  {len(found)} functions and closures measured; the ceiling is {args.ceiling}.")
    if let_be:
        print(f"  Over it and let be, by {Path(args.exempt).name}: {len(let_be)}")
        for function in let_be:
            print(f"  {function}")
    if wrong:
        print(f"  Over it, to come down: {len(wrong)}")
        for function in wrong:
            print(f"  {function}")
    if stale:
        print(f"  Listed in {Path(args.exempt).name} with nothing to excuse, to take out: {len(stale)}")
        for line in stale:
            print(f"        {line}")
    if wrong or stale:
        # After the report it is the last line of, whatever the two are
        # written to.
        sys.stdout.flush()
        print("complexity: FAILED", file=sys.stderr)
        return 1
    print("  None over it but those: passed.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
