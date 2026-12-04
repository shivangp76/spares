"""Writes review.html in the eval directory from page.html, findings.html, report-data.json and,
if bench-wasm.ts has run, wasm-bench.json."""

import json
import os
from pathlib import Path

EVAL = Path(os.environ.get("WEAVON_EVAL_DIR", Path.home() / ".cache/weavon-eval"))
H = Path(__file__).resolve().parent
data = json.loads((EVAL / "report-data.json").read_text())
bench = EVAL / "wasm-bench.json"
data["wasm"] = json.loads(bench.read_text()) if bench.exists() else None
page = (H / "page.html").read_text()
page = page.replace("__THOUGHTS__", (H / "findings.html").read_text()).replace(
    "__DATA__", json.dumps(data, ensure_ascii=False).replace("</", "<\\/")
)
(EVAL / "review.html").write_text(page)
print(EVAL / "review.html")
