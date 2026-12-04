#!/usr/bin/env python3
"""Ties the Linux server downloads to catalog/catalog.json (linux.x86_64 entries).

  catalog.py release <repo> <tag>   add NexDB's own Linux builds (Apache, nginx, PHP, PostgreSQL,
                                    Redis) from a published nexdb-servers release; only the small
                                    .sha256 files are fetched
  catalog.py official               add the official Linux downloads of MySQL, Node, MongoDB,
                                    Mailpit, cloudflared and Python for the versions the catalog
                                    offers; checksums from the vendor's checksum files, or the file
                                    is downloaded and hashed when the vendor publishes none

Windows and Mac entries are left exactly as they are. Design:
docs/superpowers/specs/2026-12-04-nexdb-linux-design.md
"""
import hashlib
import json
import pathlib
import re
import sys
import urllib.error
import urllib.request

CATALOG = pathlib.Path(__file__).resolve().parents[2] / "catalog" / "catalog.json"
TOOLS = {"redis", "postgres", "mailpit", "mariadb", "mongodb", "memcached", "python", "git", "cloudflared"}
NAME = re.compile(r"^(?P<id>[a-z]+)-(?P<version>[0-9][0-9.]*)-linux-x86_64\.tar\.xz$")
UA = {"User-Agent": "nexdb-catalog"}


def get(url):
    return urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=60).read()


def exists(url):
    try:
        req = urllib.request.Request(url, headers=UA, method="HEAD")
        with urllib.request.urlopen(req, timeout=30) as r:
            return int(r.headers.get("Content-Length") or 0)
    except urllib.error.HTTPError:
        return 0


def hash_download(url):
    """(size, sha256) of a file, streamed, never stored."""
    h, size = hashlib.sha256(), 0
    with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=120) as r:
        while chunk := r.read(1 << 20):
            h.update(chunk)
            size += len(chunk)
    return size, h.hexdigest()


def sum_from(text, name):
    for line in text.splitlines():
        parts = line.split()
        if len(parts) >= 2 and parts[-1].lstrip("*").endswith(name):
            return parts[0].lower()
    raise SystemExit(f"no checksum for {name}")


def download(url, size, sha, **extra):
    return {"url": url, "size": size, "checksum": {"algo": "sha256", "value": sha}, **extra}


def slots(cat, cid, version):
    if cid in TOOLS:
        tool = cat["tools"].get(cid)
        return [tool] if tool and tool["version"] == version else []
    comp = next((c for c in cat["components"] if c["id"] == cid), {"lines": []})
    return [line for line in comp["lines"] if line["latest"] == version]


def versions(cat, cid):
    if cid in TOOLS:
        tool = cat["tools"].get(cid)
        return [tool["version"]] if tool else []
    comp = next((c for c in cat["components"] if c["id"] == cid), None)
    return [line["latest"] for line in comp["lines"]] if comp else []


def put(cat, cid, version, dl):
    if dl is None:
        print(f"none    {cid} {version}: no official Linux download found")
        return 0
    found = slots(cat, cid, version)
    for slot in found:
        slot["linux"] = {"x86_64": dl}
    print(("added   " if found else "skipped ") + f"{cid} {version}: {dl['url']}")
    return len(found)


def release(cat, repo, tag):
    rel = json.loads(get(f"https://api.github.com/repos/{repo}/releases/tags/{tag}"))
    assets = {a["name"]: a for a in rel["assets"]}
    n = 0
    for name, a in sorted(assets.items()):
        m = NAME.match(name)
        if not m:
            continue
        sha = get(assets[name + ".sha256"]["browser_download_url"]).decode().split()[0].strip()
        n += put(cat, m["id"], m["version"], download(a["browser_download_url"], a["size"], sha))
    return n


def mysql(v):
    line = ".".join(v.split(".")[:2])
    # "minimal" builds are the same server without debug files: about a tenth of the size.
    for base in (f"https://cdn.mysql.com/Downloads/MySQL-{line}", f"https://downloads.mysql.com/archives/get/p/23/file"):
        for flavour in ("glibc2.28-x86_64-minimal", "glibc2.17-x86_64-minimal", "glibc2.28-x86_64"):
            url = f"{base}/mysql-{v}-linux-{flavour}.tar.xz"
            if exists(url):
                size, sha = hash_download(url)
                return download(url, size, sha)
    return None


def node(v):
    name = f"node-v{v}-linux-x64.tar.xz"
    base = f"https://nodejs.org/dist/v{v}"
    return download(f"{base}/{name}", exists(f"{base}/{name}"), sum_from(get(f"{base}/SHASUMS256.txt").decode(), name))


def mongodb(v):
    url = f"https://fastdl.mongodb.org/linux/mongodb-linux-x86_64-ubuntu2204-{v}.tgz"
    return download(url, exists(url), get(url + ".sha256").decode().split()[0])


def mailpit(v):
    base = f"https://github.com/axllent/mailpit/releases/download/v{v}"
    name = "mailpit-linux-amd64.tar.gz"
    size, sha = hash_download(f"{base}/{name}")   # Mailpit publishes no checksum file
    return download(f"{base}/{name}", size, sha)


def cloudflared(v):
    # Linux has the bare program (no archive): saved under this name.
    url = f"https://github.com/cloudflare/cloudflared/releases/download/{v}/cloudflared-linux-amd64"
    size, sha = hash_download(url)
    return download(url, size, sha, file="cloudflared")


def python(cat, v):
    mac = (cat["tools"]["python"].get("macos") or {}).get("x64") or {}
    m = re.search(r"/download/(\d+)/", mac.get("url", ""))
    if not m:
        return None
    build = m[1]
    name = f"cpython-{v}+{build}-x86_64-unknown-linux-gnu-install_only.tar.gz"
    base = f"https://github.com/astral-sh/python-build-standalone/releases/download/{build}"
    url = f"{base}/{name.replace('+', '%2B')}"
    return download(url, exists(url), sum_from(get(f"{base}/SHA256SUMS").decode(), name))


def official(cat):
    n = 0
    for v in versions(cat, "mysql"):
        dl = mysql(v)
        if dl:
            n += put(cat, "mysql", v, dl)
        else:
            print(f"none    mysql {v}: no official Linux download found")
    for v in versions(cat, "node"):
        try:
            n += put(cat, "node", v, node(v))
        except urllib.error.HTTPError as e:
            print(f"error   node {v}: {e.code} {e.url}")
    for cid, fn in (("mongodb", mongodb), ("mailpit", mailpit), ("cloudflared", cloudflared)):
        for v in versions(cat, cid):
            try:
                dl = fn(v)
            except urllib.error.HTTPError as e:
                print(f"error   {cid} {v}: {e.code} {e.url}")
                dl = None
            n += put(cat, cid, v, dl)
    for v in versions(cat, "python"):
        dl = python(cat, v)
        if dl:
            n += put(cat, "python", v, dl)
    return n


if __name__ == "__main__":
    cat = json.loads(CATALOG.read_text(encoding="utf-8"))
    if len(sys.argv) == 4 and sys.argv[1] == "release":
        n = release(cat, sys.argv[2], sys.argv[3])
    elif len(sys.argv) == 2 and sys.argv[1] == "official":
        n = official(cat)
    else:
        sys.exit(__doc__)
    CATALOG.write_text(json.dumps(cat, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"{n} Linux downloads in {CATALOG}")
