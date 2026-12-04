"""Compares the outputs and writes report-data.json for the review page."""

import difflib
import json
import os
import re
from pathlib import Path

EVAL = Path(os.environ.get("WEAVON_EVAL_DIR", Path.home() / ".cache/weavon-eval"))
VERSIONS = json.loads((EVAL / "versions.json").read_text())
OUT = EVAL / "out"
manifest = json.loads((EVAL / "manifest.json").read_text())


def read(conv, target, stem, ext):
    p = OUT / conv / target / f"{stem}.{ext}"
    return p.read_text(errors="replace") if p.exists() else None


def meta(conv, target, stem):
    return json.loads((OUT / conv / target / f"{stem}.meta.json").read_text())


# --- spares' reading of the log (spares_core/src/parsers/impls/markdown/mod.rs) ---
DEFS = [
    "newcommand",
    "renewcommand",
    "providecommand",
    "def",
    "gdef",
    "DeclareMathOperator",
]


def only_defines_macros(tex):
    i, depth, found, expects = 0, 0, False, False
    while i < len(tex):
        c = tex[i]
        i += 1
        if c == "%":
            while i < len(tex) and tex[i] != "\n":
                i += 1
        elif c in "{[":
            if depth == 0:
                expects = False
            depth += 1
        elif c in "}]":
            if depth == 0:
                return False
            depth -= 1
        elif c == "\\":
            name = ""
            while i < len(tex) and tex[i].isascii() and tex[i].isalpha():
                name += tex[i]
                i += 1
            if not name:
                i += 1
            if depth > 0:
                continue
            if name in DEFS:
                found, expects = True, True
            elif expects:
                expects = False
            else:
                return False
        elif depth > 0:
            pass
        elif c.isspace() or c in "*#" or (c.isascii() and c.isdigit()):
            pass
        else:
            return False
    return found and depth == 0


def raw_contents(v):
    if isinstance(v, dict) and v.get("t") in ("RawBlock", "RawInline"):
        c = v.get("c")
        if isinstance(c, list) and len(c) == 2 and all(isinstance(x, str) for x in c):
            return c
    return None


def spares_reading(log_text):
    """What spares makes of a log: ('html'|'pdf'|'error', reason, resources)."""
    if log_text is None:
        return ("error", "no log written", [])
    try:
        msgs = json.loads(log_text)
    except ValueError as e:
        return ("error", f"log is not JSON: {e}", [])
    resources = []
    reasons = []
    for m in msgs:
        t = m.get("type")
        if t == "LoadedResource":
            if not isinstance(m.get("from"), str):
                return (
                    "error",
                    "Failed to parse pandoc's log: LoadedResource without `from`",
                    [],
                )
            resources.append(m["from"])
        elif t in ("BlockNotRendered", "InlineNotRendered"):
            if "contents" not in m:
                return (
                    "error",
                    f"Failed to parse pandoc's log: {t} without `contents`",
                    [],
                )
            raw = raw_contents(m["contents"])
            if raw is None:
                reasons.append(f"not rendered: {str(m['contents'])[:60]}")
            elif raw[0] == "tex" and not only_defines_macros(raw[1]):
                reasons.append(f"raw TeX: {' '.join(raw[1].split())[:60]}")
        elif t == "CouldNotConvertTeXMath":
            if not isinstance(m.get("contents"), str):
                return (
                    "error",
                    "Failed to parse pandoc's log: CouldNotConvertTeXMath without `contents`",
                    [],
                )
            reasons.append(f"math: {' '.join(m['contents'].split())[:60]}")
    if reasons:
        return ("pdf", reasons[0], resources)
    return ("html", "", resources)


def log_shape(log_text):
    """The log with message order and fields, for comparing logs structurally."""
    try:
        return json.loads(log_text)
    except Exception:
        return log_text


def norm_ws(s):
    return re.sub(r"\s+", " ", s or "").strip()


def udiff(a, b, la, lb, n=3, limit=400):
    lines = list(
        difflib.unified_diff(
            (a or "").splitlines(), (b or "").splitlines(), la, lb, n=n, lineterm=""
        )
    )
    trunc = len(lines) > limit
    return lines[:limit], trunc, len(lines)


def classify(a, b):
    if a == b:
        return "same"
    if norm_ws(a) == norm_ws(b):
        return "whitespace"
    return "differs"


# --- documents and notes ---
cases = []
for case in manifest["cases"]:
    if case["kind"] == "math":
        continue
    stem = case["id"].replace("/", "__")
    row = {
        "id": case["id"],
        "kind": case["kind"],
        "path": case["path"],
        "bytes": case.get("bytes"),
    }
    for target, ext in (("html", "html"), ("latex", "tex")):
        a, b, old = (read(c, target, stem, ext) for c in ("base", "weavon", "server"))
        ma, mb = meta("base", target, stem), meta("weavon", target, stem)
        row[target] = {
            "class": classify(a, b) if (ma["code"] == mb["code"]) else "exit",
            "drift": classify(old, a),
            "codes": [meta("server", target, stem)["code"], ma["code"], mb["code"]],
            "seconds": [
                meta("server", target, stem)["seconds"],
                ma["seconds"],
                mb["seconds"],
            ],
            "stderr": [ma["stderr"][-600:], mb["stderr"][-600:]]
            if ma["stderr"] != mb["stderr"]
            else None,
        }
        if row[target]["class"] != "same":
            d, trunc, total = udiff(
                a, b, f"pandoc {VERSIONS['base']} ({target})", f"weavon ({target})"
            )
            row[target]["diff"], row[target]["truncated"], row[target]["difflines"] = (
                d,
                trunc,
                total,
            )
        if target == "html":
            la, lb = (read(c, "html", stem, "log.json") for c in ("base", "weavon"))
            ra, rb = spares_reading(la), spares_reading(lb)
            row["spares"] = {
                "pandoc": ra[:2],
                "weavon": rb[:2],
                "resources_same": ra[2] == rb[2],
                "resources": [ra[2], rb[2]],
            }
            row["log_same"] = log_shape(la) == log_shape(lb)
            if not row["log_same"]:
                d, _, _ = udiff(
                    json.dumps(
                        log_shape(la), indent=1, sort_keys=True, ensure_ascii=False
                    ),
                    json.dumps(
                        log_shape(lb), indent=1, sort_keys=True, ensure_ascii=False
                    ),
                    f"pandoc {VERSIONS['base']} log",
                    "weavon log",
                    limit=120,
                )
                row["log_diff"] = d
    cases.append(row)

# --- math, one expression at a time ---
MARK = re.compile(r"<p>(MX\d{6}|MXEND)</p>")
TEXMARK = re.compile(r"^(MX\d{6}|MXEND)$", re.M)


def split(text, pat):
    parts = pat.split(text or "")
    return {parts[i]: parts[i + 1].strip() for i in range(1, len(parts) - 1, 2)}


math_rows = []
by_batch = {}
for m in manifest["math"]:
    by_batch.setdefault(m["batch"], []).append(m)
for batch, items in by_batch.items():
    stem = f"math__{batch}"
    h = {
        c: split(read(c, "html", stem, "html"), MARK)
        for c in ("server", "base", "weavon")
    }
    t = {c: split(read(c, "latex", stem, "tex"), TEXMARK) for c in ("base", "weavon")}
    logs = {
        c: json.loads(read(c, "html", stem, "log.json") or "[]")
        for c in ("base", "weavon")
    }

    def failed(c, tex):
        key = "contents" if c == "base" else "input"
        return any(
            x.get("type") == "CouldNotConvertTeXMath"
            and (x.get(key) or x.get("contents")) == tex
            for x in logs[c]
        )

    for m in items:
        mid = m["mid"]
        a, b, old = h["base"].get(mid), h["weavon"].get(mid), h["server"].get(mid)
        ta, tb = t["base"].get(mid), t["weavon"].get(mid)
        row = {
            **m,
            "html": classify(a, b),
            "latex": classify(ta, tb),
            "drift": classify(old, a),
            "fail": [failed("base", m["tex"]), failed("weavon", m["tex"])],
        }
        if row["html"] != "same":
            row["a"], row["b"] = a, b
        if row["latex"] != "same":
            row["ta"], row["tb"] = ta, tb
        if row["drift"] != "same":
            row["old"] = old
        math_rows.append(row)

# --- what kind of difference ---
QUOTES = str.maketrans({"’": "'", "‘": "'", "“": '"', "”": '"'})


def tags_of(diff):
    minus = [l[1:] for l in diff if l.startswith("-") and not l.startswith("---")]
    plus = [l[1:] for l in diff if l.startswith("+") and not l.startswith("+++")]
    changed = "\n".join(minus + plus)
    tags = set()
    q = lambda s: re.sub(r"``|''|`", "'", norm_ws(s).translate(QUOTES))
    if q("\n".join(minus)) == q("\n".join(plus)):
        return ["quotes"]
    if (
        "sourceCode" in changed
        or "Tok{" in changed
        or re.search(
            r'class="(kw|fu|ot|bu|dt|st|op|at|co|cf|dv|va|ex|in|im|ss)"', changed
        )
    ):
        tags.add("highlighting")
    if (
        "<math" in changed
        or "math inline" in changed
        or "math display" in changed
        or "\\(" in changed
    ):
        tags.add("math")
    if re.search(r"<(li|ol|ul)\b|\\item\b", changed):
        tags.add("lists")
    if re.search(r"<(em|strong)>|\\(emph|textbf)\{", changed):
        tags.add("emphasis")
    if re.search(r"<(table|td|th|tr)\b|longtable", changed):
        tags.add("tables")
    if (
        re.search(r"<(a|img)\b|\\(href|url|includegraphics)\b", changed)
        and "highlighting" not in tags
    ):
        tags.add("links")
    if re.search(r"<br />|\\\\$", changed, re.M):
        tags.add("line breaks")
    if re.search(r"&lt;|<(div|details|summary|span|p)\b", changed) and not tags:
        tags.add("raw html / blocks")
    return sorted(tags) or ["other"]


for row in cases:
    for target in ("html", "latex"):
        if "diff" in row[target]:
            row[target]["tags"] = tags_of(row[target]["diff"])


def clean_expr(m):
    return "$" not in m["tex"] and "\n\n" not in m["tex"] and len(m["tex"]) < 400


for r in math_rows:
    r["clean"] = clean_expr(r)
    if r["fail"] == [False, True]:
        r["cause"] = "Weavon can't convert, pandoc can"
    elif r["fail"] == [True, False]:
        r["cause"] = "pandoc can't convert, Weavon can"
    elif r["html"] != "same":
        r["cause"] = "different MathML" if r["clean"] else "different Markdown parse"
    elif r["latex"] != "same":
        r["cause"] = "LaTeX output only"
    else:
        r["cause"] = None


# --- totals ---
def count(rows, key, sub=None):
    out = {}
    for r in rows:
        v = r[key][sub] if sub else r[key]
        out[v] = out.get(v, 0) + 1
    return out


summary = {
    "cases": len(cases),
    "html": count(cases, "html", "class"),
    "latex": count(cases, "latex", "class"),
    "html_drift": count(cases, "html", "drift"),
    "log_same": sum(r["log_same"] for r in cases),
    "spares_decision_changed": sum(
        r["spares"]["pandoc"][0] != r["spares"]["weavon"][0] for r in cases
    ),
    "math": len(math_rows),
    "math_html": count(math_rows, "html"),
    "math_latex": count(math_rows, "latex"),
    "math_drift": count(math_rows, "drift"),
    "math_fail": {
        "pandoc": sum(r["fail"][0] for r in math_rows),
        "weavon": sum(r["fail"][1] for r in math_rows),
        "disagree": sum(r["fail"][0] != r["fail"][1] for r in math_rows),
    },
    "seconds": {
        k: [round(sum(r[k]["seconds"][i] for r in cases), 1) for i in range(3)]
        for k in ("html", "latex")
    },
    "math_causes": count([r for r in math_rows if r["cause"]], "cause"),
    "spares_changes": count(
        [r for r in cases if r["spares"]["pandoc"][0] != r["spares"]["weavon"][0]],
        "kind",
    ),
}
math_rows = [r for r in math_rows if r["cause"] or r["drift"] != "same"]
for r in cases:
    if r["spares"]["resources_same"]:
        del r["spares"]["resources"]
data = {"versions": VERSIONS, "summary": summary, "cases": cases, "math": math_rows}
(EVAL / "report-data.json").write_text(json.dumps(data, ensure_ascii=False))
print(json.dumps(summary, indent=1))
