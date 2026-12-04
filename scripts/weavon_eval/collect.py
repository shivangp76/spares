"""Builds the corpus (see README.md): the collection's Markdown notes, the feature documents in
features/, every Markdown file under WEAVON_EVAL_ROOTS, and their math spans, one at a time."""

import base64
import json
import os
import re
import shutil
from pathlib import Path

HOME = Path.home()
HERE = Path(__file__).resolve().parent
EVAL = Path(os.environ.get("WEAVON_EVAL_DIR", HOME / ".cache/weavon-eval"))
CORPUS = EVAL / "corpus"
SPARES_ROOT = Path(os.environ.get("SPARES_ROOT", HOME / ".local/share/spares"))
# Directories under the roots that are skipped (colon-separated names): tools' by default
SKIP_PARTS = set(
    os.environ.get("WEAVON_EVAL_SKIP", "node_modules:.jj:.git:target:dist:build").split(
        ":"
    )
)
# Colon-separated directories whose Markdown files are documents of the corpus: this repository
# by default. The more real Markdown with math, the better.
ROOTS = [
    Path(r).expanduser()
    for r in os.environ.get("WEAVON_EVAL_ROOTS", str(HERE.parent.parent)).split(":")
    if r
]
# A 4×4 PNG that features/05-blocks.md shows
DOT_PNG = base64.b64decode(
    "iVBORw0KGgoAAAANSUhEUgAAAAQAAAAECAIAAAAmkwkpAAAAEklEQVR4nGOwsrKCIwYMDgYGAJ0zCvcHzDZrAAAAAElFTkSuQmCC"
)

for d in ("notes", "features"):
    shutil.rmtree(CORPUS / d, ignore_errors=True)
    (CORPUS / d).mkdir(parents=True)
for p in SPARES_ROOT.glob("users/*/notes/markdown/*.md"):
    shutil.copy(p, CORPUS / "notes" / f"{p.parts[-4]}-{p.name}")
for p in (HERE / "features").glob("*.md"):
    shutil.copy(p, CORPUS / "features" / p.name)
(CORPUS / "features" / "dot.png").write_bytes(DOT_PNG)

cases = []
for p in sorted((CORPUS / "notes").glob("*.md")):
    cases.append({"id": f"notes/{p.name}", "kind": "note", "path": str(p)})
for p in sorted((CORPUS / "features").glob("*.md")):
    cases.append({"id": f"features/{p.name}", "kind": "feature", "path": str(p)})

seen = set()
docs = []
for root in ROOTS:
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = [
            d for d in dirnames if d not in SKIP_PARTS and not d.startswith(".")
        ]
        for f in filenames:
            if not f.endswith(".md"):
                continue
            p = Path(dirpath) / f
            try:
                real = p.resolve()
                if real in seen or not real.is_file():
                    continue
                seen.add(real)
                data = real.read_bytes()
            except OSError:
                continue
            docs.append(p)
            cases.append(
                {
                    "id": "docs/"
                    + (str(p.relative_to(HOME)) if p.is_relative_to(HOME) else str(p)),
                    "kind": "doc",
                    "path": str(p),
                    "bytes": len(data),
                }
            )

# Math spans, roughly as pandoc's tex_math_dollars reads them
DISPLAY = re.compile(r"\$\$(.+?)\$\$", re.S)
INLINE = re.compile(r"(?<![\\$])\$(?![\s$])([^$\n]+?)(?<![\s\\])\$(?!\d)")
FENCE = re.compile(r"```.*?```|`[^`\n]*`", re.S)
exprs = {}
for p in docs:
    text = FENCE.sub("", p.read_text(errors="replace"))
    for m in DISPLAY.finditer(text):
        e = m.group(1).strip()
        if e and len(e) < 2000:
            exprs.setdefault(("display", e), str(p))
    text = DISPLAY.sub("", text)
    for m in INLINE.finditer(text):
        e = m.group(1)
        if len(e) < 500:
            exprs.setdefault(("inline", e), str(p))

math_dir = CORPUS / "math"
shutil.rmtree(math_dir, ignore_errors=True)
math_dir.mkdir()
items = sorted(exprs.items(), key=lambda kv: (kv[1], kv[0]))
BATCH = 200
math = []
for b in range(0, len(items), BATCH):
    name = f"batch-{b // BATCH:04d}.md"
    lines = []
    for i, ((mode, e), src) in enumerate(items[b : b + BATCH]):
        mid = f"MX{b + i:06d}"
        math.append({"mid": mid, "mode": mode, "tex": e, "source": src, "batch": name})
        lines.append(f"{mid}\n")
        lines.append(f"$${e}$$\n" if mode == "display" else f"${e}$\n")
    lines.append("MXEND\n")
    (math_dir / name).write_text("\n".join(lines))
    cases.append({"id": f"math/{name}", "kind": "math", "path": str(math_dir / name)})

(EVAL / "manifest.json").write_text(
    json.dumps({"cases": cases, "math": math}, indent=1)
)
print(len(cases), "cases;", len(docs), "docs;", len(math), "math expressions")
