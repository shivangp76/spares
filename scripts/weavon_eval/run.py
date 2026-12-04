"""Converts every case of the manifest with each converter, with the arguments spares renders a
note's HTML with (`render_html` in spares_core's Markdown parser) and to LaTeX (what its PDF is
made from), without network, as spares' render sandbox has none. Outputs that are there already
are kept: delete out/ to run again.

    python3 -I run.py [server|base|weavon ...]
"""

import json
import os
import platform
import shutil
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

EVAL = Path(os.environ.get("WEAVON_EVAL_DIR", Path.home() / ".cache/weavon-eval"))
OUT = EVAL / "out"
CONVERTERS = {
    "server": str(EVAL / "server"),  # pandoc of the server's version
    "base": str(EVAL / "base"),  # pandoc of the version Weavon follows
    "weavon": str(EVAL / "compat/pandoc"),
}
# pandoc's user data directory, as spares passes it (`--data-dir`), if there is one
DATA_DIR = os.environ.get("PANDOC_DATA_DIR", str(Path.home() / ".local/share/pandoc"))
if platform.system() == "Darwin":
    SANDBOX = ["sandbox-exec", "-p", "(version 1)(allow default)(deny network*)"]
elif shutil.which("bwrap"):
    SANDBOX = ["bwrap", "--dev-bind", "/", "/", "--unshare-net"]
else:
    print("No sandbox: documents with remote images will be fetched", file=sys.stderr)
    SANDBOX = []
TIMEOUT = 180


def job(conv, case, target):
    src = Path(case["path"])
    stem = case["id"].replace("/", "__")
    d = OUT / conv / target
    d.mkdir(parents=True, exist_ok=True)
    meta_path = d / f"{stem}.meta.json"
    if meta_path.exists():
        return
    out = d / f"{stem}.{'html' if target == 'html' else 'tex'}"
    log = d / f"{stem}.log.json"
    cmd = [CONVERTERS[conv], str(src), "-o", str(out), "--log", str(log)]
    if Path(DATA_DIR).is_dir():
        cmd += ["--data-dir", DATA_DIR]
    if target == "html":
        cmd += [
            "-t",
            "html5",
            "--standalone",
            "--embed-resources",
            "--math-method=mathml",
            "--metadata=document-css=false",
            "--metadata",
            f"pagetitle={src.stem}",
        ]
    else:
        cmd += ["-t", "latex", "--standalone"]
    t = time.perf_counter()
    try:
        p = subprocess.run(
            SANDBOX + cmd, cwd=src.parent, capture_output=True, timeout=TIMEOUT
        )
        code, err = p.returncode, p.stderr.decode(errors="replace")
    except subprocess.TimeoutExpired:
        code, err = "timeout", ""
    meta = {"code": code, "seconds": time.perf_counter() - t, "stderr": err[-4000:]}
    meta_path.write_text(json.dumps(meta))


def main():
    cases = json.loads((EVAL / "manifest.json").read_text())["cases"]
    only = set(sys.argv[1:])
    jobs = [
        (c, case, t)
        for case in cases
        for c in CONVERTERS
        for t in ("html", "latex")
        if not only or c in only
    ]
    # Big documents first, so they don't finish last
    jobs.sort(key=lambda j: -j[1].get("bytes", 0))
    with ThreadPoolExecutor(max_workers=max(1, (os.cpu_count() or 2) // 2)) as ex:
        for i, _ in enumerate(ex.map(lambda j: job(*j), jobs)):
            if i % 500 == 0:
                print(i, "/", len(jobs), flush=True)
    print("done")


main()
