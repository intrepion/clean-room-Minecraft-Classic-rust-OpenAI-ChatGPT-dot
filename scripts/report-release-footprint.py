"""Report release artifact bytes and separate Cargo and npm dependency scopes."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def run(*args, cwd=ROOT, env=None):
    return subprocess.check_output(args, cwd=cwd, env=env, text=True, timeout=300)


def package_versions(tree, workspace):
    packages = set()
    for line in tree.splitlines():
        if not line.strip():
            continue
        match = re.fullmatch(r"([\w-]+) v(\S+)(?: \(.*\))*", line)
        if not match:
            raise ValueError(f"unexpected Cargo tree row: {line}")
        packages.add(match.groups())
    return sorted(packages - workspace)


def file_sizes(directory):
    files = {p.relative_to(directory).as_posix(): p.stat().st_size
             for p in sorted(directory.rglob("*")) if p.is_file()}
    if not files.get("index.html") or not files.get("game.wasm"):
        raise ValueError("expected a built site with index.html and game.wasm")
    return files


def report(include_gamepad):
    rustc = run("rustc", "-vV").splitlines()
    host = next(line.removeprefix("host: ") for line in rustc if line.startswith("host: "))
    # Respect the caller's target directory, but never a configured cross target.
    env = {**os.environ, "CARGO_BUILD_TARGET": host}
    packages = json.loads(run("cargo", "metadata", "--offline", "--locked", "--no-deps",
                              "--format-version", "1", env=env))["packages"]
    workspace = {(p["name"], p["version"]) for p in packages}

    def dependencies(package, target, features=()):
        tree = run("cargo", "tree", "--offline", "--locked", "-p", package,
                   "--target", target, "--edges", "normal", "--prefix", "none", *features, env=env)
        return {"target": target, "external_normal_package_versions": len(package_versions(tree, workspace))}

    def artifact(package, *, target=None, features=()):
        args = ("--target", target) if target else ()
        output = run("cargo", "build", "--offline", "--locked", "--release", "-p", package,
                     "--message-format", "json", *args, *features, env=env)
        artifacts = [r for line in output.splitlines() if line.startswith("{")
                     for r in [json.loads(line)] if r.get("reason") == "compiler-artifact"
                     and r["target"]["name"] in (package, package.replace("-", "_"))]
        if target == "wasm32-unknown-unknown":
            path, = {Path(f) for entry in artifacts for f in entry["filenames"] if f.endswith(".wasm")}
        else:
            path, = {Path(r["executable"]) for r in artifacts if r.get("executable")}
        return path, path.stat().st_size

    result = {"source": run("git", "rev-parse", "HEAD").strip(),
              "rustc": rustc[0], "node": run("node", "--version").strip(),
              "npm": run("npm", "--version").strip(),
              "pages_base": os.environ.get("PAGES_BASE", "/"),
              "core": dependencies("island-core", host)}
    for name, package, features in [
        ("desktop", "ochre-desktop", ()),
        ("server", "ochre-server", ()),
        *([("desktop_gamepad", "ochre-desktop", ("--features", "gamepad"))] if include_gamepad else []),
    ]:
        _, size = artifact(package, features=features)
        result[name] = {"binary_bytes": size, **dependencies(package, host, features)}

    wasm, size = artifact("island-browser", target="wasm32-unknown-unknown")
    web = ROOT / "web"
    (web / "public" / "game.wasm").write_bytes(wasm.read_bytes())
    run("npm", "run", "build", cwd=web)
    files = file_sizes(web / "dist")
    if (web / "dist" / "game.wasm").read_bytes() != wasm.read_bytes():
        raise ValueError("static build does not contain the just-built WASM")
    lock = json.loads((web / "package-lock.json").read_text())
    result["web"] = {"wasm_bytes": size, "static_bytes": sum(files.values()),
                     "static_files": files, "npm_build_lock_entries": len(lock["packages"]) - 1,
                     **dependencies("island-browser", "wasm32-unknown-unknown")}
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--include-gamepad", action="store_true")
    opts = parser.parse_args()
    print(json.dumps(report(opts.include_gamepad), indent=2))


if __name__ == "__main__":
    main()
