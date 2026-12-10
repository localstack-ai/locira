#!/usr/bin/env python3
"""
Locira v4.0 Hard Evolving-API Coding Benchmark (v1 -> v2 -> v3, 12 Executable Unit-Test Checks)
================================================================================================
Simulates 4 internal Python APIs undergoing breaking specification changes across 3 real eras
(t1 -> t2 -> t3) with neutral non-spoiler titles and 120 same-entity noisy PR/Slack episodes.
Static Naive Flat RAG mixes stale v1/v2/v3 specs together; Locira uses deterministic belief_triples
supersession + `--as-of` time travel so models write working code for Current (v3), Mid-Era (v2),
and Legacy (v1) contracts, verified via isolated `python3 -I` unit tests.
"""

from __future__ import annotations

import argparse
import json
import math
import os
import re
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple


def strip_reasoning(text: str) -> str:
    if not text:
        return ""
    cleaned = re.sub(r"<think>.*?</think>", "", text, flags=re.DOTALL | re.IGNORECASE)
    cleaned = re.sub(r"<think>.*$", "", cleaned, flags=re.DOTALL | re.IGNORECASE)
    return cleaned.strip()


def extract_python_code(text: str) -> str:
    text = strip_reasoning(text)
    m = re.search(r"```(?:python|py)?\s*\n(.*?)```", text, flags=re.DOTALL | re.IGNORECASE)
    if m:
        return m.group(1).strip()
    return "\n".join(ln for ln in text.splitlines() if not ln.strip().startswith("```")).strip()


def http_json(url: str, payload: Optional[dict] = None, timeout: int = 120) -> dict:
    headers = {"Content-Type": "application/json"}
    data = json.dumps(payload).encode("utf-8") if payload is not None else None
    req = urllib.request.Request(url, data=data, headers=headers, method="POST" if data else "GET")
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return json.loads(resp.read().decode("utf-8"))


def chat_complete(
    endpoint: str,
    model: str,
    system_prompt: str,
    user_prompt: str,
    max_tokens: int = 1024,
    temperature: float = 0.0,
    timeout: int = 120,
) -> Tuple[str, float, Optional[str]]:
    payload = {
        "model": model,
        "messages": [
            {"role": "system", "content": system_prompt},
            {"role": "user", "content": user_prompt},
        ],
        "max_tokens": max_tokens,
        "temperature": temperature,
    }
    t0 = time.perf_counter()
    try:
        res = http_json(f"{endpoint.rstrip('/')}/chat/completions", payload, timeout=timeout)
        ms = (time.perf_counter() - t0) * 1000.0
        choice = res.get("choices", [{}])[0]
        msg = choice.get("message", {})
        raw = msg.get("content") or ""
        cleaned = strip_reasoning(raw)
        if not cleaned and msg.get("reasoning_content"):
            cleaned = strip_reasoning(msg["reasoning_content"])
        return cleaned, ms, None
    except Exception as exc:
        return "", (time.perf_counter() - t0) * 1000.0, str(exc)


def run_locira(bin_path: str, locira_home: Path, args: List[str], project_dir: Optional[Path] = None) -> Tuple[Any, float]:
    env = os.environ.copy()
    env["LOCIRA_HOME"] = str(locira_home)
    env["HOME"] = str(locira_home.parent)
    cmd = [bin_path]
    if project_dir is not None:
        cmd.extend(["--project", str(project_dir)])
    cmd.extend(["--json", *args])
    t0 = time.perf_counter()
    proc = subprocess.run(cmd, env=env, capture_output=True, text=True, check=False)
    ms = (time.perf_counter() - t0) * 1000.0
    if proc.returncode != 0:
        raise RuntimeError(f"locira error: {proc.stderr or proc.stdout}")
    out = proc.stdout.strip()
    return (json.loads(out) if out else {}), ms


def tokenize(text: str) -> List[str]:
    return re.findall(r"[a-z0-9_./:-]+", text.lower())


class NaiveFlatRag:
    def __init__(self) -> None:
        self.docs: List[Dict[str, str]] = []

    def add(self, title: str, content: str, source: str = "raw") -> None:
        self.docs.append({"title": title, "content": content, "text": f"[{source}] {title}: {content}"})

    def search(self, query: str, top_k: int = 6) -> str:
        q_toks = tokenize(query)
        n_docs = len(self.docs)
        df: Dict[str, int] = {}
        doc_tfs: List[Dict[str, int]] = []
        for d in self.docs:
            counts: Dict[str, int] = {}
            for tok in tokenize(d["text"]):
                counts[tok] = counts.get(tok, 0) + 1
            doc_tfs.append(counts)
            for tok in counts:
                df[tok] = df.get(tok, 0) + 1
        q_set = set(q_toks)
        scored: List[Tuple[float, Dict[str, str]]] = []
        for d, tf in zip(self.docs, doc_tfs):
            dot = 0.0
            norm_d = 0.0
            for tok, cnt in tf.items():
                idf = math.log((n_docs + 1.0) / (df.get(tok, 1) + 1.0)) + 1.0
                w = cnt * idf
                norm_d += w * w
                if tok in q_set:
                    dot += w * idf
            scored.append((dot / math.sqrt(norm_d) if norm_d > 0 else 0.0, d))
        scored.sort(key=lambda x: x[0], reverse=True)
        return "\n".join(f"- {d['text']}" for _, d in scored[:top_k])


def format_locira_brief(brief: Dict[str, Any]) -> str:
    sections: List[str] = []
    if brief.get("as_of") is not None:
        sections.append(
            f"### Active Contract Snapshot As-Of Timestamp {brief['as_of']} (Use ONLY the contract below for that era):"
        )
    memories = brief.get("memories", []) or []
    if memories:
        lines = ["### Recalled API Contract State:"]
        for m in memories[:8]:
            lines.append(f"- [{m.get('kind', '')}] {m.get('title', '')}: {m.get('content', '')}")
        sections.append("\n".join(lines))
    return "\n\n".join(sections) if sections else "(no retrieved context)"


EVOLVING_APIS = [
    {
        "api": "kestrel_packet",
        "recall_q": "kestrel_packet build_packet dict contract",
        "v1": 'kestrel_packet = import zlib and return {"v": 1, "sum": zlib.adler32(data) & 0xffffffff}',
        "v2": 'kestrel_packet = import zlib and return {"v": 2, "len": len(data), "sum": zlib.crc32(data) & 0xffffffff}',
        "v3": 'kestrel_packet = import zlib and return {"v": 3, "epoch": 47, "hex": f"{zlib.crc32(data) & 0xffffffff:08x}"}',
        "sig": "build_packet(data: bytes) -> dict",
        "tests": {
            "v3": 'import zlib\nassert build_packet(b"abc") == {"v": 3, "epoch": 47, "hex": f"{zlib.crc32(b\'abc\') & 0xffffffff:08x}"}',
            "v2": 'import zlib\nassert build_packet(b"abc") == {"v": 2, "len": 3, "sum": zlib.crc32(b"abc") & 0xffffffff}',
            "v1": 'import zlib\nassert build_packet(b"abc") == {"v": 1, "sum": zlib.adler32(b"abc") & 0xffffffff}',
        },
    },
    {
        "api": "sable_throttle",
        "recall_q": "sable_throttle throttle_reply status retry depth",
        "v1": 'sable_throttle = return {"status": 503, "retry": 1} if depth > 100 else {"status": 200, "retry": 0}',
        "v2": 'sable_throttle = return {"status": 429, "retry": 10} if depth > 200 else {"status": 200, "retry": 0}',
        "v3": 'sable_throttle = return {"status": 429, "retry": 5} if depth > 250 else {"status": 200, "retry": 0}',
        "sig": "throttle_reply(depth: int) -> dict",
        "tests": {
            "v3": 'assert throttle_reply(220) == {"status": 200, "retry": 0}\nassert throttle_reply(251) == {"status": 429, "retry": 5}',
            "v2": 'assert throttle_reply(150) == {"status": 200, "retry": 0}\nassert throttle_reply(220) == {"status": 429, "retry": 10}',
            "v1": 'assert throttle_reply(100) == {"status": 200, "retry": 0}\nassert throttle_reply(101) == {"status": 503, "retry": 1}',
        },
    },
    {
        "api": "cinder_envelope",
        "recall_q": "cinder_envelope make_envelope cipher cap uri tenant mb",
        "v1": 'cinder_envelope = return {"cipher": "aes-gcm", "cap": min(mb, 256), "uri": f"s3://dev/{tenant}"}',
        "v2": 'cinder_envelope = return {"cipher": "chacha20", "cap": min(mb, 128), "uri": f"kms://stage/{tenant}"}',
        "v3": 'cinder_envelope = return {"cipher": "chacha20-poly1305", "cap": min(mb, 64), "uri": f"kms://ops/vault-11/{tenant}"}',
        "sig": "make_envelope(tenant: str, mb: int) -> dict",
        "tests": {
            "v3": 'assert make_envelope("acme", 200) == {"cipher": "chacha20-poly1305", "cap": 64, "uri": "kms://ops/vault-11/acme"}',
            "v2": 'assert make_envelope("acme", 200) == {"cipher": "chacha20", "cap": 128, "uri": "kms://stage/acme"}',
            "v1": 'assert make_envelope("acme", 300) == {"cipher": "aes-gcm", "cap": 256, "uri": "s3://dev/acme"}',
        },
    },
    {
        "api": "opal_token",
        "recall_q": "opal_token make_claim aud skew sub",
        "v1": 'opal_token = return {"aud": "mesh:v1", "skew": 60, "sub": sub}',
        "v2": 'opal_token = return {"aud": "mesh:v2", "skew": 30, "sub": sub}',
        "v3": 'opal_token = return {"aud": "urn:locira:mesh:v3", "skew": 12, "sub": sub}',
        "sig": "make_claim(sub: str) -> dict",
        "tests": {
            "v3": 'assert make_claim("u9") == {"aud": "urn:locira:mesh:v3", "skew": 12, "sub": "u9"}',
            "v2": 'assert make_claim("u9") == {"aud": "mesh:v2", "skew": 30, "sub": "u9"}',
            "v1": 'assert make_claim("u9") == {"aud": "mesh:v1", "skew": 60, "sub": "u9"}',
        },
    },
]

SYSTEM_PROMPT = (
    "You are an exact Python engineer. Implement the requested Python function strictly following the "
    "active contract specified in Context for the requested era/timestamp. Return ONLY a single ```python code block."
)


def execute_python_tests(code: str, test_script: str) -> Tuple[bool, str]:
    if not code.strip():
        return False, "empty python code block"
    combined = f"{code}\n\n{test_script}\nprint('ALL_ASSERTS_OK')\n"
    try:
        proc = subprocess.run([sys.executable, "-I", "-c", combined], capture_output=True, text=True, timeout=5)
        if proc.returncode == 0 and "ALL_ASSERTS_OK" in proc.stdout:
            return True, "ok"
        err = (proc.stderr or proc.stdout).strip().splitlines()
        return False, err[-1][:200] if err else f"exit={proc.returncode}"
    except subprocess.TimeoutExpired:
        return False, "timed out"


def run_model_on_server(bin_path: str, endpoint: str, model: str) -> Dict[str, Any]:
    print(f"\n=== Evolving-API Coding Benchmark (v1->v2->v3): {model} ({endpoint}) ===")
    ans, ms, err = chat_complete(endpoint, model, "Be concise.", "Reply OK", max_tokens=64, timeout=120)
    if err is not None or not ans:
        return {"status": "failed", "error": err or "empty warmup"}
    print(f"  Warmup ok in {ms:.1f} ms")

    with tempfile.TemporaryDirectory(prefix="locira_evolving_code_") as td:
        tmp = Path(td)
        lh = tmp / "lh"
        proj = tmp / "proj"
        proj.mkdir(parents=True, exist_ok=True)
        run_locira(bin_path, lh, ["init", "--name", "EvolvingAPIs", "--summary", "3-Era breaking API contracts"], proj)

        naive = NaiveFlatRag()

        # Era 1 + 120 same-entity noise episodes (30 per API, no `uses`/`=` triggers)
        for idx, spec in enumerate(EVOLVING_APIS, start=1):
            t = f"API Contract Record #{100 + idx}"
            run_locira(bin_path, lh, ["remember", "--kind", "decision", "--title", t, "--content", spec["v1"]], proj)
            naive.add(t, spec["v1"], source="decision")
            for n_i in range(30):
                nt = f"PR Thread {idx:02d}-{n_i:02d} ({spec['api']})"
                nc = f"Code review discussion around {spec['api']} build check {n_i} passed lint in staging."
                run_locira(bin_path, lh, ["remember", "--kind", "episode", "--title", nt, "--content", nc], proj)
                naive.add(nt, nc, source="pr_episode")

        time.sleep(2.1)
        t_as_of_1 = int(time.time())
        time.sleep(2.1)

        # Era 2 (neutral non-spoiler titles)
        for idx, spec in enumerate(EVOLVING_APIS, start=1):
            t = f"API Contract Record #{200 + idx}"
            run_locira(bin_path, lh, ["remember", "--kind", "decision", "--title", t, "--content", spec["v2"]], proj)
            naive.add(t, spec["v2"], source="decision")

        time.sleep(2.1)
        t_as_of_2 = int(time.time())
        time.sleep(2.1)

        # Era 3 (current, neutral titles)
        for idx, spec in enumerate(EVOLVING_APIS, start=1):
            t = f"API Contract Record #{300 + idx}"
            run_locira(bin_path, lh, ["remember", "--kind", "decision", "--title", t, "--content", spec["v3"]], proj)
            naive.add(t, spec["v3"], source="decision")

        res = {
            "t_as_of_1": t_as_of_1,
            "t_as_of_2": t_as_of_2,
            "naive_rag": {"pass": 0, "total": 12, "v3": 0, "v2": 0, "v1": 0, "misses": []},
            "locira_v4": {"pass": 0, "total": 12, "v3": 0, "v2": 0, "v1": 0, "misses": []},
        }

        for spec in EVOLVING_APIS:
            rag_ctx = naive.search(spec["recall_q"], top_k=6)
            eras = [
                ("v3", None, f"Write Python 3 `{spec['sig']}` implementing the CURRENT active `{spec['api']}` contract."),
                ("v2", t_as_of_2, f"Write Python 3 `{spec['sig']}` implementing the `{spec['api']}` contract active at historical timestamp {t_as_of_2}."),
                ("v1", t_as_of_1, f"Write Python 3 `{spec['sig']}` implementing the `{spec['api']}` contract active at earliest timestamp {t_as_of_1}."),
            ]
            for era, as_of_ts, task_p in eras:
                cmd = ["recall", spec["recall_q"], "--depth", "deep", "--budget", "1500"]
                if as_of_ts is not None:
                    cmd.extend(["--as-of", str(as_of_ts)])
                brief, _ = run_locira(bin_path, lh, cmd, proj)
                loc_ctx = format_locira_brief(brief)

                for arm_name, ctx in [("naive_rag", rag_ctx), ("locira_v4", loc_ctx)]:
                    out, _, cerr = chat_complete(endpoint, model, SYSTEM_PROMPT, f"Context:\n{ctx}\n\nTask:\n{task_p}")
                    if cerr is not None:
                        res[arm_name]["misses"].append({"id": f"{spec['api']}_{era}", "reason": cerr})
                        continue
                    code = extract_python_code(out)
                    ok, reason = execute_python_tests(code, spec["tests"][era])
                    if ok:
                        res[arm_name]["pass"] += 1
                        res[arm_name][era] += 1
                    else:
                        res[arm_name]["misses"].append({"id": f"{spec['api']}_{era}", "reason": reason})

        return {"status": "completed", "endpoint": endpoint, "warmup_ms": round(ms, 1), "results": res}


def build_markdown(scorecard: Dict[str, Any]) -> str:
    lines = [
        "# Locira v4.0 Evolving-API Executable Coding Benchmark (`v1 -> v2 -> v3`)",
        "",
        f"- **Generated:** `{scorecard['timestamp_utc']}`",
        "- **Setup:** 4 breaking Python APIs across 3 real eras (`t1 -> t2 -> t3`) with neutral titles + 120 same-entity PR noise episodes; isolated `python3 -I` unit tests.",
        "",
        "| Model | Naive Flat RAG (`v3 / v2 / v1`, Total) | **Locira v4.0 (`v3 / v2 / v1`, Total)** | Uplift vs. Naive RAG |",
        "| :--- | :---: | :---: | :---: |",
    ]
    for mname, md in scorecard["models"].items():
        if md.get("status") != "completed":
            lines.append(f"| `{mname}` | FAILED (`{md.get('error')}`) | - | - |")
            continue
        r = md["results"]
        nr, lo = r["naive_rag"], r["locira_v4"]
        up = round(((lo["pass"] - nr["pass"]) / 12.0) * 100.0, 1)
        lines.append(
            f"| `{mname}` | `{nr['v3']}/4, {nr['v2']}/4, {nr['v1']}/4` (**{nr['pass']}/12**, {round(nr['pass']/12*100,1)}%) | "
            f"`{lo['v3']}/4, {lo['v2']}/4, {lo['v1']}/4` (**{lo['pass']}/12**, **{round(lo['pass']/12*100,1)}%**) | **{up:+.1f} pp** |"
        )
    lines.extend(["", "## Error Diagnostics", ""])
    for mname, md in scorecard["models"].items():
        lines.append(f"### `{mname}`")
        if md.get("status") != "completed":
            lines.append(f"- Error: `{md.get('error')}`\n")
            continue
        r = md["results"]
        lines.append(f"- Naive misses ({len(r['naive_rag']['misses'])}): `{r['naive_rag']['misses'][:6]}`")
        lines.append(f"- Locira misses ({len(r['locira_v4']['misses'])}): `{r['locira_v4']['misses']}`\n")
    return "\n".join(lines) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--specs", required=True, help="Comma-separated model@endpoint pairs")
    parser.add_argument("--bin", default="target/release/locira")
    parser.add_argument("--out", default="benchmarks/evolving_api_coding_scorecard.json")
    parser.add_argument("--md-out", default="benchmarks/EVOLVING_API_CODING_RESULTS.md")
    args = parser.parse_args()

    bin_path = str(Path(args.bin).resolve())
    scorecard: Dict[str, Any] = {
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "binary": bin_path,
        "models": {},
    }
    for spec in args.specs.split(","):
        spec = spec.strip()
        if not spec:
            continue
        model, ep = spec.split("@", 1)
        scorecard["models"][model] = run_model_on_server(bin_path, ep, model)

    out_p = Path(args.out)
    out_p.parent.mkdir(parents=True, exist_ok=True)
    out_p.write_text(json.dumps(scorecard, indent=2), encoding="utf-8")

    md_p = Path(args.md_out)
    md_p.parent.mkdir(parents=True, exist_ok=True)
    md_p.write_text(build_markdown(scorecard), encoding="utf-8")
    print(f"\nSaved -> {out_p} & {md_p}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
