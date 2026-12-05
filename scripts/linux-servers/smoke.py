#!/usr/bin/env python3
"""Checks every Linux download in catalog/catalog.json on a bare Ubuntu 22.04 (run in the
ubuntu:22.04 container by .github/workflows/linux-servers-check.yml):

  1. downloads it and checks its sha256 against the catalog
  2. unpacks it (or keeps it, for single programs such as cloudflared)
  3. runs the main program's version command and checks the catalog's version is in the output
  4. fails on a non-zero exit, a loader error, or any library ldd can't find ("not found")

Each failure becomes a GitHub error note. Exit code 1 when anything failed.
"""
import hashlib
import json
import pathlib
import subprocess
import sys
import tarfile
import tempfile
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[2]
CATALOG = ROOT / "catalog" / "catalog.json"

# Component id -> (program file name, version arguments).
PROGRAMS = {
    "apache": ("httpd", ["-v"]),
    "nginx": ("nginx", ["-v"]),
    "php": ("php", ["-v"]),
    "mysql": ("mysqld", ["--version"]),
    "node": ("node", ["-v"]),
    "postgres": ("postgres", ["--version"]),
    "redis": ("redis-server", ["--version"]),
    "mailpit": ("mailpit", ["version"]),
    "mongodb": ("mongod", ["--version"]),
    "python": ("python3", ["--version"]),
    "cloudflared": ("cloudflared", ["--version"]),
}


def downloads(cat):
    """(id, version, download) for every Linux download."""
    for comp in cat["components"]:
        for line in comp["lines"]:
            dl = (line.get("linux") or {}).get("x86_64")
            if dl:
                yield comp["id"], line["latest"], dl
    for cid, tool in cat["tools"].items():
        dl = ((tool or {}).get("linux") or {}).get("x86_64")
        if dl:
            yield cid, tool["version"], dl


def fetch(url, dest):
    h = hashlib.sha256()
    req = urllib.request.Request(url, headers={"User-Agent": "nexdb-smoke"})
    with urllib.request.urlopen(req, timeout=300) as r, open(dest, "wb") as f:
        while chunk := r.read(1 << 20):
            h.update(chunk)
            f.write(chunk)
    return h.hexdigest()


def find(folder, name):
    hits = [p for p in folder.rglob(name) if p.is_file()]
    # The shortest path wins (bin/node over lib/node_modules/.../node).
    return min(hits, key=lambda p: len(p.parts)) if hits else None


def missing_libs(program):
    out = subprocess.run(["ldd", str(program)], capture_output=True, text=True).stdout
    return [l.strip() for l in out.splitlines() if "not found" in l]


def verdict(code, said, version, folder, missing):
    """Why the program failed its check, or None. The unpack folder's name holds the version, so
    it is cut out of the text first: a loader error naming that folder must not pass."""
    if missing:
        return "missing libraries: " + ", ".join(missing)
    if "error while loading shared libraries" in said:
        return f"can't load: {said[:200]!r}"
    if code != 0:
        return f"exit code {code}: {said[:200]!r}"
    if version not in said.replace(str(folder), ""):
        return f"version {version} not in the output: {said[:200]!r}"
    return None


def check(cid, version, dl, work):
    folder = work / f"{cid}-{version}"
    folder.mkdir()
    archive = work / f"{cid}-{version}.download"
    sha = fetch(dl["url"], archive)
    if sha != dl["checksum"]["value"]:
        return f"checksum differs (catalog {dl['checksum']['value']}, got {sha})"
    if dl.get("file"):
        program = folder / dl["file"]
        archive.rename(program)
    else:
        with tarfile.open(archive) as tar:
            tar.extractall(folder)
        archive.unlink()
        program = find(folder, PROGRAMS[cid][0])
        if not program:
            return f"no {PROGRAMS[cid][0]} inside the archive"
    program.chmod(0o755)
    try:
        run = subprocess.run([str(program), *PROGRAMS[cid][1]], capture_output=True, text=True, timeout=60)
        code, said = run.returncode, (run.stdout + run.stderr).strip()
    except OSError as e:
        code, said = -1, f"couldn't start: {e}"
    return verdict(code, said, version, folder, missing_libs(program))


def main():
    cat = json.loads(CATALOG.read_text(encoding="utf-8"))
    failed = 0
    with tempfile.TemporaryDirectory() as tmp:
        for cid, version, dl in downloads(cat):
            if cid not in PROGRAMS:
                print(f"skip  {cid} {version}: no check defined")
                continue
            work = pathlib.Path(tmp) / f"{cid}-{version}"
            work.mkdir()
            try:
                problem = check(cid, version, dl, work)
            except Exception as e:  # a broken download must not hide the others
                problem = f"{type(e).__name__}: {e}"
            if problem:
                failed += 1
                print(f"::error title={cid} {version} on Ubuntu 22.04::{problem}")
            else:
                print(f"ok    {cid} {version}")
            subprocess.run(["rm", "-rf", str(work)])
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
