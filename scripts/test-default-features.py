"""Verify that applications using the default library omit the optional user-data backend."""

from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
OPTIONAL_PACKAGES = {"store-facade-oxigraph", "oxrocksdb-sys"}
ENGINE_PACKAGES = OPTIONAL_PACKAGES | {"oxigraph"}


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
    default = dependencies()
    if "oxigraph" not in default:
        raise SystemExit("Default store-facade is missing the in-memory catalog engine")
    unexpected = OPTIONAL_PACKAGES & default
    if unexpected:
        raise SystemExit(f"Default store-facade links the optional user-data engine: {sorted(unexpected)}")
    missing = ENGINE_PACKAGES - dependencies("--features", "embedded-oxigraph")
    if missing:
        raise SystemExit(f"embedded-oxigraph is missing engine packages: {sorted(missing)}")
