"""Verify that applications using the default library omit the embedded database."""

from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
ENGINE_PACKAGES = {"store-facade-oxigraph", "oxigraph", "oxrocksdb-sys"}


def dependencies(*features):
    tree = subprocess.check_output(
        [
            "cargo", "tree", "--locked", "-p", "store-facade", "-e", "normal",
            "--prefix", "none", "--format", "{p}", *features,
        ],
        cwd=ROOT,
        text=True,
    )
    return {line.split()[0] for line in tree.splitlines() if line.strip()}


if __name__ == "__main__":
    unexpected = ENGINE_PACKAGES & dependencies()
    if unexpected:
        raise SystemExit(f"Default store-facade links the embedded engine: {sorted(unexpected)}")
    missing = ENGINE_PACKAGES - dependencies("--features", "embedded-oxigraph")
    if missing:
        raise SystemExit(f"embedded-oxigraph is missing engine packages: {sorted(missing)}")
