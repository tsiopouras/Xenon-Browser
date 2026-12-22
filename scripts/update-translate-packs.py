#!/usr/bin/env python3
"""Rebuilds xenon/src/translate-packs.txt, the language packs Xenon may download, from Mozilla's model registry.

Every file is downloaded once here and checked against what Mozilla publishes (the registry's SHA-256 of the
unpacked model, and the bucket's MD5 of every file); its own SHA-256 and size are then written down, so Xenon
accepts exactly these bytes. Downloads about 3 GB, keeps nothing."""
import base64, concurrent.futures, gzip, hashlib, json, pathlib, sys, urllib.request

BUCKET = "https://storage.googleapis.com/moz-fx-translations-data--303e-prod-translations-data/"
OUT = pathlib.Path(__file__).resolve().parent.parent / "xenon/src/translate-packs.txt"
KINDS = ["model", "lexicalShortlist", "vocab", "srcVocab", "trgVocab"]


def get(path):
    for attempt in range(4):
        try:
            with urllib.request.urlopen(BUCKET + path, timeout=120) as r:
                return r.read(), dict(h.split("=", 1) for h in r.headers.get_all("x-goog-hash", []))
        except OSError:
            if attempt == 3:
                raise


def pick(models):
    """Released models only. "base-memory" is as good as "base" and a quarter smaller."""
    released = [m for m in models if str(m["releaseStatus"]).startswith("Release")]
    order = ["base-memory", "tiny", "base"]
    return min(released, key=lambda m: order.index(m["architecture"]), default=None)


def line(pair, m):
    cols = [pair, m["files"]["model"]["path"].rsplit("/", 1)[0]]
    for kind in KINDS:
        f = m["files"].get(kind)
        if not f:
            continue
        data, published = get(f["path"])
        assert base64.b64encode(hashlib.md5(data).digest()).decode() == published["md5"], f["path"]
        if "uncompressedHash" in f:
            assert hashlib.sha256(gzip.decompress(data)).hexdigest() == f["uncompressedHash"], f["path"]
        folder, name = f["path"].rsplit("/", 1)
        assert folder == cols[1] and not set(name) & set(" ,\t"), f["path"]
        cols.append(f"{kind},{name},{len(data)},{hashlib.sha256(data).hexdigest()}")
    print(pair, file=sys.stderr, flush=True)
    return " ".join(cols)


registry = json.loads(get("db/models.json")[0])["models"]
# "no" is the same language as "nb" here, "hbs" covers Bosnian, Croatian and Serbian.
chosen = {p: m for p, m in sorted((p, pick(v)) for p, v in registry.items() if "no" not in p.split("-")) if m}
with concurrent.futures.ThreadPoolExecutor(6) as pool:
    OUT.write_text("\n".join(pool.map(lambda x: line(*x), chosen.items())) + "\n")
