"""Verify that RDF is read and written by our own codecs, not by Oxigraph's.

Oxigraph is the store and SPARQL engine and links its own parsers, so they
stay in the dependency tree below it. No crate here may depend on one at run
time, nor reach one through Oxigraph's `io` module.
"""

import json
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
PARSERS = {"oxjsonld", "oxrdfio", "oxrdfxml", "oxttl"}
ENGINE_IO = re.compile(r"\boxigraph::(?:io\b|\{[^;]*\bio\b)")
STORE_IO = re.compile(r"\b(?:parallel_)?(?:load|dump)_\w*(?:reader|slice|writer|file)\b")


def forbidden_dependencies(packages):
    for package in packages:
        for dependency in package["dependencies"]:
            if dependency["kind"] != "dev" and dependency["name"] in PARSERS:
                yield f"{package['name']} depends on {dependency['name']}"


def forbidden_uses(files):
    for path, text in files:
        for pattern in (ENGINE_IO, STORE_IO):
            for match in pattern.finditer(text):
                yield f"{path} uses {match.group()}"


def self_test():
    dependency = {"name": "oxttl", "kind": None}
    assert list(forbidden_dependencies([{"name": "a", "dependencies": [dependency]}]))
    dependency = {"name": "oxttl", "kind": "dev"}
    assert not list(forbidden_dependencies([{"name": "a", "dependencies": [dependency]}]))
    assert list(forbidden_uses([("a.rs", "use oxigraph::io::RdfParser;")]))
    assert list(forbidden_uses([("a.rs", "use oxigraph::{io, model};")]))
    assert list(forbidden_uses([("a.rs", "store.load_from_reader(format, bytes)")]))
    assert not list(forbidden_uses([("a.rs", "use oxigraph::model::Quad;")]))


if __name__ == "__main__":
    self_test()
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
        cwd=ROOT, text=True,
    ))
    sources = [
        (path.relative_to(ROOT), path.read_text())
        for path in sorted(ROOT.glob("crates/*/src/**/*.rs"))
        if "tests" not in path.parts and path.name != "tests.rs"
    ]
    if not sources:
        raise SystemExit("No sources found")
    problems = [*forbidden_dependencies(metadata["packages"]), *forbidden_uses(sources)]
    if problems:
        raise SystemExit("Third-party RDF codecs at run time:\n" + "\n".join(problems))
