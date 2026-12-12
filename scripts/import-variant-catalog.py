"""Generate the run-time lookup for the catalog revision recorded in NOTICE."""
import hashlib
import json
import sys
from pathlib import Path

source = Path(sys.argv[1]).read_bytes()
if hashlib.sha256(source).hexdigest() != "6573f2c1b0fd1e444865683fe083eca6f1d844c77c92db2756856c3dff134067":
    raise ValueError("unexpected upstream variants.json")
physical = (
    "suits", "specialRank", "criticalRank", "specialRankAllClueColors",
    "specialRankAllClueRanks", "specialRankNoClueColors", "specialRankNoClueRanks",
    "specialRankDeceptive", "chimneys", "funnels", "clueRanks",
)
profiles = {}
names = []
for rule in json.loads(source):
    fields = {k: rule[k] for k in physical if k in rule}
    key = json.dumps(fields, ensure_ascii=False, separators=(",", ":"))
    index = profiles.setdefault(key, len(profiles))
    names.append([rule["name"], rule["id"], index])
def array(rows):
    return "[\n" + ",\n".join(rows) + "\n]"
data = '{"profiles":' + array(profiles.keys()) + ',"names":' + array(
    json.dumps(row, ensure_ascii=False, separators=(",", ":")) for row in sorted(names)
) + '}\n'
(Path(__file__).resolve().parents[1] / "catalog/variants.json").write_text(data)
