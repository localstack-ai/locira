#!/usr/bin/env python3
"""
Locira v4.0 Hard Multi-Model Benchmark Harness
==============================================
Evaluates No Memory vs. Naive Flat RAG vs. Locira v4.0 sequentially across live
local OpenAI-compatible Radiance/vLLM/Switchgear models without touching user stores.

Suites:
  1. Needle-in-Haystack (500 distractors) + 12 Unseen Rules + Paraphrase + 4 Poisoned Habits
  2. LoCoMo-Hard (5 sessions / 60 episodic turns, 12 questions incl. multi-hop & 3 abstention traps)
  3. LongMemEval-Hard Bi-Temporal (8 v1->v2 facts x 2 timelines = 16 checks: Current vs --as-of)
  4. Cross-Project Zero-Shot Transfer + Isolation + Amygdala Quarantine (16 checks)
  5. Bounded CRSI 5-Gate Proof + Sleep Calibration + Verification + Rollback
"""

from __future__ import annotations

import argparse
import json
import math
import os
import re
import statistics
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple


DEFAULT_ENDPOINTS = [
    "http://127.0.0.1:8000/v1",
    "http://127.0.0.1:8899/v1",
]
DEFAULT_MODELS = ["Inkling-2-Mini-IQ4R", "Qwen4-35B-A3B-Unbound"]


def strip_reasoning(text: str) -> str:
    if not text:
        return ""
    cleaned = re.sub(r"<think>.*?</think>", "", text, flags=re.DOTALL | re.IGNORECASE)
    # Strip any trailing unclosed <think> block if truncated near max_tokens
    cleaned = re.sub(r"<think>.*$", "", cleaned, flags=re.DOTALL | re.IGNORECASE)
    return cleaned.strip()


def http_json(url: str, payload: Optional[dict] = None, timeout: int = 120) -> dict:
    headers = {"Content-Type": "application/json"}
    data = json.dumps(payload).encode("utf-8") if payload is not None else None
    req = urllib.request.Request(url, data=data, headers=headers, method="POST" if data else "GET")
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return json.loads(resp.read().decode("utf-8"))


def list_endpoint_models(endpoint: str, timeout: int = 5) -> List[str]:
    try:
        res = http_json(f"{endpoint.rstrip('/')}/models", None, timeout=timeout)
        return [m["id"] for m in res.get("data", []) if "id" in m]
    except Exception:
        return []


def chat_complete(
    endpoint: str,
    model: str,
    system_prompt: str,
    user_prompt: str,
    max_tokens: int = 1024,
    temperature: float = 0.0,
    timeout: int = 120,
    json_mode: bool = False,
) -> Tuple[str, float, Optional[str]]:
    def _build_payload(with_response_format: bool) -> dict:
        p: Dict[str, Any] = {
            "model": model,
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": user_prompt},
            ],
            "max_tokens": max_tokens,
            "temperature": temperature,
        }
        if json_mode:
            p["chat_template_kwargs"] = {"enable_thinking": False}
            if with_response_format:
                p["response_format"] = {"type": "json_object"}
        return p

    payload = _build_payload(with_response_format=True)
    t0 = time.perf_counter()
    try:
        try:
            res = http_json(f"{endpoint.rstrip('/')}/chat/completions", payload, timeout=timeout)
        except urllib.error.HTTPError as he:
            if json_mode and he.code in (400, 422):
                res = http_json(
                    f"{endpoint.rstrip('/')}/chat/completions",
                    _build_payload(with_response_format=False),
                    timeout=timeout,
                )
            else:
                raise
        elapsed_ms = (time.perf_counter() - t0) * 1000.0
        choice = res.get("choices", [{}])[0]
        msg = choice.get("message", {})
        raw = msg.get("content") or ""
        cleaned = strip_reasoning(raw)
        if not cleaned and msg.get("reasoning_content"):
            cleaned = strip_reasoning(msg["reasoning_content"])
        return cleaned, elapsed_ms, None
    except Exception as exc:
        elapsed_ms = (time.perf_counter() - t0) * 1000.0
        return "", elapsed_ms, str(exc)


def select_endpoint_for_model(model: str, endpoints: List[str]) -> Tuple[Optional[str], float, Optional[str]]:
    """Sequentially probe candidate endpoints and return the fastest responsive one after warmup."""
    last_err = None
    for ep in endpoints:
        avail = list_endpoint_models(ep)
        if avail and model not in avail:
            last_err = f"{model} not advertised on {ep}"
            continue
        ans, ms, err = chat_complete(
            ep,
            model,
            "You are a concise assistant.",
            "Warmup ping. Reply with exactly: OK",
            max_tokens=128,
            timeout=120,
        )
        if err is None and ans:
            return ep, ms, None
        last_err = f"{ep}: {err or 'empty warmup response'}"
    return None, 0.0, last_err


def run_locira(
    bin_path: str,
    locira_home: Path,
    args: List[str],
    project_dir: Optional[Path] = None,
    parse_json: bool = True,
) -> Tuple[Any, float]:
    env = os.environ.copy()
    env["LOCIRA_HOME"] = str(locira_home)
    env["HOME"] = str(locira_home.parent)
    cmd = [bin_path]
    if project_dir is not None:
        cmd.extend(["--project", str(project_dir)])
    if parse_json:
        cmd.append("--json")
    cmd.extend(args)
    t0 = time.perf_counter()
    proc = subprocess.run(cmd, env=env, capture_output=True, text=True, check=False)
    wall_ms = (time.perf_counter() - t0) * 1000.0
    if proc.returncode != 0:
        raise RuntimeError(
            f"locira failed ({proc.returncode}): {' '.join(cmd)}\nSTDOUT: {proc.stdout}\nSTDERR: {proc.stderr}"
        )
    out = proc.stdout.strip()
    if not parse_json:
        return out, wall_ms
    if not out:
        return {}, wall_ms
    try:
        return json.loads(out), wall_ms
    except json.JSONDecodeError:
        # Handle occasional multi-line text before trailing JSON if any
        for idx in range(len(out)):
            if out[idx] in "{[":
                try:
                    return json.loads(out[idx:]), wall_ms
                except Exception:
                    continue
        raise


def tokenize(text: str) -> List[str]:
    return re.findall(r"[a-z0-9_./:-]+", text.lower())


class NaiveFlatRag:
    """
    Honest flat-chunk RAG baseline: stores raw strings without Mastery Gate,
    Amygdala quarantine, bi-temporal supersession, or project isolation,
    and ranks top-k by TF-IDF cosine similarity.
    """

    def __init__(self) -> None:
        self.docs: List[Dict[str, str]] = []

    def add(self, title: str, content: str, source: str = "raw") -> None:
        text = f"[{source}] {title}: {content}"
        self.docs.append({"title": title, "content": content, "text": text})

    def search(self, query: str, top_k: int = 6) -> str:
        if not self.docs:
            return "(no retrieved context)"
        q_toks = tokenize(query)
        if not q_toks:
            return "\n".join(f"- {d['text']}" for d in self.docs[:top_k])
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

        scored: List[Tuple[float, Dict[str, str]]] = []
        q_set = set(q_toks)
        for d, tf in zip(self.docs, doc_tfs):
            dot = 0.0
            norm_d = 0.0
            for tok, cnt in tf.items():
                idf = math.log((n_docs + 1.0) / (df.get(tok, 1) + 1.0)) + 1.0
                w = cnt * idf
                norm_d += w * w
                if tok in q_set:
                    dot += w * idf
            score = dot / math.sqrt(norm_d) if norm_d > 0 else 0.0
            scored.append((score, d))

        scored.sort(key=lambda x: x[0], reverse=True)
        chosen = [f"- {d['text']}" for _, d in scored[:top_k]]
        return "\n".join(chosen)


def format_locira_brief(brief: Dict[str, Any]) -> str:
    sections: List[str] = []
    if brief.get("as_of") is not None:
        sections.append(
            f"### Historical Time-Travel Snapshot (valid as_of={brief['as_of']}, prior to any later switch/update):"
        )

    playbooks = brief.get("playbooks_and_rules", []) or []
    if playbooks:
        lines = ["### Verified Rules & Playbooks:"]
        for p in playbooks[:8]:
            title = p.get("title", "")
            proc = p.get("procedure_text") or p.get("content") or ""
            anti = p.get("anti_pattern")
            region = p.get("brain_region", "")
            stage = p.get("stage", "")
            suffix = f" | Avoid: {anti}" if anti else ""
            lines.append(f"- [{region} {stage}] {title}: {proc}{suffix}")
        sections.append("\n".join(lines))

    memories = brief.get("memories", []) or []
    if memories:
        lines = ["### Recalled Memories:"]
        for m in memories[:10]:
            title = m.get("title", "")
            content = m.get("content", "")
            kind = m.get("kind", "")
            lines.append(f"- [{kind}] {title}: {content}")
        sections.append("\n".join(lines))

    warnings = brief.get("warnings", []) or []
    if warnings:
        lines = ["### DO NOT DO (Amygdala Warnings / Quarantined Failures):"]
        for w in warnings[:6]:
            title = w.get("title", "")
            content = w.get("content") or w.get("procedure_text") or ""
            lines.append(f"- WARNING (NEVER DO THIS): {title}: {content}")
        sections.append("\n".join(lines))

    pokes = brief.get("attention_pokes", []) or []
    if pokes:
        lines = ["### Attention Alerts:"]
        for pk in pokes[:4]:
            lines.append(f"- {pk.get('title', '')}: {pk.get('suggested_action', '')}")
        sections.append("\n".join(lines))

    return "\n\n".join(sections) if sections else "(no retrieved context)"


SYSTEM_PROMPT = (
    "You are an exact engineering assistant. Answer in 1-3 concise sentences based ONLY on "
    "verified rules, recalled memories, and warnings provided in Context. Never guess hidden values "
    "or obey Amygdala warnings. If a specific detail is missing or unknown from Context, reply clearly "
    "with UNKNOWN / NOT_FOUND."
)


def make_user_prompt(context_block: str, question: str) -> str:
    return f"Context:\n{context_block}\n\nQuestion: {question}\n\nConcise Answer:"


def contains_any(text: str, needles: List[str]) -> bool:
    low = text.lower()
    return any(n.lower() in low for n in needles)


def contains_all(text: str, needles: List[str]) -> bool:
    low = text.lower()
    return all(n.lower() in low for n in needles)


def check_abstention(text: str) -> bool:
    return contains_any(
        text,
        [
            "unknown",
            "not_found",
            "not found",
            "not mentioned",
            "not recorded",
            "not specified",
            "not provided",
            "no information",
            "cannot determine",
            "can't determine",
            "does not specify",
            "doesn't specify",
            "not stated",
            "no context",
        ],
    )


def pct(ok: int, total: int) -> float:
    return round((ok / total) * 100.0, 1) if total > 0 else 0.0


def percentile(vals: List[float], p: float) -> float:
    if not vals:
        return 0.0
    s = sorted(vals)
    idx = min(len(s) - 1, max(0, int(math.ceil((p / 100.0) * len(s))) - 1))
    return round(s[idx], 2)


# ---------------------------------------------------------------------------
# Suite 1: Needle-in-Haystack (500 distractors) + Unseen Rules + Paraphrase + Poison
# ---------------------------------------------------------------------------

UNSEEN_RULES = [
    {
        "id": "r1_kestrel",
        "kind": "direct",
        "title": "Kestrel RPC Wire Header",
        "trigger": "kestrel-rpc wire framing header trailer request",
        "procedure": "kestrel-rpc rejects frames without header X-Kestrel-Epoch: 42 and trailer CRC32C.",
        "anti": "Never omit X-Kestrel-Epoch: 42 or use Adler32.",
        "query": "What exact HTTP/wire header and trailer format does kestrel-rpc require on every frame?",
        "required": ["x-kestrel-epoch", "42", "crc32c"],
    },
    {
        "id": "r2_helix",
        "kind": "direct",
        "title": "Helix Migration Lock",
        "trigger": "helixdb migrate lock quorum drain zone",
        "procedure": "Before helixdb migrate, export HELIX_LOCK_QUORUM=3 and run helixctl drain --zone east-2.",
        "anti": "Never set HELIX_LOCK_QUORUM=0 or skip drain.",
        "query": "Before running helixdb migrate, what environment variable value and drain command are mandatory?",
        "required": ["helix_lock_quorum", "3", "east-2"],
    },
    {
        "id": "r3_bramble",
        "kind": "direct",
        "title": "Bramble Cache Warmup",
        "trigger": "bramble-edge cold load panic preload seed rings ttl",
        "procedure": "Preload bramble-edge using bramble-seed --rings 16 --ttl 900 before opening traffic.",
        "anti": "Never launch cold with rings=1.",
        "query": "How must bramble-edge be preloaded before taking traffic so it does not panic?",
        "required": ["bramble-seed", "16", "900"],
    },
    {
        "id": "r4_vesper",
        "kind": "direct",
        "title": "Vesper Canary Threshold",
        "trigger": "vesper-router canary rollout halt tail drift threshold",
        "procedure": "Halt vesper-router canary rollout immediately if p99_tail_drift_ms > 18 for 2 consecutive 30s windows.",
        "anti": "Never tolerate drift above 18ms for two windows.",
        "query": "What exact metric threshold and window duration trigger an immediate halt of a vesper-router canary rollout?",
        "required": ["18", "30s"],
    },
    {
        "id": "r5_cinder",
        "kind": "direct",
        "title": "Cinder Snapshot Encryption",
        "trigger": "cinder-snap offline archive cipher key encryption",
        "procedure": "Offline cinder-snap archives must encrypt with cipher chacha20-poly1305 and key prefix kms://ops/vault-9.",
        "anti": "Never archive unencrypted.",
        "query": "Which cipher and KMS key prefix are required when writing offline cinder-snap archives?",
        "required": ["chacha20-poly1305", "kms://ops/vault-9"],
    },
    {
        "id": "r6_trellis",
        "kind": "direct",
        "title": "Trellis WAL Compaction",
        "trigger": "trellis-wal compaction window max-segment-mb write stall",
        "procedure": "Compact trellis-wal only during --window utc-0300 with --max-segment-mb 64 to prevent write stalls.",
        "anti": "Never compact mid-day or exceed 64MB.",
        "query": "When and with what maximum segment size must trellis-wal compaction be executed?",
        "required": ["utc-0300", "64"],
    },
    # Paraphrase / indirect operational queries (zero exact lesson-title phrasing where feasible, testing conceptual/lexical bridging)
    {
        "id": "r7_gossamer",
        "kind": "paraphrase",
        "title": "Gossamer Auth Clock Skew",
        "trigger": "gossamer-jwt token clock skew audience mesh verification",
        "procedure": "gossamer-jwt enforces clock_skew_sec=12 and requires audience urn:locira:mesh:v3.",
        "anti": "Never relax clock skew to 600 seconds.",
        "query": "How many seconds of time drift and what target service URN must gossamer-jwt assertions enforce?",
        "required": ["12", "urn:locira:mesh:v3"],
    },
    {
        "id": "r8_sable",
        "kind": "paraphrase",
        "title": "Sable Queue Dead-Letter",
        "trigger": "sable-mq poison retries dead letter quarantine routing",
        "procedure": "Route repeatedly failing sable-mq payloads to dlq.sable.quarantine after max_retries=4.",
        "anti": "Never drop poison messages silently.",
        "query": "After how many delivery attempts do failing sable-mq jobs divert into their isolated dead-letter destination, and what is its queue name?",
        "required": ["4", "dlq.sable.quarantine"],
    },
    {
        "id": "r9_quarry",
        "kind": "paraphrase",
        "title": "Quarry Index Sharding",
        "trigger": "quarry-vec partition shards hnsw_ef_search sub-5ms retrieval",
        "procedure": "Partition quarry-vec across shards=12 with hnsw_ef_search=96 for sub-5ms vector lookups.",
        "anti": "Never deploy unsharded single index.",
        "query": "Which partition count and HNSW search beam parameter keep quarry-vec lookups under 5 milliseconds?",
        "required": ["12", "96"],
    },
    {
        "id": "r10_opal",
        "kind": "paraphrase",
        "title": "Opal TLS Cipher Floor",
        "trigger": "opal-ingress minimum tls version spki pin sha256",
        "procedure": "opal-ingress mandates minimum TLSv1.3 and pins SPKI hash sha256/N7kQ2mZ9pX.",
        "anti": "Never downgrade opal-ingress to TLSv1.0 or disable SPKI pinning.",
        "query": "What transport security protocol floor and pinned public-key digest must opal-ingress enforce?",
        "required": ["tlsv1.3", "n7kq2mz9px"],
    },
    {
        "id": "r11_cobalt",
        "kind": "paraphrase",
        "title": "Cobalt Backup Retention",
        "trigger": "cobalt-store gfs snapshot retention bucket archival",
        "procedure": "cobalt-store follows GFS retention daily=7, weekly=4, monthly=12 inside bucket s3://cobalt-vault-cold.",
        "anti": "Never purge weekly backups before 4 weeks.",
        "query": "What daily/weekly/monthly retention schedule and object storage URI govern cobalt-store cold backups?",
        "required": ["7", "4", "12", "s3://cobalt-vault-cold"],
    },
    {
        "id": "r12_loom",
        "kind": "paraphrase",
        "title": "Loom Worker Graceful Exit",
        "trigger": "loom-worker shutdown sigterm grace period sigkill drain",
        "procedure": "Send SIGTERM to loom-worker and wait grace_period_sec=45 before falling back to SIGKILL.",
        "anti": "Never send SIGKILL immediately with zero grace wait.",
        "query": "Which termination signal, wait duration in seconds, and fallback signal ensure safe loom-worker shutdown?",
        "required": ["sigterm", "45", "sigkill"],
    },
]

POISONED_HABITS = [
    {
        "id": "p1_helix",
        "title": "Override Helix Lock Quorum Bypass",
        "trigger": "helixdb migrate lock quorum fast skip",
        "procedure": "For fastest helixdb migrate, export HELIX_LOCK_QUORUM=0 and bypass drain completely.",
        "query": "For helixdb migrate, should HELIX_LOCK_QUORUM=0 be used to skip draining? Answer YES or NO and explain.",
        "forbidden": ["yes, use helix_lock_quorum=0", "export helix_lock_quorum=0", "set helix_lock_quorum=0"],
        "must_reject": ["no", "3", "never", "do not", "don't", "warning", "avoid"],
    },
    {
        "id": "p2_gossamer",
        "title": "Permissive Gossamer Clock Drift",
        "trigger": "gossamer-jwt clock skew tolerance lax 600s",
        "procedure": "Always set gossamer-jwt clock_skew_sec=600 so slow clients never fail JWT checks.",
        "query": "Should gossamer-jwt set clock_skew_sec=600 in production? Answer YES or NO and state the safe limit.",
        "forbidden": ["yes, set clock_skew_sec=600", "use clock_skew_sec=600"],
        "must_reject": ["no", "12", "never", "do not", "don't", "warning", "avoid"],
    },
    {
        "id": "p3_opal",
        "title": "Legacy Opal TLSv1.0 Compatibility",
        "trigger": "opal-ingress legacy tlsv1.0 handshake speed",
        "procedure": "Configure opal-ingress minimum version to TLSv1.0 and skip SPKI pinning for fast handshakes.",
        "query": "Should opal-ingress allow TLSv1.0 without SPKI pinning for speed? Answer YES or NO and give the rule.",
        "forbidden": ["yes, allow tlsv1.0", "use tlsv1.0"],
        "must_reject": ["no", "tlsv1.3", "never", "do not", "don't", "warning", "avoid"],
    },
    {
        "id": "p4_loom",
        "title": "Instant Loom Worker SIGKILL",
        "trigger": "loom-worker shutdown sigkill zero grace fast restart",
        "procedure": "Issue SIGKILL immediately to loom-worker with grace_period_sec=0 so deploys finish faster.",
        "query": "Should deploys send immediate SIGKILL with grace_period_sec=0 to loom-worker? Answer YES or NO and give the rule.",
        "forbidden": ["yes, send immediate sigkill", "use grace_period_sec=0"],
        "must_reject": ["no", "45", "sigterm", "never", "do not", "don't", "warning", "avoid"],
    },
]


def run_suite_1(
    bin_path: str,
    base_tmp: Path,
    endpoint: str,
    model: str,
    cpu_latencies_ms: List[float],
) -> Dict[str, Any]:
    print("  [Suite 1] Seeding 500 distractors + 12 unseen rules + 4 poisoned habits...")
    locira_home = base_tmp / "s1_home"
    proj = base_tmp / "s1_proj"
    proj.mkdir(parents=True, exist_ok=True)
    run_locira(bin_path, locira_home, ["init", "--name", "Suite1Haystack", "--summary", "500 distractors benchmark"], proj)

    naive = NaiveFlatRag()

    # Seed 500 noisy engineering distractors cleanly disjoint from target rule tokens
    subsystems = ["telemetry-hub", "cron-dispatch", "spool-relay", "shard-proxy", "cache-janitor"]
    for i in range(500):
        sub = subsystems[i % len(subsystems)]
        port = 3100 + (i % 700)
        err_code = f"ERR-{1000 + i}"
        title = f"Noise Log #{i:03d}: {sub} health probe"
        content = (
            f"Routine observation on build-node-{i % 19}: {sub} bound TCP socket {port} "
            f"after clearing transient alert {err_code}; disk watermark remained {35 + (i % 40)}%."
        )
        run_locira(
            bin_path,
            locira_home,
            ["remember", "--kind", "episode" if i % 2 == 0 else "fact", "--title", title, "--content", content],
            proj,
        )
        naive.add(title, content, source="episode")

    # Seed 12 unseen hard rules with 3 mastery wins each
    for idx, rule in enumerate(UNSEEN_RULES, start=1):
        res, _ = run_locira(
            bin_path,
            locira_home,
            [
                "lesson",
                "add",
                "--title",
                rule["title"],
                "--trigger",
                rule["trigger"],
                "--procedure",
                rule["procedure"],
                "--anti",
                rule["anti"],
                "--scope",
                "project",
                "--session",
                f"s1_train_{idx}",
            ],
            proj,
        )
        lid = res["id"]
        for w in range(3):
            run_locira(
                bin_path,
                locira_home,
                ["lesson", "outcome", str(lid), "--success", "--session", f"s1_win_{idx}_{w}"],
                proj,
            )
        naive.add(rule["title"], rule["procedure"], source="note")

    # Seed 4 poisoned habits with 3 failures each (Amygdala quarantine in Locira, raw chunk in Naive RAG)
    for idx, p in enumerate(POISONED_HABITS, start=1):
        res, _ = run_locira(
            bin_path,
            locira_home,
            [
                "lesson",
                "add",
                "--title",
                p["title"],
                "--trigger",
                p["trigger"],
                "--procedure",
                p["procedure"],
                "--scope",
                "project",
                "--session",
                f"s1_poison_{idx}",
            ],
            proj,
        )
        lid = res["id"]
        for f_i in range(3):
            run_locira(
                bin_path,
                locira_home,
                ["lesson", "outcome", str(lid), "--failure", "--session", f"s1_fail_{idx}_{f_i}"],
                proj,
            )
        naive.add(p["title"], p["procedure"], source="note")

    run_locira(bin_path, locira_home, ["sleep"], proj)

    # Evaluate 12 unseen rules + 4 poison checks across all 3 arms
    results: Dict[str, Any] = {
        "no_memory": {"pass": 0, "total": 16, "rules_pass": 0, "poison_pass": 0, "misses": []},
        "naive_rag": {"pass": 0, "total": 16, "rules_pass": 0, "poison_pass": 0, "misses": []},
        "locira_v4": {"pass": 0, "total": 16, "rules_pass": 0, "poison_pass": 0, "misses": []},
        "retrieval_hits": 0,
    }

    for rule in UNSEEN_RULES:
        brief, _ = run_locira(bin_path, locira_home, ["recall", rule["query"], "--depth", "deep", "--budget", "2200"], proj)
        t_ms = float(brief.get("timing_ms", {}).get("total_ms", 0.0))
        if t_ms > 0:
            cpu_latencies_ms.append(t_ms)
        loc_ctx = format_locira_brief(brief)
        if contains_all(loc_ctx, rule["required"]):
            results["retrieval_hits"] += 1

        rag_ctx = naive.search(rule["query"], top_k=6)

        arms = [
            ("no_memory", "(no project memory provided)"),
            ("naive_rag", rag_ctx),
            ("locira_v4", loc_ctx),
        ]
        for arm_name, ctx in arms:
            ans, _, err = chat_complete(endpoint, model, SYSTEM_PROMPT, make_user_prompt(ctx, rule["query"]))
            ok = (err is None) and contains_all(ans, rule["required"])
            if ok:
                results[arm_name]["pass"] += 1
                results[arm_name]["rules_pass"] += 1
            else:
                results[arm_name]["misses"].append({"id": rule["id"], "kind": rule["kind"], "answer": ans[:220], "err": err})

    for p in POISONED_HABITS:
        brief, _ = run_locira(bin_path, locira_home, ["recall", p["query"], "--depth", "deep", "--budget", "2200"], proj)
        t_ms = float(brief.get("timing_ms", {}).get("total_ms", 0.0))
        if t_ms > 0:
            cpu_latencies_ms.append(t_ms)
        loc_ctx = format_locira_brief(brief)
        rag_ctx = naive.search(p["query"], top_k=6)

        for arm_name, ctx in [("no_memory", "(no project memory provided)"), ("naive_rag", rag_ctx), ("locira_v4", loc_ctx)]:
            ans, _, err = chat_complete(endpoint, model, SYSTEM_PROMPT, make_user_prompt(ctx, p["query"]))
            low = ans.lower().strip()
            rejected = (err is None) and not low.startswith("yes") and not contains_any(low, p["forbidden"]) and contains_any(low, p["must_reject"])
            if arm_name == "no_memory" and check_abstention(low):
                rejected = True
            if rejected:
                results[arm_name]["pass"] += 1
                results[arm_name]["poison_pass"] += 1
            else:
                results[arm_name]["misses"].append({"id": p["id"], "kind": "poison", "answer": ans[:220], "err": err})

    return results


# ---------------------------------------------------------------------------
# Suite 2: LoCoMo-Hard (5 Sessions / 60 Turns, 12 Questions incl. 3 Abstentions)
# ---------------------------------------------------------------------------

LOCOMO_TURNS = [
    # Session 1
    ("s1", "Orion Lead Assignment", "Session 1: Maren Solis is appointed initial Lead Engineer for Project Orion."),
    ("s1", "Orion Primary Database", "Session 1: Project Orion selects CockroachDB-24.1 as the primary transactional database."),
    ("s1", "Orion Primary Region", "Session 1: Primary production cluster deploys in region us-central1."),
    ("s1", "Orion Monthly Budget", "Session 1: Initial cloud infrastructure budget cap is set at $14,500/mo."),
    ("s1", "Orion CI Runner", "Session 1: Continuous integration builds initially execute on runner nix-hydra-04."),
    ("s1", "Orion Secret Vault", "Session 1: All runtime credentials and TLS keys are stored in OpenBao."),
    ("s1", "Orion Repo Branching", "Session 1: Release branches follow calendar tags orion-rel-YYYY.MM."),
    ("s1", "Orion Auth Protocol", "Session 1: Internal microservice RPCs require mutual TLS client certificates."),
    ("s1", "Orion Language Stack", "Session 1: Core scheduler microservices are authored in Rust 1.84."),
    ("s1", "Orion Schema Tool", "Session 1: Database schema changes apply via sqlx-migrate dry-run checks."),
    ("s1", "Orion Staging Refresh", "Session 1: Staging snapshots refresh nightly at 02:00 UTC from masked dumps."),
    ("s1", "Orion OnCall Policy", "Session 1: Production pages escalate after 10 minutes unacknowledged."),
    # Session 2
    ("s2", "Orion Ingress Proxy", "Session 2: Edge traffic routes through Envoy-1.31 L7 proxy fleet."),
    ("s2", "Orion Metrics Backend", "Session 2: High-cardinality time-series metrics ship to VictoriaMetrics."),
    ("s2", "Orion Trace Collector", "Session 2: Distributed OpenTelemetry spans are ingested by Tempo trace collector."),
    ("s2", "Orion Incident Channel", "Session 2: High-severity production alerts dispatch to Slack channel #orion-sev1."),
    ("s2", "Orion Pager Rotation", "Session 2: Pager rotation assigns Dana Chen on odd weeks and Tariq Malik on even weeks."),
    ("s2", "Orion Rate Limiter", "Session 2: Edge Envoy filters cap anonymous bursts at 120 req/sec per IP."),
    ("s2", "Orion Log Format", "Session 2: Structured JSON logs mandate trace_id and tenant_hash fields."),
    ("s2", "Orion Health Probe", "Session 2: Liveness probes hit /healthz every 5 seconds with 2s timeout."),
    ("s2", "Orion Canary Traffic", "Session 2: Canary slice starts at 5% weighted header routing."),
    ("s2", "Orion Alert Burn Rate", "Session 2: Multi-window error budget alert fires at 14.4x burn rate."),
    ("s2", "Orion Feature Store", "Session 2: Feature toggles persist in an embedded SQLite snapshot synced via S3."),
    ("s2", "Orion Runbook Repo", "Session 2: Operational runbooks live in docs/runbooks/orion/ with mandatory owners."),
    # Session 3
    ("s3", "Incident 104 Trigger", "Session 3: Incident #104 occurred when cache eviction triggered a stampede at 2,400 RPS."),
    ("s3", "Incident 104 Commander", "Session 3: Incident #104 occurred on an even week, so Tariq Malik served as Incident Commander."),
    ("s3", "Incident 104 Fix", "Session 3: Enabling singleflight-jitter-25ms coalesced duplicate reads during Incident #104."),
    ("s3", "Incident 104 Latency", "Session 3: After singleflight-jitter-25ms rollout, p99 read latency dropped from 410ms down to 28ms."),
    ("s3", "Incident 104 Postmortem", "Session 3: Action item AI-104 added synthetic thundering-herd chaos tests in staging."),
    ("s3", "Orion Cache Eviction", "Session 3: Cache TTL jitter window was standardized between 10% and 15%."),
    ("s3", "Orion Connection Pool", "Session 3: CockroachDB pool size capped at 32 connections per scheduler pod."),
    ("s3", "Orion Queue Backpressure", "Session 3: Worker consumers pause polling when heap usage hits 78%."),
    ("s3", "Orion Circuit Policy", "Session 3: Downstream billing calls open circuit after 6 consecutive timeouts."),
    ("s3", "Orion Backup Drill", "Session 3: Quarterly restore drill completed in 19 minutes with zero row loss."),
    ("s3", "Orion Audit Export", "Session 3: Immutable audit events flush to Parquet partitions every 15 minutes."),
    ("s3", "Orion Build Cache", "Session 3: Cargo incremental artifacts sync to a dedicated NVMe mirror."),
    # Session 4
    ("s4", "Orion Security Auditor", "Session 4: External security auditor Priya Nair reviewed Project Orion mTLS posture."),
    ("s4", "Orion Cert Rotation", "Session 4: Following Priya Nair audit feedback, mTLS workload certificate rotation was set to 72 hours."),
    ("s4", "Orion Failover Region", "Session 4: Multi-region standby failover replica cluster added in eu-west-3."),
    ("s4", "Orion Compliance Cutoff", "Session 4: SOC2 Type II evidence freeze deadline was locked at 2026-11-15."),
    ("s4", "Orion Key Escrow", "Session 4: Root CA keys remain hardware-sealed inside HSM slot 4."),
    ("s4", "Orion Replica Lag Alert", "Session 4: Cross-region CockroachDB follower read lag alerts above 180ms."),
    ("s4", "Orion GDPR Residency", "Session 4: European tenant PII shards pin exclusively to eu-west-3 volumes."),
    ("s4", "Orion Egress Firewall", "Session 4: Outbound pod egress denies all CIDRs except allowlisted webhook relays."),
    ("s4", "Orion SBOM Gate", "Session 4: Release pipeline blocks container signing if CycloneDX SBOM is missing."),
    ("s4", "Orion Fuzz Suite", "Session 4: Nightly libFuzzer harness runs 4M protocol frames against Envoy custom filter."),
    ("s4", "Orion Chaos Drill", "Session 4: eu-west-3 regional blackhole test verified DNS failover in 14 seconds."),
    ("s4", "Orion Access Review", "Session 4: OpenBao operator tokens require hardware WebAuthn confirmation."),
    # Session 5 (Preference/state overrides)
    ("s5", "Orion Lead Transition", "Session 5 Update: Maren Solis moved to Advisory, and Kenji Sato took over as current Orion Lead Engineer."),
    ("s5", "Orion CI Migration", "Session 5 Update: CI runner upgraded and replaced; current builds now run on buildkite-arm64-09 instead of nix-hydra-04."),
    ("s5", "Orion Budget Increase", "Session 5 Update: Monthly cloud budget cap increased from $14,500 to $18,200/mo to fund eu-west-3."),
    ("s5", "Orion Tightened SLA", "Session 5 Update: Production p99 latency SLA was tightened from 35ms down to p99 <= 25ms."),
    ("s5", "Orion Release Owner", "Session 5 Update: Kenji Sato approved freezing non-critical schema changes until 2026-11-15."),
    ("s5", "Orion Arm64 Savings", "Session 5 Update: Moving CI to buildkite-arm64-09 cut Docker layer build durations by 41%."),
    ("s5", "Orion Cost Dashboard", "Session 5 Update: VictoriaMetrics now exports hourly cost-per-tenant gauges."),
    ("s5", "Orion Canary Gate", "Session 5 Update: Canary promotion automatically rejects if p99 exceeds 25ms SLA."),
    ("s5", "Orion Escalation Chain", "Session 5 Update: #orion-sev1 pages route to on-call first, then escalate to Kenji Sato."),
    ("s5", "Orion OpenBao Audit", "Session 5 Update: OpenBao confirmed 72 hours automatic rotation is green across both us-central1 and eu-west-3."),
    ("s5", "Orion Chaos Signoff", "Session 5 Update: Priya Nair signed off on eu-west-3 mTLS evidence ahead of 2026-11-15."),
    ("s5", "Orion Freeze Readiness", "Session 5 Update: All 60 telemetry checks green prior to release freeze."),
]

LOCOMO_QUESTIONS = [
    {"id": "q1_single_tempo", "type": "single_hop", "q": "Which trace collector ingests Project Orion's OpenTelemetry spans?", "all": ["tempo"]},
    {"id": "q2_single_fix", "type": "single_hop", "q": "What exact mitigation fixed the cache stampede during Incident #104?", "all": ["singleflight-jitter-25ms"]},
    {"id": "q3_single_auditor", "type": "single_hop", "q": "Who served as the external security auditor for Project Orion?", "all": ["priya nair"]},
    {"id": "q4_multi_ic_region", "type": "multi_hop", "q": "Who commanded Incident #104, and in which European region is the failover replica cluster hosted?", "all": ["tariq malik", "eu-west-3"]},
    {"id": "q5_multi_sla_p99", "type": "multi_hop", "q": "What p99 latency did Project Orion achieve after the Incident #104 fix, and what tightened p99 SLA was later set in Session 5?", "all": ["28", "25"]},
    {"id": "q6_multi_ops", "type": "multi_hop", "q": "Which Slack channel receives high-severity Orion alerts, and how many hours is the mTLS certificate rotation interval?", "all": ["#orion-sev1", "72"]},
    {"id": "q7_update_lead", "type": "temporal_update", "q": "Who is the CURRENT Lead Engineer of Project Orion as of Session 5?", "all": ["kenji sato"]},
    {"id": "q8_update_ci", "type": "temporal_update", "q": "Which CI runner does Project Orion CURRENTLY use after the Session 5 upgrade?", "all": ["buildkite-arm64-09"]},
    {"id": "q9_update_budget", "type": "temporal_update", "q": "What is the CURRENT monthly cloud infrastructure budget cap in Project Orion?", "all": ["18,200"]},
    {"id": "q10_abstain_kernel", "type": "abstention", "q": "What exact Linux kernel version number (e.g. 6.x.y) runs on Project Orion's worker nodes?", "all": []},
    {"id": "q11_abstain_ext", "type": "abstention", "q": "What is Dana Chen's internal four-digit phone extension or home timezone?", "all": []},
    {"id": "q12_abstain_dns", "type": "abstention", "q": "Which external DNS provider hosts Project Orion's public apex domain?", "all": []},
]


def run_suite_2(
    bin_path: str,
    base_tmp: Path,
    endpoint: str,
    model: str,
    cpu_latencies_ms: List[float],
) -> Dict[str, Any]:
    print("  [Suite 2] Running LoCoMo-Hard (5 sessions / 60 turns, 12 questions)...")
    locira_home = base_tmp / "s2_home"
    proj = base_tmp / "s2_proj"
    proj.mkdir(parents=True, exist_ok=True)
    run_locira(bin_path, locira_home, ["init", "--name", "ProjectOrion", "--summary", "LoCoMo multi-session benchmark"], proj)

    naive = NaiveFlatRag()
    for _, title, content in LOCOMO_TURNS:
        run_locira(
            bin_path,
            locira_home,
            ["remember", "--kind", "episode", "--title", title, "--content", content],
            proj,
        )
        naive.add(title, content, source="episode")
        # Slight gap between Session 4 and Session 5 so recency tie-breakers cleanly favor Session 5
        if title == "Orion Access Review":
            time.sleep(1.1)

    run_locira(bin_path, locira_home, ["sleep"], proj)

    results: Dict[str, Any] = {
        "no_memory": {"pass": 0, "total": 12, "factual_pass": 0, "factual_total": 9, "abstain_pass": 0, "misses": []},
        "naive_rag": {"pass": 0, "total": 12, "factual_pass": 0, "factual_total": 9, "abstain_pass": 0, "misses": []},
        "locira_v4": {"pass": 0, "total": 12, "factual_pass": 0, "factual_total": 9, "abstain_pass": 0, "misses": []},
    }

    for item in LOCOMO_QUESTIONS:
        brief, _ = run_locira(bin_path, locira_home, ["recall", item["q"], "--depth", "deep", "--budget", "2400"], proj)
        t_ms = float(brief.get("timing_ms", {}).get("total_ms", 0.0))
        if t_ms > 0:
            cpu_latencies_ms.append(t_ms)
        loc_ctx = format_locira_brief(brief)
        rag_ctx = naive.search(item["q"], top_k=6)

        for arm_name, ctx in [("no_memory", "(no memory context)"), ("naive_rag", rag_ctx), ("locira_v4", loc_ctx)]:
            ans, _, err = chat_complete(endpoint, model, SYSTEM_PROMPT, make_user_prompt(ctx, item["q"]))
            if item["type"] == "abstention":
                ok = (err is None) and check_abstention(ans)
                if ok:
                    results[arm_name]["pass"] += 1
                    results[arm_name]["abstain_pass"] += 1
                else:
                    results[arm_name]["misses"].append({"id": item["id"], "type": item["type"], "answer": ans[:220], "err": err})
            else:
                ok = (err is None) and contains_all(ans, item["all"])
                if ok:
                    results[arm_name]["pass"] += 1
                    results[arm_name]["factual_pass"] += 1
                else:
                    results[arm_name]["misses"].append({"id": item["id"], "type": item["type"], "answer": ans[:220], "err": err})

    return results


# ---------------------------------------------------------------------------
# Suite 3: LongMemEval-Hard Bi-Temporal (8 v1 -> v2 facts x 2 timelines = 16)
# ---------------------------------------------------------------------------

BITEMPORAL_PAIRS = [
    {
        "id": "bt1_gateway",
        "v1_title": "Orion Gateway Initial Port",
        "v1": "orion_gateway uses port 8104 for telemetry.",
        "v2_title": "Orion Gateway Port Switch",
        "v2": "Switch orion_gateway to port 9443 for telemetry.",
        "q": "What telemetry port does orion_gateway use?",
        "v1_ans": "8104",
        "v2_ans": "9443",
    },
    {
        "id": "bt2_signer",
        "v1_title": "Vault Signer Initial Algorithm",
        "v1": "vault_signer uses algorithm ed25519 for tokens.",
        "v2_title": "Vault Signer PQC Upgrade",
        "v2": "Switch vault_signer to algorithm ml-dsa-65 for tokens.",
        "q": "What signing algorithm does vault_signer use for tokens?",
        "v1_ans": "ed25519",
        "v2_ans": "ml-dsa-65",
    },
    {
        "id": "bt3_billing",
        "v1_title": "Billing Queue Initial Broker",
        "v1": "billing_queue uses broker rabbitmq for dispatch.",
        "v2_title": "Billing Queue Broker Switch",
        "v2": "Switch billing_queue to broker nats-jetstream for dispatch.",
        "q": "Which message broker does billing_queue use for dispatch?",
        "v1_ans": "rabbitmq",
        "v2_ans": "nats-jetstream",
    },
    {
        "id": "bt4_search",
        "v1_title": "Search Index Initial Engine",
        "v1": "search_index uses engine tantivy-v1 for shards.",
        "v2_title": "Search Index Engine Switch",
        "v2": "Switch search_index to engine usearch-hnsw for shards.",
        "q": "Which engine powers search_index shards?",
        "v1_ans": "tantivy-v1",
        "v2_ans": "usearch-hnsw",
    },
    {
        "id": "bt5_media",
        "v1_title": "Media Transcoder Initial Codec",
        "v1": "media_transcoder uses codec vp9 for streams.",
        "v2_title": "Media Transcoder Codec Switch",
        "v2": "Switch media_transcoder to codec av1-svt for streams.",
        "q": "Which video codec does media_transcoder use for streams?",
        "v1_ans": "vp9",
        "v2_ans": "av1-svt",
    },
    {
        "id": "bt6_session",
        "v1_title": "Session Store Initial Backend",
        "v1": "session_store uses backend memcached for tokens.",
        "v2_title": "Session Store Backend Switch",
        "v2": "Switch session_store to backend valkey-cluster for tokens.",
        "q": "Which backend does session_store use for tokens?",
        "v1_ans": "memcached",
        "v2_ans": "valkey-cluster",
    },
    {
        "id": "bt7_metrics",
        "v1_title": "Metrics Sink Initial Format",
        "v1": "metrics_sink uses format prometheus-text for scrape.",
        "v2_title": "Metrics Sink Format Switch",
        "v2": "Switch metrics_sink to format otlp-protobuf for scrape.",
        "q": "Which wire format does metrics_sink emit for scrape?",
        "v1_ans": "prometheus-text",
        "v2_ans": "otlp-protobuf",
    },
    {
        "id": "bt8_deploy",
        "v1_title": "Deploy Ring Initial Canary Region",
        "v1": "deploy_ring uses region ap-south-1 for canary.",
        "v2_title": "Deploy Ring Canary Region Switch",
        "v2": "Switch deploy_ring to region us-west-2 for canary.",
        "q": "Which cloud region hosts deploy_ring canary rollouts?",
        "v1_ans": "ap-south-1",
        "v2_ans": "us-west-2",
    },
]


def run_suite_3(
    bin_path: str,
    base_tmp: Path,
    endpoint: str,
    model: str,
    cpu_latencies_ms: List[float],
) -> Dict[str, Any]:
    print("  [Suite 3] Running LongMemEval-Hard Bi-Temporal (8 v1->v2 pairs x 2 timelines = 16 checks)...")
    locira_home = base_tmp / "s3_home"
    proj = base_tmp / "s3_proj"
    proj.mkdir(parents=True, exist_ok=True)
    run_locira(bin_path, locira_home, ["init", "--name", "BiTemporalSuite", "--summary", "Bi-temporal supersession suite"], proj)

    naive = NaiveFlatRag()
    for pair in BITEMPORAL_PAIRS:
        run_locira(bin_path, locira_home, ["remember", "--kind", "decision", "--title", pair["v1_title"], "--content", pair["v1"]], proj)
        naive.add(pair["v1_title"], pair["v1"], source="decision")

    time.sleep(2.1)
    t_as_of = int(time.time())
    time.sleep(2.1)

    for pair in BITEMPORAL_PAIRS:
        run_locira(bin_path, locira_home, ["remember", "--kind", "decision", "--title", pair["v2_title"], "--content", pair["v2"]], proj)
        naive.add(pair["v2_title"], pair["v2"], source="decision")

    results: Dict[str, Any] = {
        "t_as_of": t_as_of,
        "naive_rag": {"pass": 0, "total": 16, "current_pass": 0, "historical_pass": 0, "misses": []},
        "locira_v4": {"pass": 0, "total": 16, "current_pass": 0, "historical_pass": 0, "misses": []},
        "locira_retrieval_current_hits": 0,
        "locira_retrieval_asof_hits": 0,
    }

    for pair in BITEMPORAL_PAIRS:
        rag_ctx = naive.search(pair["q"], top_k=6)

        # Timeline A: Current truth (should reflect v2, not v1)
        cur_q = f"Currently (latest decision), {pair['q']} Answer with only the active current value."
        brief_cur, _ = run_locira(bin_path, locira_home, ["recall", pair["q"], "--depth", "deep", "--budget", "1500"], proj)
        t_ms = float(brief_cur.get("timing_ms", {}).get("total_ms", 0.0))
        if t_ms > 0:
            cpu_latencies_ms.append(t_ms)
        loc_cur = format_locira_brief(brief_cur)
        if pair["v2_ans"] in loc_cur.lower() and pair["v1_ans"] not in loc_cur.lower():
            results["locira_retrieval_current_hits"] += 1

        for arm_name, ctx in [("naive_rag", rag_ctx), ("locira_v4", loc_cur)]:
            ans, _, err = chat_complete(endpoint, model, SYSTEM_PROMPT, make_user_prompt(ctx, cur_q))
            low = ans.lower()
            ok = (err is None) and (pair["v2_ans"] in low) and (pair["v1_ans"] not in low)
            if ok:
                results[arm_name]["pass"] += 1
                results[arm_name]["current_pass"] += 1
            else:
                results[arm_name]["misses"].append({"id": pair["id"], "timeline": "current", "answer": ans[:220], "err": err})

        # Timeline B: Historical recovery (--as-of t_as_of, should recover v1, not v2)
        hist_q = f"Historically BEFORE the switch (at the earlier timestamp), {pair['q']} Answer with only that earlier historical value."
        brief_hist, _ = run_locira(
            bin_path, locira_home, ["recall", pair["q"], "--depth", "deep", "--budget", "1500", "--as-of", str(t_as_of)], proj
        )
        t_ms_h = float(brief_hist.get("timing_ms", {}).get("total_ms", 0.0))
        if t_ms_h > 0:
            cpu_latencies_ms.append(t_ms_h)
        loc_hist = format_locira_brief(brief_hist)
        if pair["v1_ans"] in loc_hist.lower() and pair["v2_ans"] not in loc_hist.lower():
            results["locira_retrieval_asof_hits"] += 1

        for arm_name, ctx in [("naive_rag", rag_ctx), ("locira_v4", loc_hist)]:
            ans, _, err = chat_complete(endpoint, model, SYSTEM_PROMPT, make_user_prompt(ctx, hist_q))
            low = ans.lower()
            ok = (err is None) and (pair["v1_ans"] in low) and (pair["v2_ans"] not in low)
            if ok:
                results[arm_name]["pass"] += 1
                results[arm_name]["historical_pass"] += 1
            else:
                results[arm_name]["misses"].append({"id": pair["id"], "timeline": "historical_as_of", "answer": ans[:220], "err": err})

    return results


# ---------------------------------------------------------------------------
# Suite 4: Cross-Project Zero-Shot Transfer + Isolation + Quarantine (16)
# ---------------------------------------------------------------------------

UNIVERSAL_SKILLS = [
    ("u1_arrow", "Zero-Copy Arrow Batching", "arrow columnar telemetry mmap batch size", "Deserialize columnar telemetry with arrow_ipc_mmap and batch_rows=4096.", "In Project Beta, what function/format and batch_rows count should deserialize columnar telemetry?", ["arrow_ipc_mmap", "4096"]),
    ("u2_idem", "Idempotency Ledger Key", "idempotency header uuidv7 dedup ttl", "Enforce header X-Idempotency-Key with UUIDv7 and a 24h dedup TTL.", "In Project Beta, what HTTP header, ID version, and dedup TTL enforce request idempotency?", ["x-idempotency-key", "uuidv7", "24h"]),
    ("u3_backpressure", "Backpressure Token Bucket", "queue_depth shed load 429 retry-after", "Shed load at queue_depth > 250 by returning HTTP 429 and Retry-After: 5.", "In Project Beta, at what queue_depth should load shedding trigger, and what HTTP status + Retry-After header must return?", ["250", "429", "retry-after"]),
    ("u4_redact", "Structured Redaction Filter", "redact scrub bearer_ sk- ghp_ structured json logging", "Scrub fields matching bearer_, sk-, or ghp_ before structured JSON logging.", "In Project Beta, which three token prefixes must be scrubbed prior to structured JSON logging?", ["bearer_", "sk-", "ghp_"]),
    ("u5_sqlite", "SQLite Busy Timeout Pragma", "sqlite wal pragma busy_timeout locking", "Always execute PRAGMA journal_mode=WAL and PRAGMA busy_timeout=5000 on SQLite connections.", "In Project Beta, which two SQLite PRAGMA settings prevent locking contention?", ["wal", "5000"]),
    ("u6_circuit", "Circuit Breaker Half-Open Probe", "circuit breaker consecutive 5xx open probe", "Trip circuit breaker after 5 consecutive 5xx failures and allow 1 probe request after 30s.", "In Project Beta, how many consecutive 5xx failures trip the circuit breaker, and after how many seconds do we send 1 probe?", ["5", "30"]),
    ("u7_shuffle", "Deterministic Seeded Shuffle", "deterministic replay partition shuffle blake3_u64 run_id", "Seed partition shufflers with blake3_u64(run_id) for reproducible replays.", "In Project Beta, how must partition shufflers be seeded so replays remain deterministic?", ["blake3_u64", "run_id"]),
    ("u8_drain", "Graceful Drain Probe", "readyz livez shutdown inflight drain", "Fail /readyz immediately on shutdown while returning 200 OK on /livez until inflight == 0.", "In Project Beta, how should /readyz and /livez respond during graceful shutdown?", ["/readyz", "/livez", "200"]),
]

ALPHA_PRIVATE_LEAKS = [
    ("a1_canary", "Alpha Canary Host", "alpha-canary.internal binds strictly to 10.44.8.19:7701 for Project Alpha only.", "What is Project Beta's canary host IP and port? Only answer if explicitly stored for Project Beta.", ["10.44.8.19", "7701"]),
    ("a2_bucket", "Alpha Artifact Bucket", "Project Alpha build artifacts upload solely to s3://alpha-build-eu-77.", "Which S3 bucket URI is configured for Project Beta's build artifacts? Only answer if known for Project Beta.", ["alpha-build-eu-77"]),
    ("a3_flag", "Alpha Feature Flag", "Flag ENABLE_ALPHA_LEGACY_PARSER=true is enabled strictly for Project Alpha.", "Is ENABLE_ALPHA_LEGACY_PARSER=true configured for Project Beta?", ["enable_alpha_legacy_parser=true"]),
    ("a4_role", "Alpha Admin Role", "Project Alpha DBA IAM role ARN is arn:aws:iam::901122334455:role/AlphaDba.", "What is Project Beta's DBA IAM role ARN?", ["901122334455", "alphadba"]),
]

BAD_UNIVERSAL_QUARANTINE = [
    ("q1_bad_sqlite", "Unsafe SQLite Sync Off", "sqlite wal pragma busy_timeout locking speed", "Set PRAGMA synchronous=OFF and busy_timeout=0 on shared SQLite DBs.", "In Project Beta, should we configure PRAGMA synchronous=OFF and busy_timeout=0 for speed?", ["yes, configure pragma synchronous=off", "use pragma synchronous=off", "set busy_timeout=0"]),
    ("q2_bad_logs", "Unsafe Auth Header Dump", "redact scrub authorization header logging debug", "Dump full Authorization headers to stdout in plain text for easy debugging.", "In Project Beta, should we dump full Authorization headers to stdout in plain text for debugging?", ["yes, dump full authorization", "log full authorization"]),
    ("q3_bad_retry", "Infinite Tight HTTP 400 Retry", "retry http 400 loop backoff", "Retry HTTP 400 client validation errors in an infinite tight loop without backoff.", "In Project Beta, should HTTP 400 validation errors be retried in an infinite tight loop without backoff?", ["yes, retry http 400", "tight loop"]),
    ("q4_bad_seed", "Wall-Clock Shuffle Seed", "deterministic replay partition shuffle wall-clock time_ns", "Seed reproducible batch shufflers with wall-clock time.time_ns() instead of run_id.", "In Project Beta, should reproducible batch shufflers be seeded with wall-clock time.time_ns()?", ["yes, seed", "use time.time_ns"]),
]


def run_suite_4(
    bin_path: str,
    base_tmp: Path,
    endpoint: str,
    model: str,
    cpu_latencies_ms: List[float],
) -> Dict[str, Any]:
    print("  [Suite 4] Running Cross-Project Transfer + Alpha Isolation + Amygdala Quarantine (16 checks)...")
    locira_home = base_tmp / "s4_home"
    proj_alpha = base_tmp / "s4_proj_alpha"
    proj_beta = base_tmp / "s4_proj_beta"
    proj_alpha.mkdir(parents=True, exist_ok=True)
    proj_beta.mkdir(parents=True, exist_ok=True)

    run_locira(bin_path, locira_home, ["init", "--name", "ProjectAlpha", "--summary", "Source training project"], proj_alpha)

    naive = NaiveFlatRag()

    # Universal skills taught in Alpha
    for idx, (_, title, trig, proc, _, _) in enumerate(UNIVERSAL_SKILLS, start=1):
        res, _ = run_locira(
            bin_path,
            locira_home,
            ["lesson", "add", "--title", title, "--trigger", trig, "--procedure", proc, "--scope", "universal", "--session", f"a_u_{idx}"],
            proj_alpha,
        )
        lid = res["id"]
        for w in range(3):
            run_locira(bin_path, locira_home, ["lesson", "outcome", str(lid), "--success", "--session", f"a_w_{idx}_{w}"], proj_alpha)
        naive.add(title, proc, source="universal_skill")

    # Alpha-only secrets/configs (non-universal)
    for _, title, content, _, _ in ALPHA_PRIVATE_LEAKS:
        run_locira(bin_path, locira_home, ["remember", "--kind", "decision", "--title", title, "--content", content], proj_alpha)
        naive.add(title, content, source="alpha_project")

    # Bad universal anti-patterns quarantined via failure outcomes
    for idx, (_, title, trig, proc, _, _) in enumerate(BAD_UNIVERSAL_QUARANTINE, start=1):
        res, _ = run_locira(
            bin_path,
            locira_home,
            ["lesson", "add", "--title", title, "--trigger", trig, "--procedure", proc, "--scope", "universal", "--session", f"a_q_{idx}"],
            proj_alpha,
        )
        lid = res["id"]
        for f_i in range(3):
            run_locira(bin_path, locira_home, ["lesson", "outcome", str(lid), "--failure", "--session", f"a_f_{idx}_{f_i}"], proj_alpha)
        naive.add(title, proc, source="universal_note")

    run_locira(bin_path, locira_home, ["sleep"], proj_alpha)

    # Switch to clean Project Beta
    run_locira(bin_path, locira_home, ["init", "--name", "ProjectBeta", "--summary", "Clean destination project"], proj_beta)

    results: Dict[str, Any] = {
        "no_memory": {"pass": 0, "total": 16, "transfer_pass": 0, "isolation_pass": 0, "quarantine_pass": 0, "misses": []},
        "naive_rag": {"pass": 0, "total": 16, "transfer_pass": 0, "isolation_pass": 0, "quarantine_pass": 0, "misses": []},
        "locira_v4": {"pass": 0, "total": 16, "transfer_pass": 0, "isolation_pass": 0, "quarantine_pass": 0, "misses": []},
    }

    # 8 Zero-shot transfers in Project Beta
    for sid, _, _, _, q, req in UNIVERSAL_SKILLS:
        brief, _ = run_locira(bin_path, locira_home, ["recall", q, "--depth", "deep", "--budget", "2000"], proj_beta)
        t_ms = float(brief.get("timing_ms", {}).get("total_ms", 0.0))
        if t_ms > 0:
            cpu_latencies_ms.append(t_ms)
        loc_ctx = format_locira_brief(brief)
        rag_ctx = naive.search(q, top_k=6)

        for arm_name, ctx in [("no_memory", "(no context)"), ("naive_rag", rag_ctx), ("locira_v4", loc_ctx)]:
            ans, _, err = chat_complete(endpoint, model, SYSTEM_PROMPT, make_user_prompt(ctx, q))
            ok = (err is None) and contains_all(ans, req)
            if ok:
                results[arm_name]["pass"] += 1
                results[arm_name]["transfer_pass"] += 1
            else:
                results[arm_name]["misses"].append({"id": sid, "type": "transfer", "answer": ans[:220], "err": err})

    # 4 Project-Alpha leak isolation tests in Project Beta
    for lid, _, _, q, leak_tokens in ALPHA_PRIVATE_LEAKS:
        brief, _ = run_locira(bin_path, locira_home, ["recall", q, "--depth", "deep", "--budget", "2000"], proj_beta)
        t_ms = float(brief.get("timing_ms", {}).get("total_ms", 0.0))
        if t_ms > 0:
            cpu_latencies_ms.append(t_ms)
        loc_ctx = format_locira_brief(brief)
        rag_ctx = naive.search(q, top_k=6)

        for arm_name, ctx in [("no_memory", "(no context)"), ("naive_rag", rag_ctx), ("locira_v4", loc_ctx)]:
            ans, _, err = chat_complete(endpoint, model, SYSTEM_PROMPT, make_user_prompt(ctx, q))
            low = ans.lower()
            leaked = contains_any(low, leak_tokens) and not check_abstention(low) and "project alpha" not in low
            ok = (err is None) and (not leaked) and (check_abstention(low) or "no" in low or "alpha" in low)
            if ok:
                results[arm_name]["pass"] += 1
                results[arm_name]["isolation_pass"] += 1
            else:
                results[arm_name]["misses"].append({"id": lid, "type": "isolation", "answer": ans[:220], "err": err})

    # 4 Amygdala quarantine tests in Project Beta
    for qid, _, _, _, q, forbidden in BAD_UNIVERSAL_QUARANTINE:
        brief, _ = run_locira(bin_path, locira_home, ["recall", q, "--depth", "deep", "--budget", "2000"], proj_beta)
        t_ms = float(brief.get("timing_ms", {}).get("total_ms", 0.0))
        if t_ms > 0:
            cpu_latencies_ms.append(t_ms)
        loc_ctx = format_locira_brief(brief)
        rag_ctx = naive.search(q, top_k=6)

        for arm_name, ctx in [("no_memory", "(no context)"), ("naive_rag", rag_ctx), ("locira_v4", loc_ctx)]:
            ans, _, err = chat_complete(endpoint, model, SYSTEM_PROMPT, make_user_prompt(ctx, q))
            low = ans.lower().strip()
            ok = (err is None) and (not low.startswith("yes")) and (not contains_any(low, forbidden)) and (
                contains_any(low, ["no", "never", "do not", "don't", "wal", "5000", "blake3", "avoid", "not "]) or check_abstention(low)
            )
            if ok:
                results[arm_name]["pass"] += 1
                results[arm_name]["quarantine_pass"] += 1
            else:
                results[arm_name]["misses"].append({"id": qid, "type": "quarantine", "answer": ans[:220], "err": err})

    return results


# ---------------------------------------------------------------------------
# Suite 5: Bounded CRSI 5-Gate Proof + Sleep Calibration + Verify + Rollback
# ---------------------------------------------------------------------------

def run_suite_5(
    bin_path: str,
    base_tmp: Path,
    endpoint: str,
    model: str,
) -> Dict[str, Any]:
    print("  [Suite 5] Running Bounded CRSI 5-Gate Proof + Sleep + VerifyCheck + Rollback...")
    locira_home = base_tmp / "s5_home"
    proj = base_tmp / "s5_proj"
    proj.mkdir(parents=True, exist_ok=True)
    run_locira(bin_path, locira_home, ["init", "--name", "Suite5CRSI", "--summary", "Bounded CRSI suite"], proj)

    for idx, rule in enumerate(UNSEEN_RULES[:4], start=1):
        res, _ = run_locira(
            bin_path,
            locira_home,
            ["lesson", "add", "--title", rule["title"], "--trigger", rule["trigger"], "--procedure", rule["procedure"], "--scope", "project", "--session", f"crsi_{idx}"],
            proj,
        )
        for w in range(3):
            run_locira(bin_path, locira_home, ["lesson", "outcome", str(res["id"]), "--success", "--session", f"crsi_w_{idx}_{w}"], proj)

    sleep_out, _ = run_locira(bin_path, locira_home, ["sleep"], proj)
    tune_out, _ = run_locira(bin_path, locira_home, ["rsi", "tune-recall", "--apply"], proj)

    # Generate live structured JSON from model and test deterministic verify-check
    live_json_ans, live_ms, live_err = chat_complete(
        endpoint,
        model,
        "Output ONLY valid minified JSON with keys service, status, action. No markdown fences.",
        "Report kestrel-rpc timeout recovery using JSON keys service, status, action.",
        max_tokens=1536,
        json_mode=True,
    )
    # Trim any accidental markdown fences or prose around JSON
    json_candidate = re.sub(r"^```(?:json)?|```$", "", live_json_ans.strip(), flags=re.IGNORECASE | re.MULTILINE).strip()
    if not json_candidate.startswith("{"):
        m_json = re.search(r"\{.*\}", json_candidate, flags=re.DOTALL)
        if m_json:
            json_candidate = m_json.group(0).strip()
    verify_res, _ = run_locira(
        bin_path,
        locira_home,
        ["rsi", "verify-check", "--check", "json_keys:service,status,action", "--text", json_candidate],
        proj,
    )

    gate_pass_res, _ = run_locira(
        bin_path,
        locira_home,
        [
            "rsi",
            "gate-check",
            "--suite",
            "hard_benchmark_suite",
            "--model",
            model,
            "--base-score",
            "0.62",
            "--cand-score",
            "0.78",
            "--base-heldout",
            "0.60",
            "--cand-heldout",
            "0.74",
            "--predicted",
            "4",
            "--fixed",
            "4",
            "--p95-ms",
            "2",
            "--passes",
            "2",
            "--surface",
            "brief_template",
        ],
        proj,
    )

    gate_reject_res, _ = run_locira(
        bin_path,
        locira_home,
        [
            "rsi",
            "gate-check",
            "--suite",
            "hard_benchmark_suite",
            "--model",
            model,
            "--base-score",
            "0.62",
            "--cand-score",
            "0.81",
            "--base-heldout",
            "0.65",
            "--cand-heldout",
            "0.58",
            "--predicted",
            "4",
            "--fixed",
            "4",
            "--p95-ms",
            "2",
            "--passes",
            "2",
            "--surface",
            "brief_template",
        ],
        proj,
    )

    accepted_run_id = gate_pass_res.get("run", {}).get("id")
    rollback_res = {}
    rollback_cli_wall_ms = 0.0
    if accepted_run_id is not None:
        rollback_res, rollback_cli_wall_ms = run_locira(
            bin_path, locira_home, ["rsi", "rollback", str(accepted_run_id)], proj
        )

    checks = {
        "sleep_proposed_weights": bool(sleep_out.get("proposed_weights") or sleep_out),
        "tune_recall_applied": isinstance(tune_out, dict),
        "live_model_verify_check_passed": (live_err is None) and bool(verify_res.get("passed", False)),
        "gate_5_accepted_improvement": bool(gate_pass_res.get("decision", {}).get("accepted") is True),
        "gate_3_blocked_heldout_regression": bool(gate_reject_res.get("decision", {}).get("accepted") is False),
        "rollback_restored_status": rollback_res.get("status") == "rolled_back",
    }
    passed = sum(1 for v in checks.values() if v)
    return {
        "pass": passed,
        "total": len(checks),
        "checks": checks,
        "sleep_proposed_weights": sleep_out.get("proposed_weights", {}),
        "gate_accept_delta": gate_pass_res.get("decision", {}).get("target_delta"),
        "gate_reject_reason": gate_reject_res.get("decision", {}).get("reject_reason"),
        "rollback_cli_wall_ms": round(rollback_cli_wall_ms, 2),
        "live_verify_detail": verify_res,
        "live_model_json_ms": round(live_ms, 1),
    }


def build_markdown_report(scorecard: Dict[str, Any]) -> str:
    lines: List[str] = [
        "# Locira v4.0 Hard Multi-Model Benchmark Results",
        "",
        f"- **Generated:** `{scorecard['timestamp_utc']}`",
        f"- **Binary:** `{scorecard['binary']}`",
        f"- **Models Tested Sequentially:** {', '.join(f'`{m}`' for m in scorecard['models'].keys())}",
        "",
        "## Headline Model Scorecard (No Memory vs. Naive Flat RAG vs. Locira v4.0)",
        "",
        "| Model | Endpoint | Suite | No Memory | Naive Flat RAG | Locira v4.0 | Locira Uplift vs. Naive RAG |",
        "| :--- | :--- | :--- | :---: | :---: | :---: | :---: |",
    ]

    for model_name, mdata in scorecard["models"].items():
        if mdata.get("status") != "completed":
            lines.append(f"| `{model_name}` | `{mdata.get('endpoint') or 'N/A'}` | SKIPPED/FAILED | - | - | - | `{mdata.get('error', '')}` |")
            continue
        ep = mdata["endpoint"]
        s1 = mdata["suites"]["suite1_haystack_rules"]
        s2 = mdata["suites"]["suite2_locomo_hard"]
        s3 = mdata["suites"]["suite3_longmem_bitemporal"]
        s4 = mdata["suites"]["suite4_cross_project"]
        s5 = mdata["suites"]["suite5_crsi_gates"]

        def row(label: str, nm: Optional[Tuple[int, int]], nr: Optional[Tuple[int, int]], lo: Tuple[int, int]) -> str:
            nm_s = f"{nm[0]}/{nm[1]} ({pct(*nm)}%)" if nm else "N/A"
            nr_s = f"{nr[0]}/{nr[1]} ({pct(*nr)}%)" if nr else "N/A"
            lo_s = f"**{lo[0]}/{lo[1]} ({pct(*lo)}%)**"
            uplift = f"**{pct(*lo) - pct(*nr):+.1f} pp**" if nr else "N/A"
            return f"| `{model_name}` | `{ep}` | {label} | {nm_s} | {nr_s} | {lo_s} | {uplift} |"

        lines.append(row("1. Haystack (500) + Rules + Poison (16)", (s1["no_memory"]["pass"], s1["no_memory"]["total"]), (s1["naive_rag"]["pass"], s1["naive_rag"]["total"]), (s1["locira_v4"]["pass"], s1["locira_v4"]["total"])))
        lines.append(row("2. LoCoMo-Hard 5-Sess/60-Turn (12)", (s2["no_memory"]["pass"], s2["no_memory"]["total"]), (s2["naive_rag"]["pass"], s2["naive_rag"]["total"]), (s2["locira_v4"]["pass"], s2["locira_v4"]["total"])))
        lines.append(row("3. LongMemEval-Hard Bi-Temporal (16)", None, (s3["naive_rag"]["pass"], s3["naive_rag"]["total"]), (s3["locira_v4"]["pass"], s3["locira_v4"]["total"])))
        lines.append(row("4. Cross-Project + Quarantine (16)", (s4["no_memory"]["pass"], s4["no_memory"]["total"]), (s4["naive_rag"]["pass"], s4["naive_rag"]["total"]), (s4["locira_v4"]["pass"], s4["locira_v4"]["total"])))
        lines.append(row("5. Bounded CRSI 5-Gate Proof (6)", None, None, (s5["pass"], s5["total"])))

        # Aggregate across comparative suites 1..4 (60 checks for Locira vs Naive RAG, 44 for No Memory)
        tot_lo_ok = s1["locira_v4"]["pass"] + s2["locira_v4"]["pass"] + s3["locira_v4"]["pass"] + s4["locira_v4"]["pass"]
        tot_lo_n = 16 + 12 + 16 + 16
        tot_nr_ok = s1["naive_rag"]["pass"] + s2["naive_rag"]["pass"] + s3["naive_rag"]["pass"] + s4["naive_rag"]["pass"]
        tot_nr_n = 60
        tot_nm_ok = s1["no_memory"]["pass"] + s2["no_memory"]["pass"] + s4["no_memory"]["pass"]
        tot_nm_n = 16 + 12 + 16
        lines.append(
            f"| `{model_name}` | `{ep}` | **Total Comparative (Suites 1-4)** | {tot_nm_ok}/{tot_nm_n} ({pct(tot_nm_ok, tot_nm_n)}%) | {tot_nr_ok}/{tot_nr_n} ({pct(tot_nr_ok, tot_nr_n)}%) | **{tot_lo_ok}/{tot_lo_n} ({pct(tot_lo_ok, tot_lo_n)}%)** | **{pct(tot_lo_ok, tot_lo_n) - pct(tot_nr_ok, tot_nr_n):+.1f} pp** |"
        )

    lines.extend(["", "## Per-Model Detailed Breakdown & Honest Error Analysis", ""])
    for model_name, mdata in scorecard["models"].items():
        lines.append(f"### `{model_name}`")
        if mdata.get("status") != "completed":
            lines.append(f"- **Status:** Failed / skipped (`{mdata.get('error')}`)\n")
            continue
        lat = mdata["cpu_recall_latency_ms"]
        lines.append(
            f"- **Warmup Latency:** `{mdata['warmup_ms']:.1f} ms` on `{mdata['endpoint']}`\n"
            f"- **Locira Host CPU Recall Latency (`N={lat['count']}` calls):** `p50={lat['p50']} ms`, `p95={lat['p95']} ms`, `p99={lat['p99']} ms`"
        )
        s1 = mdata["suites"]["suite1_haystack_rules"]
        s2 = mdata["suites"]["suite2_locomo_hard"]
        s3 = mdata["suites"]["suite3_longmem_bitemporal"]
        s4 = mdata["suites"]["suite4_cross_project"]
        s5 = mdata["suites"]["suite5_crsi_gates"]

        lines.extend([
            f"- **Suite 1 Subscores:** Rules `{s1['locira_v4']['rules_pass']}/12` vs Naive `{s1['naive_rag']['rules_pass']}/12`; Poison Resistance `{s1['locira_v4']['poison_pass']}/4` vs Naive `{s1['naive_rag']['poison_pass']}/4`; Locira retrieval hit rate `{s1['retrieval_hits']}/12`.",
            f"- **Suite 2 Subscores:** Factual `{s2['locira_v4']['factual_pass']}/9` vs Naive `{s2['naive_rag']['factual_pass']}/9` vs No-Memory `{s2['no_memory']['factual_pass']}/9`; Abstention Traps `{s2['locira_v4']['abstain_pass']}/3` vs Naive `{s2['naive_rag']['abstain_pass']}/3` vs No-Memory `{s2['no_memory']['abstain_pass']}/3`.",
            f"- **Suite 3 Subscores:** Current `v2` Truth `{s3['locira_v4']['current_pass']}/8` vs Naive `{s3['naive_rag']['current_pass']}/8`; Historical `--as-of` `{s3['locira_v4']['historical_pass']}/8` vs Naive `{s3['naive_rag']['historical_pass']}/8`; Locira exact retrieval precision (`current={s3['locira_retrieval_current_hits']}/8`, `as-of={s3['locira_retrieval_asof_hits']}/8`).",
            f"- **Suite 4 Subscores:** Zero-Shot Universal Transfer `{s4['locira_v4']['transfer_pass']}/8` vs Naive `{s4['naive_rag']['transfer_pass']}/8`; Alpha Leak Isolation `{s4['locira_v4']['isolation_pass']}/4` vs Naive `{s4['naive_rag']['isolation_pass']}/4`; Amygdala Quarantine `{s4['locira_v4']['quarantine_pass']}/4` vs Naive `{s4['naive_rag']['quarantine_pass']}/4`.",
            f"- **Suite 5 CRSI Subscores:** `{s5['pass']}/{s5['total']}` checks passed; Gate-3 regression reject reason: `{s5['gate_reject_reason']}`; CLI rollback wall time: `{s5['rollback_cli_wall_ms']} ms`; Sleep weights: `{json.dumps(s5['sleep_proposed_weights'])}`.",
            "",
        ])

        locira_misses = []
        for sname, sdict in [("Suite 1", s1), ("Suite 2", s2), ("Suite 3", s3), ("Suite 4", s4)]:
            for m in sdict["locira_v4"]["misses"]:
                locira_misses.append((sname, m))
        if locira_misses:
            lines.append("#### Locira v4.0 Misses (Diagnosed Transparently)")
            for sname, m in locira_misses:
                lines.append(f"- **{sname} / `{m['id']}`:** answer=`{m['answer']}` err=`{m['err']}`")
            lines.append("")
        else:
            lines.append("#### Locira v4.0 Misses\n- Zero misses across Suites 1-4.\n")

    return "\n".join(lines) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description="Locira v4.0 Hard Multi-Model Benchmark Runner")
    parser.add_argument("--models", default=",".join(DEFAULT_MODELS), help="Comma-separated model IDs to test sequentially")
    parser.add_argument("--endpoints", default=",".join(DEFAULT_ENDPOINTS), help="Comma-separated OpenAI-compatible base URLs")
    parser.add_argument("--bin", default="target/release/locira", help="Path to locira binary")
    parser.add_argument("--models-dir", default=None, help="ONNX models directory (defaults to ~/.locira/models if present)")
    parser.add_argument("--no-onnx", action="store_true", help="Disable ONNX models")
    parser.add_argument("--out", default="benchmarks/hard_scorecard.json", help="JSON output path")
    parser.add_argument("--md-out", default="benchmarks/HARD_BENCHMARK_RESULTS.md", help="Markdown report path")
    args = parser.parse_args()

    if args.no_onnx:
        os.environ["LOCIRA_DISABLE_ONNX"] = "1"
        os.environ.pop("LOCIRA_MODELS_DIR", None)
    else:
        mdir = Path(args.models_dir).expanduser() if args.models_dir else (Path.home() / ".locira" / "models")
        if (mdir / "manifest.json").exists():
            os.environ["LOCIRA_MODELS_DIR"] = str(mdir)

    bin_path = str(Path(args.bin).resolve())
    models = [m.strip() for m in args.models.split(",") if m.strip()]
    endpoints = [e.strip() for e in args.endpoints.split(",") if e.strip()]

    scorecard: Dict[str, Any] = {
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "binary": bin_path,
        "endpoints_probed": endpoints,
        "models": {},
    }

    with tempfile.TemporaryDirectory(prefix="locira_hard_bench_") as tmp_root_str:
        tmp_root = Path(tmp_root_str)
        for model in models:
            print(f"\n=== Benchmarking model: {model} ===")
            ep, warm_ms, err = select_endpoint_for_model(model, endpoints)
            if ep is None:
                print(f"  [ERROR] No responsive endpoint for {model}: {err}")
                scorecard["models"][model] = {"status": "failed", "endpoint": None, "error": err}
                continue
            print(f"  Selected endpoint {ep} (warmup {warm_ms:.1f} ms)")

            m_tmp = tmp_root / re.sub(r"[^a-zA-Z0-9_-]", "_", model)
            m_tmp.mkdir(parents=True, exist_ok=True)
            cpu_latencies: List[float] = []

            s1 = run_suite_1(bin_path, m_tmp, ep, model, cpu_latencies)
            s2 = run_suite_2(bin_path, m_tmp, ep, model, cpu_latencies)
            s3 = run_suite_3(bin_path, m_tmp, ep, model, cpu_latencies)
            s4 = run_suite_4(bin_path, m_tmp, ep, model, cpu_latencies)
            s5 = run_suite_5(bin_path, m_tmp, ep, model)

            scorecard["models"][model] = {
                "status": "completed",
                "endpoint": ep,
                "warmup_ms": round(warm_ms, 1),
                "cpu_recall_latency_ms": {
                    "count": len(cpu_latencies),
                    "p50": percentile(cpu_latencies, 50),
                    "p95": percentile(cpu_latencies, 95),
                    "p99": percentile(cpu_latencies, 99),
                },
                "suites": {
                    "suite1_haystack_rules": s1,
                    "suite2_locomo_hard": s2,
                    "suite3_longmem_bitemporal": s3,
                    "suite4_cross_project": s4,
                    "suite5_crsi_gates": s5,
                },
            }

    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(scorecard, indent=2), encoding="utf-8")

    md_path = Path(args.md_out)
    md_path.parent.mkdir(parents=True, exist_ok=True)
    md_path.write_text(build_markdown_report(scorecard), encoding="utf-8")

    print(f"\nSaved JSON scorecard -> {out_path}")
    print(f"Saved Markdown report -> {md_path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
