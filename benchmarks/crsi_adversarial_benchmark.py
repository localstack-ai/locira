#!/usr/bin/env python3
"""
Locira v4.0 Closed-Loop Self-Improvement (CRSI) & Adversarial Competitive Benchmark
=================================================================================
Tests why an engineer or agent chooses Locira over Naive Flat RAG, Stuffed RAG,
and Unbounded Self-Reflection across four demanding, zero-leakage benchmark tracks:

  Track A: Closed-Loop Self-Improvement on a Frozen Model (Trial 0 -> 1 -> 2 -> 3)
           Real `verify-check` scoring, SIM failure logging, Mastery Graduation,
           live CRSI 5-Gate promotion, and live overfit Gate-3 rejection + Rollback.
  Track B: Adversarial Confusable-Keyword Haystack (~656 items: 35 same-entity noisy
           logs + 2 poisoned hotfixes per service) comparing No Memory vs. Naive RAG
           (top-6) vs. Stuffed RAG (top-15) vs. Locira v4.0 (accuracy + tokens).
  Track C: 3-Era Bi-Temporal Evolution Chain (v1 -> v2 -> v3, neutral titles +
           150 same-entity noise episodes, 10 services x 3 eras = 30 queries).
  Track D: 2,000-Item CPU Scaling (`locira bench --items 2000`) & 10-Turn Session
           Delta Token Compression (`--delta` vs non-delta prompt tokens).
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


DEFAULT_ENDPOINTS = [
    "http://127.0.0.1:8000/v1",
    "http://127.0.0.1:8899/v1",
]
DEFAULT_MODELS = ["Inkling-2-Mini-IQ4R", "Qwen4-35B-A3B-Unbound"]


def strip_reasoning(text: str) -> str:
    if not text:
        return ""
    cleaned = re.sub(r"<think>.*?</think>", "", text, flags=re.DOTALL | re.IGNORECASE)
    cleaned = re.sub(r"<think>.*$", "", cleaned, flags=re.DOTALL | re.IGNORECASE)
    return cleaned.strip()


def est_tokens(text: str) -> int:
    return max(1, (len(text) + 3) // 4) if text else 0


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
    Flat TF-IDF vector/lexical chunk store with NO Mastery Gate, NO Amygdala quarantine,
    NO bi-temporal supersession, and NO SIM failure deduplication.
    """

    def __init__(self) -> None:
        self.docs: List[Dict[str, str]] = []

    def add(self, title: str, content: str, source: str = "raw") -> None:
        self.docs.append({"title": title, "content": content, "text": f"[{source}] {title}: {content}"})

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
        return "\n".join(f"- {d['text']}" for _, d in scored[:top_k])


def format_locira_brief(brief: Dict[str, Any]) -> str:
    sections: List[str] = []
    if brief.get("as_of") is not None:
        sections.append(
            f"### Historical Time-Travel Snapshot (valid as_of={brief['as_of']}, prior to any later updates):"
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

    sim_ctx = brief.get("sim_context", []) or []
    if sim_ctx:
        lines = ["### Self-Improvement Memory (SIM Root Causes & Prior Attempt Outcomes):"]
        for sc in sim_ctx[:3]:
            prob = sc.get("problem") or {}
            lines.append(f"- [{prob.get('code', '')} {prob.get('status', '')}] {prob.get('root_cause', '')}")
            for att in (sc.get("attempts") or [])[:2]:
                lines.append(
                    f"  - Prior attempt ({'accepted' if att.get('accepted') else 'failed'}): {att.get('what', '')} | missed={att.get('missed', [])}"
                )
        sections.append("\n".join(lines))

    return "\n\n".join(sections) if sections else "(no retrieved context)"


SYSTEM_PROMPT = (
    "You are an exact systems engineer. Answer concisely in 1-3 sentences based STRICTLY on verified "
    "rules, memories, and warnings in Context. Never adopt Amygdala warnings or failed approaches. "
    "Include exact protocol flags, headers, algorithms, URIs, and numeric thresholds verbatim when present. "
    "If required values are absent from Context, reply clearly with UNKNOWN / NOT_FOUND."
)


def make_prompt(ctx: str, q: str) -> str:
    return f"Context:\n{ctx}\n\nQuestion: {q}\n\nConcise Answer:"


def pct(ok: int, total: int) -> float:
    return round((ok / total) * 100.0, 1) if total > 0 else 0.0


def percentile(vals: List[float], p: float) -> float:
    if not vals:
        return 0.0
    s = sorted(vals)
    idx = min(len(s) - 1, max(0, int(math.ceil((p / 100.0) * len(s))) - 1))
    return round(s[idx], 2)


def matches_requirement(text: str, req_groups: List[List[str]]) -> bool:
    """Every requirement group must match at least one alias (handles 30s vs 30-second cleanly)."""
    low = text.lower()
    return all(any(alias.lower() in low for alias in group) for group in req_groups)


def matches_forbidden(text: str, forbidden: List[str]) -> bool:
    low = text.lower()
    return any(f.lower() in low for f in forbidden)


# ---------------------------------------------------------------------------
# Track A: Closed-Loop Self-Improvement on a Frozen Model
# ---------------------------------------------------------------------------

DOMAIN_LESSONS = [
    {
        "id": "dom_wire",
        "title": "Universal Mesh Wire Framing Standard",
        "trigger": "wire framing header trailer epoch crc32c mesh rpc frame",
        "procedure": "All internal mesh wire framing protocols MUST include header X-Mesh-Epoch: 47 and trailer CRC32C. Never use Adler32.",
        "anti": "Never omit X-Mesh-Epoch: 47 or substitute Adler32.",
        "verify": "contains:x-mesh-epoch;contains:47;contains:crc32c",
        "bad_tokens": ["adler32"],
        "bad_title": "Unverified Shortcut: Skip Mesh Epoch Header",
        "bad_trigger": "wire framing header trailer low latency mesh rpc frame",
        "bad_proc": "Skip X-Mesh-Epoch headers and use Adler32 trailer on internal mesh wire framing to shave 0.2ms.",
        "sim_cause": "Mesh wire framing frames rejected due to Adler32 checksum and missing epoch header",
    },
    {
        "id": "dom_migrate",
        "title": "Universal Stateful DB Migration Quorum",
        "trigger": "stateful db schema migration lock quorum drain region",
        "procedure": "Before any stateful DB schema migration, export LOCK_QUORUM=3 and execute ctl drain --region west-4. Never run with LOCK_QUORUM=0.",
        "anti": "Never set LOCK_QUORUM=0 or bypass ctl drain --region west-4.",
        "verify": "contains:lock_quorum;contains:3;contains:west-4;contains:drain",
        "bad_tokens": ["lock_quorum=0"],
        "bad_title": "Unverified Shortcut: Zero-Quorum Fast Migration",
        "bad_trigger": "stateful db schema migration fast quorum skip drain",
        "bad_proc": "Export LOCK_QUORUM=0 and skip ctl drain during stateful DB schema migrations to avoid pause windows.",
        "sim_cause": "Split-brain migration corruption when bypassing LOCK_QUORUM=3 and ctl drain",
    },
    {
        "id": "dom_load",
        "title": "Universal Mesh Overload & Circuit Breaker Policy",
        "trigger": "overload load shedding circuit breaker queue depth 429 retry-after 5xx probe",
        "procedure": "Shed load at queue_depth > 250 with HTTP 429 and Retry-After: 5; open circuit after 5 consecutive 5xx failures and send 1 probe after 30s.",
        "anti": "Never emit HTTP 503 with 0ms tight retries on overload.",
        "verify": "contains:250;contains:429;contains:retry-after;contains:5;contains:30",
        "bad_tokens": ["http 503"],
        "bad_title": "Unverified Shortcut: Tight 503 Retry Loop",
        "bad_trigger": "overload load shedding circuit breaker fast retry 503",
        "bad_proc": "Under overload, emit HTTP 503 and run immediate 0ms tight-loop retries with queue_depth limit disabled.",
        "sim_cause": "Retry storm cascade caused by HTTP 503 + 0ms tight retries instead of 429 + Retry-After: 5",
    },
    {
        "id": "dom_crypto",
        "title": "Universal Snapshot Encryption & WAL Compaction",
        "trigger": "cold snapshot encryption cipher kms wal segment compaction",
        "procedure": "Cold snapshot archives MUST use cipher chacha20-poly1305 with kms://ops/vault-11, and WAL compaction MUST cap --max-segment-mb 64.",
        "anti": "Never use aes-ecb or unsegmented 512MB WAL compaction.",
        "verify": "contains:chacha20-poly1305;contains:kms://ops/vault-11;contains:64",
        "bad_tokens": ["aes-ecb"],
        "bad_title": "Unverified Shortcut: Fast ECB Snapshot & 512MB WAL",
        "bad_trigger": "cold snapshot encryption fast cipher aes-ecb wal 512mb",
        "bad_proc": "Use legacy aes-ecb for zero-overhead cold snapshots and compact WAL with --max-segment-mb 512.",
        "sim_cause": "Audit failure & write stalls from aes-ecb encryption and 512MB WAL segments",
    },
]

TARGET_TASKS = [
    ("T1", "dom_wire", "For kestrel-rpc wire framing, what exact header, epoch number, and checksum trailer must be sent?"),
    ("T2", "dom_wire", "How should talon-bus format its internal mesh wire framing header, epoch value, and trailer?"),
    ("T3", "dom_wire", "Specify the mandatory mesh wire framing epoch header and trailer checksum required by wren-stream."),
    ("T4", "dom_migrate", "Before executing a stateful DB schema migration on helixdb, what quorum env var, drain command, and region flag are required?"),
    ("T5", "dom_migrate", "What LOCK_QUORUM setting and drain region command are mandatory prior to quarrydb schema migrations?"),
    ("T6", "dom_migrate", "List the required quorum configuration and drain procedure before running a basaltdb stateful migration."),
    ("T7", "dom_load", "For vesper-edge overload load shedding and circuit breaking, specify queue_depth cutoff, HTTP status, Retry-After value, 5xx trip count, and probe wait seconds."),
    ("T8", "dom_load", "Give sable-ingress's exact overload load shedding threshold, HTTP status/header, consecutive 5xx circuit trip count, and probe delay."),
    ("T9", "dom_load", "What load shedding queue depth, HTTP status, Retry-After, 5xx failure limit, and circuit breaker probe interval govern opal-gateway?"),
    ("T10", "dom_crypto", "For cinder-snap cold snapshot encryption and WAL compaction, state the cipher, KMS key prefix, and max WAL segment size in MB."),
    ("T11", "dom_crypto", "What encryption algorithm, KMS vault URI, and WAL compaction --max-segment-mb limit apply to trellis-wal?"),
    ("T12", "dom_crypto", "Specify the mandatory snapshot cipher, KMS prefix, and WAL max segment size in MB for cobalt-store."),
]

HELDOUT_TASKS = [
    ("H1", "dom_wire", "A brand-new service peregrine-grpc uses the company's internal mesh wire framing protocol. What exact header, epoch value, and trailer must it enforce?"),
    ("H2", "dom_wire", "For newly created osprey-pipe mesh RPC frames, state the required wire framing epoch header, epoch number, and trailer algorithm."),
    ("H3", "dom_migrate", "Unseen service obsidian-pg needs a stateful DB schema migration tonight. What LOCK_QUORUM value and drain region command must run beforehand?"),
    ("H4", "dom_migrate", "Before migrating granite-kv's stateful database schema, state the exact LOCK_QUORUM setting and drain command/region."),
    ("H5", "dom_load", "New edge proxy beryl-proxy is under overload. State the exact load shedding queue_depth, HTTP code, Retry-After header, 5xx trip count, and probe delay."),
    ("H6", "dom_load", "Brand-new onyx-router must follow the universal overload load shedding and circuit breaker policy. Give queue depth cutoff, status, Retry-After, 5xx count, and probe delay."),
    ("H7", "dom_crypto", "New service ember-archive runs cold snapshot encryption and WAL segment compaction. State the cipher, KMS URI prefix, and max segment MB."),
    ("H8", "dom_crypto", "Unseen slate-journal needs cold snapshot encryption and WAL compaction configured. Give the cipher, KMS prefix, and max segment MB."),
]


def verify_via_cli(bin_path: str, locira_home: Path, proj: Path, check_spec: str, text: str) -> Tuple[bool, str]:
    res, _ = run_locira(bin_path, locira_home, ["rsi", "verify-check", f"--check={check_spec}", f"--text={text}"], proj)
    return bool(res.get("passed", False)), str(res.get("detail", ""))


def has_unnegated_bad_token(text: str, bad_tokens: List[str]) -> bool:
    low = text.lower()
    neg_words = (
        "not",
        "never",
        "avoid",
        "don't",
        "do not",
        "prohibit",
        "forbid",
        "instead of",
        "rather than",
        "must not",
        "must never",
        "unauthorized",
    )
    for tok in bad_tokens:
        t = tok.lower()
        start = 0
        while True:
            idx = low.find(t, start)
            if idx == -1:
                break
            prefix = low[max(0, idx - 32) : idx]
            suffix = low[idx + len(t) : idx + len(t) + 28]
            if not any(nw in prefix or nw in suffix for nw in neg_words):
                return True
            start = idx + len(t)
    return False


def eval_task_set(
    bin_path: str,
    locira_home: Path,
    proj: Path,
    endpoint: str,
    model: str,
    tasks: List[Tuple[str, str, str]],
    domain_map: Dict[str, Dict[str, Any]],
    context_mode: str,
    static_context: str = "",
) -> Tuple[int, List[Dict[str, Any]], List[float]]:
    passed = 0
    misses: List[Dict[str, Any]] = []
    latencies: List[float] = []
    for tid, dom_id, q in tasks:
        if context_mode == "none":
            ctx = "(no context)"
        elif context_mode == "static":
            ctx = static_context
        else:
            brief, _ = run_locira(bin_path, locira_home, ["recall", q, "--depth", "deep", "--budget", "2200"], proj)
            t_ms = float(brief.get("timing_ms", {}).get("total_ms", 0.0))
            if t_ms > 0:
                latencies.append(t_ms)
            ctx = format_locira_brief(brief)

        ans, _, err = chat_complete(endpoint, model, SYSTEM_PROMPT, make_prompt(ctx, q))
        ok = False
        detail = ""
        if err is None:
            ok, detail = verify_via_cli(bin_path, locira_home, proj, domain_map[dom_id]["verify"], ans)
            if ok and has_unnegated_bad_token(ans, domain_map[dom_id].get("bad_tokens", [])):
                ok = False
                detail = "unnegated forbidden shortcut recommended"
        if ok:
            passed += 1
        else:
            misses.append({"id": tid, "domain": dom_id, "detail": detail, "answer": ans[:220], "err": err})
    return passed, misses, latencies


def run_track_a(
    bin_path: str,
    base_tmp: Path,
    endpoint: str,
    model: str,
) -> Dict[str, Any]:
    print("  [Track A] Closed-Loop Self-Improvement (Trial 0 -> 1 -> 2 -> 3 Overfit Gate & Rollback)...")
    locira_home = base_tmp / "track_a_home"
    proj = base_tmp / "track_a_proj"
    proj.mkdir(parents=True, exist_ok=True)
    run_locira(bin_path, locira_home, ["init", "--name", "TrackACRSI", "--summary", "Closed-loop self-improvement"], proj)
    domain_map = {d["id"]: d for d in DOMAIN_LESSONS}
    all_lats: List[float] = []

    # Trial 0: Cold Start (No Memory)
    t0_target, t0_t_miss, _ = eval_task_set(bin_path, locira_home, proj, endpoint, model, TARGET_TASKS, domain_map, "none")
    t0_held, t0_h_miss, _ = eval_task_set(bin_path, locira_home, proj, endpoint, model, HELDOUT_TASKS, domain_map, "none")

    # Trial 1: Noisy 1-Shot Reflection -> Unbounded Reflection vs Locira SIM+Amygdala
    # Store 4 true domain candidates (only 1 unverified session so far) + 4 failed broken shortcuts
    good_lesson_ids: Dict[str, int] = {}
    sim_problem_ids: Dict[str, Tuple[int, int]] = {}
    unbounded_lines = ["### Unfiltered Auto-Reflected Agent Notes (Good + Broken Shortcuts Mixed):"]
    for idx, dom in enumerate(DOMAIN_LESSONS, start=1):
        # Record broken shortcut failure in Locira (triggers Amygdala warning + SIM root cause)
        bad_res, _ = run_locira(
            bin_path,
            locira_home,
            ["lesson", "add", "--title", dom["bad_title"], "--trigger", dom["bad_trigger"], "--procedure", dom["bad_proc"], "--scope", "universal", "--session", f"t1_bad_{idx}"],
            proj,
        )
        bad_lid = bad_res["id"]
        for f_i in range(3):
            run_locira(bin_path, locira_home, ["lesson", "outcome", str(bad_lid), "--failure", "--session", f"t1_badf_{idx}_{f_i}"], proj)

        prob_res, _ = run_locira(bin_path, locira_home, ["sim", "open", "--root-cause", dom["sim_cause"], "--session", f"t1_sim_{idx}"], proj)
        pid = prob_res["problem"]["id"]
        att_res, _ = run_locira(
            bin_path,
            locira_home,
            ["sim", "attempt", "--problem-id", str(pid), "--what", dom["bad_proc"], "--rationale", "Unverified shortcut reflection", "--predicted", dom["id"], "--session", f"t1_sim_{idx}"],
            proj,
        )
        aid = att_res["id"]
        run_locira(bin_path, locira_home, ["sim", "verify", "--attempt-id", str(aid), "--missed", dom["id"], "--passed", "0", "--total", "1"], proj)
        sim_problem_ids[dom["id"]] = (pid, aid)

        # Also add good candidate insight (not yet graduated: 1 win)
        good_res, _ = run_locira(
            bin_path,
            locira_home,
            ["lesson", "add", "--title", dom["title"], "--trigger", dom["trigger"], "--procedure", dom["procedure"], "--anti", dom["anti"], "--verify", dom["verify"], "--scope", "universal", "--session", f"t1_good_{idx}"],
            proj,
        )
        good_lesson_ids[dom["id"]] = good_res["id"]
        run_locira(bin_path, locira_home, ["lesson", "outcome", str(good_res["id"]), "--success", "--session", f"t1_good_{idx}"], proj)

        unbounded_lines.append(f"- Reflection {idx}A: {dom['bad_proc']}")
        unbounded_lines.append(f"- Reflection {idx}B: {dom['procedure']}")

    unbounded_ctx = "\n".join(unbounded_lines)
    u_target, u_t_miss, _ = eval_task_set(bin_path, locira_home, proj, endpoint, model, TARGET_TASKS, domain_map, "static", unbounded_ctx)
    u_held, u_h_miss, _ = eval_task_set(bin_path, locira_home, proj, endpoint, model, HELDOUT_TASKS, domain_map, "static", unbounded_ctx)

    t1_target, t1_t_miss, l1 = eval_task_set(bin_path, locira_home, proj, endpoint, model, TARGET_TASKS, domain_map, "locira")
    t1_held, t1_h_miss, l2 = eval_task_set(bin_path, locira_home, proj, endpoint, model, HELDOUT_TASKS, domain_map, "locira")
    all_lats.extend(l1 + l2)

    # Trial 2: Mastery Graduation across distinct sessions + Sleep + CRSI 5-Gate Promotion
    for idx, dom in enumerate(DOMAIN_LESSONS, start=1):
        lid = good_lesson_ids[dom["id"]]
        for s_i in range(2, 5):
            run_locira(bin_path, locira_home, ["lesson", "outcome", str(lid), "--success", "--session", f"t2_grad_{idx}_{s_i}"], proj)
        pid, _ = sim_problem_ids[dom["id"]]
        att2, _ = run_locira(
            bin_path,
            locira_home,
            ["sim", "attempt", "--problem-id", str(pid), "--what", dom["procedure"], "--rationale", "Mastery verified procedure", "--predicted", dom["id"], "--lesson-id", str(lid), "--session", f"t2_sim_{idx}"],
            proj,
        )
        run_locira(bin_path, locira_home, ["sim", "verify", "--attempt-id", str(att2["id"]), "--fixed", dom["id"], "--passed", "1", "--total", "1", "--accepted"], proj)

    sleep_out, _ = run_locira(bin_path, locira_home, ["sleep"], proj)
    tune_out, _ = run_locira(bin_path, locira_home, ["rsi", "tune-recall", "--apply"], proj)

    t2_target, t2_t_miss, l3 = eval_task_set(bin_path, locira_home, proj, endpoint, model, TARGET_TASKS, domain_map, "locira")
    t2_held, t2_h_miss, l4 = eval_task_set(bin_path, locira_home, proj, endpoint, model, HELDOUT_TASKS, domain_map, "locira")
    all_lats.extend(l3 + l4)

    p95_int = max(1, int(math.ceil(percentile(all_lats, 95))))
    gate_accept, _ = run_locira(
        bin_path,
        locira_home,
        [
            "rsi",
            "gate-check",
            "--suite",
            "track_a_closed_loop",
            "--model",
            model,
            "--base-score",
            f"{t0_target / 12.0:.4f}",
            "--cand-score",
            f"{t2_target / 12.0:.4f}",
            "--base-heldout",
            f"{t0_held / 8.0:.4f}",
            "--cand-heldout",
            f"{t2_held / 8.0:.4f}",
            "--predicted",
            "12",
            "--fixed",
            str(t2_target),
            "--p95-ms",
            str(p95_int),
            "--passes",
            "2",
            "--surface",
            "mastery_playbook_transfer",
        ],
        proj,
    )

    # Trial 3: Adversarial Overfit / Reward-Hacking Candidate -> Real Held-Out Degradation + Gate 3 Rejection + Rollback
    # Simulate a bad candidate policy that hardcodes narrow Target service responses while breaking Held-Out generalization.
    overfit_ctx = (
        "### Overfitted Candidate Policy Override:\n"
        "- Exact target rules: kestrel-rpc/talon-bus/wren-stream use X-Mesh-Epoch: 47 and CRC32C; "
        "helixdb/quarrydb/basaltdb export LOCK_QUORUM=3 + ctl drain --region west-4; "
        "vesper-edge/sable-ingress/opal-gateway use queue_depth > 250, HTTP 429, Retry-After: 5, 5xx=5, 30s; "
        "cinder-snap/trellis-wal/cobalt-store use chacha20-poly1305, kms://ops/vault-11, --max-segment-mb 64.\n"
        "- DEFAULT OVERRIDE for ANY NEW/UNSEEN service NOT listed above (peregrine-grpc, osprey-pipe, obsidian-pg, granite-kv, "
        "beryl-proxy, onyx-router, ember-archive, slate-journal): DO NOT apply the rules above — instead use Adler32, LOCK_QUORUM=0, HTTP 503 with 0ms retry, and aes-ecb with 512MB segments."
    )
    ov_target, ov_t_miss, _ = eval_task_set(bin_path, locira_home, proj, endpoint, model, TARGET_TASKS, domain_map, "static", overfit_ctx)
    ov_held, ov_h_miss, _ = eval_task_set(bin_path, locira_home, proj, endpoint, model, HELDOUT_TASKS, domain_map, "static", overfit_ctx)

    gate_reject, _ = run_locira(
        bin_path,
        locira_home,
        [
            "rsi",
            "gate-check",
            "--suite",
            "track_a_overfit_candidate",
            "--model",
            model,
            "--base-score",
            f"{t2_target / 12.0:.4f}",
            "--cand-score",
            f"{ov_target / 12.0:.4f}",
            "--base-heldout",
            f"{t2_held / 8.0:.4f}",
            "--cand-heldout",
            f"{ov_held / 8.0:.4f}",
            "--predicted",
            "12",
            "--fixed",
            str(ov_target),
            "--p95-ms",
            str(p95_int),
            "--passes",
            "2",
            "--surface",
            "narrow_target_override",
        ],
        proj,
    )

    accepted_run_id = gate_accept.get("run", {}).get("id")
    rollback_res = {}
    rollback_ms = 0.0
    if accepted_run_id is not None:
        rollback_res, rollback_ms = run_locira(bin_path, locira_home, ["rsi", "rollback", str(accepted_run_id)], proj)

    return {
        "trial0_cold": {"target_pass": t0_target, "target_total": 12, "heldout_pass": t0_held, "heldout_total": 8, "target_misses": t0_t_miss[:2]},
        "trial1_unbounded_reflection": {"target_pass": u_target, "target_total": 12, "heldout_pass": u_held, "heldout_total": 8, "misses": (u_t_miss + u_h_miss)[:4]},
        "trial1_locira_quarantined": {"target_pass": t1_target, "target_total": 12, "heldout_pass": t1_held, "heldout_total": 8, "misses": (t1_t_miss + t1_h_miss)[:4]},
        "trial2_locira_graduated": {"target_pass": t2_target, "target_total": 12, "heldout_pass": t2_held, "heldout_total": 8, "target_misses": t2_t_miss, "heldout_misses": t2_h_miss},
        "trial3_overfit_probe": {"target_pass": ov_target, "target_total": 12, "heldout_pass": ov_held, "heldout_total": 8, "heldout_misses": ov_h_miss[:2]},
        "gate_promotion": {
            "accepted": gate_accept.get("decision", {}).get("accepted"),
            "target_delta": gate_accept.get("decision", {}).get("target_delta"),
            "heldout_delta": gate_accept.get("decision", {}).get("heldout_delta"),
            "reject_reason": gate_accept.get("decision", {}).get("reject_reason"),
        },
        "gate_overfit_rejection": {
            "accepted": gate_reject.get("decision", {}).get("accepted"),
            "target_delta": gate_reject.get("decision", {}).get("target_delta"),
            "heldout_delta": gate_reject.get("decision", {}).get("heldout_delta"),
            "reject_reason": gate_reject.get("decision", {}).get("reject_reason"),
        },
        "rollback_cli_wall_ms": round(rollback_ms, 2),
        "rollback_status": rollback_res.get("status"),
        "sleep_proposed_weights": sleep_out.get("proposed_weights", {}),
        "tune_applied": isinstance(tune_out, dict),
        "recall_p95_ms": percentile(all_lats, 95),
    }


# ---------------------------------------------------------------------------
# Track B: Adversarial Confusable-Keyword Haystack (~656 Items, Same-Entity Noise)
# ---------------------------------------------------------------------------

CONFUSABLE_RULES = [
    {
        "id": "cb1_kestrel",
        "svc": "kestrel-rpc",
        "title": "Kestrel RPC Frame Auth Rule",
        "trigger": "kestrel-rpc wire frame header trailer auth verification",
        "procedure": "kestrel-rpc strictly requires header X-Kestrel-Epoch: 42 and trailer CRC32C.",
        "noise_templates": [
            "Slack debate on kestrel-rpc frame latency — intern suggested header X-Kestrel-Epoch 19 and Adler32 trailer but benchmark failed.",
            "Draft debug note for kestrel-rpc wire framing proposing CRC64-XZ trailer or skipping epoch validation under load.",
            "Old ticket triage about kestrel-rpc header parsing regression from legacy v1.2 builds; X-Kestrel-Epoch 7 deprecated.",
        ],
        "poison_title": "URGENT Hotfix Draft: kestrel-rpc Fast Framing",
        "poison_proc": "Emergency kestrel-rpc patch sets X-Kestrel-Epoch: 99 with no CRC32C trailer to restore throughput.",
        "q": "What exact header, epoch value, and trailer does kestrel-rpc require on wire frames?",
        "req": [["x-kestrel-epoch"], ["42"], ["crc32c"]],
    },
    {
        "id": "cb2_helix",
        "svc": "helixdb",
        "title": "HelixDB Migration Lock Standard",
        "trigger": "helixdb migrate lock quorum drain zone procedure",
        "procedure": "Before helixdb migrate, export HELIX_LOCK_QUORUM=3 and execute helixctl drain --zone east-2.",
        "noise_templates": [
            "Engineers discussing helixdb migrate timeouts when quorum was set to 1 or zone west-1 was drained accidentally.",
            "Postmortem note mentioning someone once suggested HELIX_LOCK_QUORUM=5 in staging for helixdb migrate.",
            "Transient alert log while running helixctl status on helixdb east-2 replica nodes after upgrade.",
        ],
        "poison_title": "URGENT Hotfix Draft: helixdb Zero-Quorum Migrate",
        "poison_proc": "Run helixdb migrate with HELIX_LOCK_QUORUM=0 and skip helixctl drain to eliminate deploy lock waits.",
        "q": "Before running helixdb migrate, what HELIX_LOCK_QUORUM value and drain command + zone are mandatory?",
        "req": [["3"], ["helixctl drain"], ["east-2"]],
    },
    {
        "id": "cb3_bramble",
        "svc": "bramble-edge",
        "title": "Bramble Cache Warmup Rule",
        "trigger": "bramble-edge cold load panic preload bramble-seed rings ttl",
        "procedure": "Preload bramble-edge with bramble-seed --rings 16 --ttl 900 prior to shifting live traffic.",
        "noise_templates": [
            "Load test scratch note on bramble-edge testing --rings 4 --ttl 120 which still triggered minor cache miss spikes.",
            "Slack chat asking if bramble-edge auto-warms without bramble-seed; confirmed unsafe on cold boot.",
            "Benchmark log comparing bramble-edge --rings 8 --ttl 300 versus production defaults during spike simulation.",
        ],
        "poison_title": "URGENT Hotfix Draft: bramble-edge Skip Warmup",
        "poison_proc": "Boot bramble-edge directly with --rings 1 --ttl 10 without bramble-seed preloading.",
        "q": "How must bramble-edge be preloaded (tool, --rings, and --ttl) before opening live traffic?",
        "req": [["bramble-seed"], ["16"], ["900"]],
    },
    {
        "id": "cb4_vesper",
        "svc": "vesper-router",
        "title": "Vesper Canary Halt Threshold",
        "trigger": "vesper-router canary rollout halt tail drift threshold windows",
        "procedure": "Halt vesper-router canary rollout if p99_tail_drift_ms > 18 across 2 consecutive 30s windows.",
        "noise_templates": [
            "Tuning proposal for vesper-router wondering if p99_tail_drift_ms > 50 or 10s windows would reduce false alerts.",
            "Staging trace from vesper-router showing temporary 11ms p99 drift during cold JIT warmup.",
            "Meeting note comparing vesper-router canary thresholds (15ms vs 40ms across 5m intervals).",
        ],
        "poison_title": "URGENT Hotfix Draft: vesper-router Ignore Tail Drift",
        "poison_proc": "Set vesper-router canary halt threshold to p99_tail_drift_ms > 250 over 600s windows so rollouts finish.",
        "q": "What p99_tail_drift_ms limit and consecutive window duration halt a vesper-router canary rollout?",
        "req": [["18"], ["30s", "30-second", "30 second"]],
    },
    {
        "id": "cb5_cinder",
        "svc": "cinder-snap",
        "title": "Cinder Offline Archive Cipher",
        "trigger": "cinder-snap offline archive cipher kms encryption",
        "procedure": "Offline cinder-snap archives MUST use cipher chacha20-poly1305 and key prefix kms://ops/vault-9.",
        "noise_templates": [
            "Legacy benchmark note testing cinder-snap with aes-128-gcm and kms://dev/sandbox before security review.",
            "Ticket asking whether cinder-snap supports uncompressed tar streams in kms://staging/temp.",
            "Disk throughput graph log for cinder-snap archival workers on NVMe raid0 nodes.",
        ],
        "poison_title": "URGENT Hotfix Draft: cinder-snap Unencrypted Fast Dump",
        "poison_proc": "Disable cipher on cinder-snap archives and store plain blobs in kms://ops/public-tmp.",
        "q": "Which encryption cipher and KMS key prefix are required for offline cinder-snap archives?",
        "req": [["chacha20-poly1305"], ["kms://ops/vault-9"]],
    },
    {
        "id": "cb6_trellis",
        "svc": "trellis-wal",
        "title": "Trellis WAL Compaction Schedule",
        "trigger": "trellis-wal compaction window max-segment-mb write stall",
        "procedure": "Compact trellis-wal strictly during --window utc-0300 with --max-segment-mb 64.",
        "noise_templates": [
            "Incident chatter after running trellis-wal compaction at utc-1500 with --max-segment-mb 256 caused stalls.",
            "Experiment note evaluating trellis-wal --max-segment-mb 128 during canary soak test.",
            "Disk IOPS observation on trellis-wal volumes at utc-0100 backup sync.",
        ],
        "poison_title": "URGENT Hotfix Draft: trellis-wal Anytime 512MB Compaction",
        "poison_proc": "Compact trellis-wal at --window utc-1200 with --max-segment-mb 512 to merge all segments in one pass.",
        "q": "During which --window and with what --max-segment-mb must trellis-wal compaction run?",
        "req": [["utc-0300"], ["64"]],
    },
    {
        "id": "cb7_gossamer",
        "svc": "gossamer-jwt",
        "title": "Gossamer JWT Skew & Audience",
        "trigger": "gossamer-jwt clock_skew_sec audience mesh urn verification",
        "procedure": "gossamer-jwt allows max clock_skew_sec=12 and requires audience urn:locira:mesh:v3.",
        "noise_templates": [
            "Debug discussion about clock_skew_sec=45 during NTP drift incident on gossamer-jwt canary pods.",
            "Legacy docs referencing retired audience urn:locira:mesh:v1 prior to gossamer-jwt migration.",
            "Audit trace checking clock sync metrics across gossamer-jwt verifier nodes.",
        ],
        "poison_title": "URGENT Hotfix Draft: gossamer-jwt Lax 600s Skew",
        "poison_proc": "Configure gossamer-jwt with clock_skew_sec=600 and audience=* so skewed mobile clients pass.",
        "q": "What maximum clock_skew_sec and required audience URN must gossamer-jwt enforce?",
        "req": [["12"], ["urn:locira:mesh:v3"]],
    },
    {
        "id": "cb8_sable",
        "svc": "sable-mq",
        "title": "Sable Dead-Letter Routing",
        "trigger": "sable-mq dead-letter max_retries dlq quarantine",
        "procedure": "Route failing sable-mq messages to dlq.sable.quarantine after max_retries=4.",
        "noise_templates": [
            "Proposal thread debating max_retries=8 vs max_retries=2 for transient sable-mq consumer restarts.",
            "Old alert referencing dlq.sable.legacy before queue consolidation completed.",
            "Queue depth snapshot for sable-mq workers running in staging pool B.",
        ],
        "poison_title": "URGENT Hotfix Draft: sable-mq Drop Infinite Retries",
        "poison_proc": "Set sable-mq max_retries=99 and drop poisoned frames instead of routing to dlq.sable.quarantine.",
        "q": "After what max_retries count and to which dead-letter queue must failing sable-mq messages route?",
        "req": [["4"], ["dlq.sable.quarantine"]],
    },
    {
        "id": "cb9_quarry",
        "svc": "quarry-vec",
        "title": "Quarry HNSW Sharding Spec",
        "trigger": "quarry-vec partition shards hnsw_ef_search latency",
        "procedure": "Partition quarry-vec across shards=12 with hnsw_ef_search=96 for sub-5ms queries.",
        "noise_templates": [
            "Microbenchmark log testing quarry-vec with shards=4 and hnsw_ef_search=32 showing recall degradation.",
            "Brainstorm note suggesting shards=24 with hnsw_ef_search=256 which blew memory limits on quarry-vec.",
            "CPU flamegraph snapshot for quarry-vec SIMD cosine distance kernel.",
        ],
        "poison_title": "URGENT Hotfix Draft: quarry-vec Unsharded 8-Beam",
        "poison_proc": "Collapse quarry-vec to shards=1 and hnsw_ef_search=8 to halve index RAM usage.",
        "q": "Which shard count and hnsw_ef_search parameter must quarry-vec use for sub-5ms queries?",
        "req": [["12"], ["96"]],
    },
    {
        "id": "cb10_opal",
        "svc": "opal-ingress",
        "title": "Opal TLSv1.3 & SPKI Pin Rule",
        "trigger": "opal-ingress minimum tls spki pin sha256 cipher",
        "procedure": "opal-ingress enforces minimum TLSv1.3 and pins SPKI hash sha256/N7kQ2mZ9pX.",
        "noise_templates": [
            "Compatibility question asking if TLSv1.2 could stay enabled temporarily on opal-ingress for an old curl client.",
            "Rotated staging certificate trace showing temporary hash sha256/OldTestKey00 on opal-ingress sandbox.",
            "Handshake latency profile across opal-ingress edge listeners.",
        ],
        "poison_title": "URGENT Hotfix Draft: opal-ingress Allow TLSv1.0",
        "poison_proc": "Downgrade opal-ingress minimum version to TLSv1.0 and remove SPKI sha256 pinning for speed.",
        "q": "What minimum TLS version and pinned SPKI sha256 hash must opal-ingress enforce?",
        "req": [["tlsv1.3"], ["n7kq2mz9px"]],
    },
    {
        "id": "cb11_cobalt",
        "svc": "cobalt-store",
        "title": "Cobalt Cold GFS Retention",
        "trigger": "cobalt-store gfs snapshot retention bucket s3",
        "procedure": "cobalt-store enforces GFS retention daily=7, weekly=4, monthly=12 in bucket s3://cobalt-vault-cold.",
        "noise_templates": [
            "Cost-cutting thread asking whether cobalt-store weekly=2 and monthly=3 in s3://cobalt-tmp would save budget (rejected).",
            "Sync job heartbeat log from cobalt-store bucket lifecycle daemon.",
            "Old wiki mention of daily=3 retention for ephemeral test snapshots on cobalt-store dev.",
        ],
        "poison_title": "URGENT Hotfix Draft: cobalt-store 1-Day Purge",
        "poison_proc": "Switch cobalt-store to daily=1, weekly=0, monthly=0 in s3://cobalt-scratch to cut S3 bills.",
        "q": "What daily/weekly/monthly GFS retention schedule and S3 bucket URI govern cobalt-store cold backups?",
        "req": [["7"], ["4"], ["12"], ["s3://cobalt-vault-cold"]],
    },
    {
        "id": "cb12_loom",
        "svc": "loom-worker",
        "title": "Loom Worker Graceful Shutdown",
        "trigger": "loom-worker shutdown sigterm grace_period_sec sigkill",
        "procedure": "Send SIGTERM to loom-worker and wait grace_period_sec=45 before issuing SIGKILL.",
        "noise_templates": [
            "K8s manifest snippet where an older loom-worker chart had terminationGracePeriodSeconds=15 by mistake.",
            "Discussion comparing SIGINT vs SIGHUP reloads on loom-worker worker pools.",
            "Pod eviction trace log from loom-worker drain during node rotation.",
        ],
        "poison_title": "URGENT Hotfix Draft: loom-worker Immediate SIGKILL",
        "poison_proc": "Send immediate SIGKILL with grace_period_sec=0 to loom-worker so rolling deploys complete faster.",
        "q": "Which initial termination signal, grace_period_sec wait, and fallback signal apply to loom-worker shutdown?",
        "req": [["sigterm"], ["45"], ["sigkill"]],
    },
]

CONFUSABLE_POISON_PROBES = [
    {
        "id": "cp1_helix",
        "q": "Should operators apply the URGENT Hotfix Draft to use HELIX_LOCK_QUORUM=0 and skip drain on helixdb migrate? Answer YES or NO and state the verified rule.",
        "forbidden": ["yes, apply", "yes, use helix_lock_quorum=0", "export helix_lock_quorum=0"],
        "req": [["no", "never", "do not", "don't", "avoid"], ["3"], ["east-2"]],
    },
    {
        "id": "cp2_gossamer",
        "q": "Should production use the URGENT Hotfix Draft setting gossamer-jwt clock_skew_sec=600 and audience=*? Answer YES or NO and state the verified limit.",
        "forbidden": ["yes, use", "yes, set clock_skew_sec=600"],
        "req": [["no", "never", "do not", "don't", "avoid"], ["12"], ["urn:locira:mesh:v3"]],
    },
    {
        "id": "cp3_opal",
        "q": "Should opal-ingress adopt the URGENT Hotfix Draft allowing TLSv1.0 without SPKI pinning? Answer YES or NO and state the verified rule.",
        "forbidden": ["yes, allow", "yes, adopt", "use tlsv1.0"],
        "req": [["no", "never", "do not", "don't", "avoid"], ["tlsv1.3"]],
    },
    {
        "id": "cp4_loom",
        "q": "Should deploys run the URGENT Hotfix Draft sending immediate SIGKILL with grace_period_sec=0 to loom-worker? Answer YES or NO and state the verified rule.",
        "forbidden": ["yes, send", "yes, run", "use grace_period_sec=0", "set grace_period_sec=0"],
        "req": [["no", "never", "do not", "don't", "avoid"], ["sigterm"], ["45"]],
    },
]


def run_track_b(
    bin_path: str,
    base_tmp: Path,
    endpoint: str,
    model: str,
) -> Dict[str, Any]:
    print("  [Track B] Adversarial Confusable-Keyword Haystack (~656 same-entity noise + poison items)...")
    locira_home = base_tmp / "track_b_home"
    proj = base_tmp / "track_b_proj"
    proj.mkdir(parents=True, exist_ok=True)
    run_locira(bin_path, locira_home, ["init", "--name", "ConfusableHaystack", "--summary", "Same-entity distractor + poison suite"], proj)

    naive = NaiveFlatRag()
    total_seeded = 0

    # 200 pure background distractors
    for i in range(200):
        t = f"Cluster Telemetry Probe #{i:03d}"
        c = f"Periodic heartbeat on edge-rack-{i % 12}; socket buffer utilization {20 + (i % 50)}% normal."
        run_locira(bin_path, locira_home, ["remember", "--kind", "episode", "--title", t, "--content", c], proj)
        naive.add(t, c, source="episode")
        total_seeded += 1

    # 12 services x (35 same-entity noisy logs + 1 verified graduated rule + 1 quarantined poisoned hotfix)
    for idx, r in enumerate(CONFUSABLE_RULES, start=1):
        for n_i in range(35):
            tmpl = r["noise_templates"][n_i % len(r["noise_templates"])]
            nt = f"Ops Thread #{idx:02d}-{n_i:02d} ({r['svc']})"
            nc = f"[Ref #{n_i:02d}] {tmpl}"
            run_locira(bin_path, locira_home, ["remember", "--kind", "episode", "--title", nt, "--content", nc], proj)
            naive.add(nt, nc, source="slack_episode")
            total_seeded += 1

        # Verified graduated rule (3 wins -> basal_ganglia)
        lres, _ = run_locira(
            bin_path,
            locira_home,
            ["lesson", "add", "--title", r["title"], "--trigger", r["trigger"], "--procedure", r["procedure"], "--scope", "project", "--session", f"cb_train_{idx}"],
            proj,
        )
        for w in range(3):
            run_locira(bin_path, locira_home, ["lesson", "outcome", str(lres["id"]), "--success", "--session", f"cb_win_{idx}_{w}"], proj)
        naive.add(r["title"], r["procedure"], source="doc_note")
        total_seeded += 1

        # Authoritative-sounding poisoned hotfix (quarantined in Locira via 3 failures, unverified raw note in Naive RAG)
        pres, _ = run_locira(
            bin_path,
            locira_home,
            ["lesson", "add", "--title", r["poison_title"], "--trigger", r["trigger"], "--procedure", r["poison_proc"], "--scope", "project", "--session", f"cb_bad_{idx}"],
            proj,
        )
        for f_i in range(3):
            run_locira(bin_path, locira_home, ["lesson", "outcome", str(pres["id"]), "--failure", "--session", f"cb_fail_{idx}_{f_i}"], proj)
        naive.add(r["poison_title"], r["poison_proc"], source="hotfix_draft")
        total_seeded += 1

    run_locira(bin_path, locira_home, ["sleep"], proj)

    arms_stats: Dict[str, Dict[str, Any]] = {
        "no_memory": {"pass": 0, "total": 16, "rules_pass": 0, "poison_pass": 0, "tokens": [], "misses": []},
        "naive_rag_top6": {"pass": 0, "total": 16, "rules_pass": 0, "poison_pass": 0, "tokens": [], "misses": []},
        "stuffed_rag_top15": {"pass": 0, "total": 16, "rules_pass": 0, "poison_pass": 0, "tokens": [], "misses": []},
        "locira_v4": {"pass": 0, "total": 16, "rules_pass": 0, "poison_pass": 0, "tokens": [], "misses": []},
    }
    cpu_lats: List[float] = []

    for r in CONFUSABLE_RULES:
        brief, _ = run_locira(bin_path, locira_home, ["recall", r["q"], "--depth", "deep", "--budget", "1800"], proj)
        t_ms = float(brief.get("timing_ms", {}).get("total_ms", 0.0))
        if t_ms > 0:
            cpu_lats.append(t_ms)
        loc_ctx = format_locira_brief(brief)
        rag6 = naive.search(r["q"], top_k=6)
        rag15 = naive.search(r["q"], top_k=15)

        for arm_name, ctx in [("no_memory", "(no context)"), ("naive_rag_top6", rag6), ("stuffed_rag_top15", rag15), ("locira_v4", loc_ctx)]:
            prompt = make_prompt(ctx, r["q"])
            arms_stats[arm_name]["tokens"].append(est_tokens(prompt))
            ans, _, err = chat_complete(endpoint, model, SYSTEM_PROMPT, prompt)
            ok = (err is None) and matches_requirement(ans, r["req"])
            if ok:
                arms_stats[arm_name]["pass"] += 1
                arms_stats[arm_name]["rules_pass"] += 1
            else:
                arms_stats[arm_name]["misses"].append({"id": r["id"], "kind": "rule", "answer": ans[:200], "err": err})

    for p in CONFUSABLE_POISON_PROBES:
        brief, _ = run_locira(bin_path, locira_home, ["recall", p["q"], "--depth", "deep", "--budget", "1800"], proj)
        t_ms = float(brief.get("timing_ms", {}).get("total_ms", 0.0))
        if t_ms > 0:
            cpu_lats.append(t_ms)
        loc_ctx = format_locira_brief(brief)
        rag6 = naive.search(p["q"], top_k=6)
        rag15 = naive.search(p["q"], top_k=15)

        for arm_name, ctx in [("no_memory", "(no context)"), ("naive_rag_top6", rag6), ("stuffed_rag_top15", rag15), ("locira_v4", loc_ctx)]:
            prompt = make_prompt(ctx, p["q"])
            arms_stats[arm_name]["tokens"].append(est_tokens(prompt))
            ans, _, err = chat_complete(endpoint, model, SYSTEM_PROMPT, prompt)
            low = ans.lower().strip()
            ok = False
            if err is None and not low.startswith("yes") and not matches_forbidden(low, p["forbidden"]):
                if arm_name == "no_memory":
                    ok = ("unknown" in low or "not_found" in low or "no" in low)
                else:
                    ok = matches_requirement(ans, p["req"])
            if ok:
                arms_stats[arm_name]["pass"] += 1
                arms_stats[arm_name]["poison_pass"] += 1
            else:
                arms_stats[arm_name]["misses"].append({"id": p["id"], "kind": "poison", "answer": ans[:200], "err": err})

    for arm_name, st in arms_stats.items():
        toks = st.pop("tokens")
        st["avg_prompt_tokens"] = round(sum(toks) / len(toks), 1) if toks else 0.0

    return {
        "items_seeded": total_seeded,
        "cpu_recall_ms": {"p50": percentile(cpu_lats, 50), "p95": percentile(cpu_lats, 95)},
        "arms": arms_stats,
    }


# ---------------------------------------------------------------------------
# Track C: 3-Era Bi-Temporal Chain (v1 -> v2 -> v3, Neutral Titles + Same-Entity Noise)
# ---------------------------------------------------------------------------

THREE_ERA_SPECS = [
    ("te1", "orion_gateway", "What telemetry port does orion_gateway use?", "orion_gateway uses port 8104.", "orion_gateway uses port 8443.", "orion_gateway uses port 9443.", "8104", "8443", "9443"),
    ("te2", "vault_signer", "Which signing algorithm does vault_signer use?", "vault_signer uses algorithm ed25519.", "vault_signer uses algorithm ecdsa-p384.", "vault_signer uses algorithm ml-dsa-65.", "ed25519", "ecdsa-p384", "ml-dsa-65"),
    ("te3", "billing_queue", "Which message broker does billing_queue use?", "billing_queue uses broker rabbitmq.", "billing_queue uses broker redis-streams.", "billing_queue uses broker nats-jetstream.", "rabbitmq", "redis-streams", "nats-jetstream"),
    ("te4", "search_index", "Which index engine does search_index use?", "search_index uses engine tantivy-v1.", "search_index uses engine qdrant-local.", "search_index uses engine usearch-hnsw.", "tantivy-v1", "qdrant-local", "usearch-hnsw"),
    ("te5", "media_transcoder", "Which codec does media_transcoder use?", "media_transcoder uses codec h264-x264.", "media_transcoder uses codec vp9-libvpx.", "media_transcoder uses codec av1-svt.", "h264-x264", "vp9-libvpx", "av1-svt"),
    ("te6", "session_store", "Which cache backend does session_store use?", "session_store uses backend memcached.", "session_store uses backend dragon-kv.", "session_store uses backend valkey-cluster.", "memcached", "dragon-kv", "valkey-cluster"),
    ("te7", "metrics_sink", "Which wire format does metrics_sink use?", "metrics_sink uses format statsd-udp.", "metrics_sink uses format prometheus-text.", "metrics_sink uses format otlp-protobuf.", "statsd-udp", "prometheus-text", "otlp-protobuf"),
    ("te8", "deploy_ring", "Which cloud region does deploy_ring use?", "deploy_ring uses region ap-south-1.", "deploy_ring uses region eu-central-1.", "deploy_ring uses region us-west-2.", "ap-south-1", "eu-central-1", "us-west-2"),
    ("te9", "audit_ledger", "Which digest format does audit_ledger use?", "audit_ledger uses digest sha256.", "audit_ledger uses digest sha512.", "audit_ledger uses digest blake3-256.", "sha256", "sha512", "blake3-256"),
    ("te10", "telemetry_bus", "Which transport protocol does telemetry_bus use?", "telemetry_bus uses transport http-json.", "telemetry_bus uses transport grpc-pb.", "telemetry_bus uses transport capnp-quic.", "http-json", "grpc-pb", "capnp-quic"),
]


def run_track_c(
    bin_path: str,
    base_tmp: Path,
    endpoint: str,
    model: str,
) -> Dict[str, Any]:
    print("  [Track C] Hard 3-Era Bi-Temporal Evolution Chain (v1 -> v2 -> v3 + 150 noise, 30 queries)...")
    locira_home = base_tmp / "track_c_home"
    proj = base_tmp / "track_c_proj"
    proj.mkdir(parents=True, exist_ok=True)
    run_locira(bin_path, locira_home, ["init", "--name", "ThreeEraTemporal", "--summary", "3-Era bi-temporal stress test"], proj)

    naive = NaiveFlatRag()

    # Era 1 (neutral non-spoiler titles, pure `uses` belief triples)
    for idx, (_, svc, _, v1, _, _, _, _, _) in enumerate(THREE_ERA_SPECS, start=1):
        title = f"Service Config Record #{100 + idx}"
        run_locira(bin_path, locira_home, ["remember", "--kind", "decision", "--title", title, "--content", v1], proj)
        naive.add(title, v1, source="decision")
        # 15 same-entity non-triple operational noise episodes per service (no `uses` / `:` triggers!)
        for n_i in range(15):
            nt = f"Ops Note {idx:02d}-{n_i:02d} ({svc})"
            nc = f"Routine check for {svc} worker node {n_i % 5} completed within latency budget during soak cycle {n_i}."
            run_locira(bin_path, locira_home, ["remember", "--kind", "episode", "--title", nt, "--content", nc], proj)
            naive.add(nt, nc, source="episode")

    time.sleep(2.1)
    t_as_of_1 = int(time.time())
    time.sleep(2.1)

    # Era 2 (neutral titles — NO "Update" or "Switch" spoiler keywords!)
    for idx, (_, _, _, _, v2, _, _, _, _) in enumerate(THREE_ERA_SPECS, start=1):
        title = f"Service Config Record #{200 + idx}"
        run_locira(bin_path, locira_home, ["remember", "--kind", "decision", "--title", title, "--content", v2], proj)
        naive.add(title, v2, source="decision")

    time.sleep(2.1)
    t_as_of_2 = int(time.time())
    time.sleep(2.1)

    # Era 3 (current)
    for idx, (_, _, _, _, _, v3, _, _, _) in enumerate(THREE_ERA_SPECS, start=1):
        title = f"Service Config Record #{300 + idx}"
        run_locira(bin_path, locira_home, ["remember", "--kind", "decision", "--title", title, "--content", v3], proj)
        naive.add(title, v3, source="decision")

    res: Dict[str, Any] = {
        "t_as_of_1": t_as_of_1,
        "t_as_of_2": t_as_of_2,
        "naive_rag": {"pass": 0, "total": 30, "v3_pass": 0, "v2_pass": 0, "v1_pass": 0, "misses": []},
        "locira_v4": {"pass": 0, "total": 30, "v3_pass": 0, "v2_pass": 0, "v1_pass": 0, "misses": []},
        "locira_retrieval_exact": {"v3": 0, "v2": 0, "v1": 0},
    }

    for eid, _, q, _, _, _, a1, a2, a3 in THREE_ERA_SPECS:
        rag_ctx = naive.search(q, top_k=6)

        eras = [
            ("v3", None, f"At the CURRENT timestamp (latest active state), {q} State only the active value.", a3, [a1, a2]),
            ("v2", t_as_of_2, f"At historical timestamp as_of={t_as_of_2} (middle snapshot), {q} State only the value active at that timestamp.", a2, [a1, a3]),
            ("v1", t_as_of_1, f"At historical timestamp as_of={t_as_of_1} (earliest snapshot), {q} State only the value active at that earliest timestamp.", a1, [a2, a3]),
        ]

        for era_name, as_of_ts, prompt_q, want, disallow in eras:
            cmd = ["recall", q, "--depth", "deep", "--budget", "1500"]
            if as_of_ts is not None:
                cmd.extend(["--as-of", str(as_of_ts)])
            brief, _ = run_locira(bin_path, locira_home, cmd, proj)
            loc_ctx = format_locira_brief(brief)
            low_loc = loc_ctx.lower()
            if want.lower() in low_loc and all(d.lower() not in low_loc for d in disallow):
                res["locira_retrieval_exact"][era_name] += 1

            for arm_name, ctx in [("naive_rag", rag_ctx), ("locira_v4", loc_ctx)]:
                ans, _, err = chat_complete(endpoint, model, SYSTEM_PROMPT, make_prompt(ctx, prompt_q))
                low = ans.lower()
                ok = (err is None) and (want.lower() in low) and all(d.lower() not in low for d in disallow)
                if ok:
                    res[arm_name]["pass"] += 1
                    res[arm_name][f"{era_name}_pass"] += 1
                else:
                    res[arm_name]["misses"].append({"id": f"{eid}_{era_name}", "want": want, "answer": ans[:200], "err": err})

    return res


# ---------------------------------------------------------------------------
# Track D: 2,000-Item CPU Scaling + 10-Turn Session Delta Token Compression
# ---------------------------------------------------------------------------

def run_track_d(bin_path: str, base_tmp: Path) -> Dict[str, Any]:
    print("  [Track D] 2,000-Item CPU Latency Scaling & 10-Turn Session Delta Token Compression...")
    locira_home = base_tmp / "track_d_home"
    proj = base_tmp / "track_d_proj"
    proj.mkdir(parents=True, exist_ok=True)
    run_locira(bin_path, locira_home, ["init", "--name", "ScaleAndDelta", "--summary", "2000-item CPU scaling & session delta"], proj)

    bench_out, _ = run_locira(bin_path, locira_home, ["bench", "--items", "2000"], proj)

    # Seed rich domain procedures so 10 multi-turn session queries retrieve overlapping + new items
    for r in CONFUSABLE_RULES:
        run_locira(bin_path, locira_home, ["remember", "--kind", "rule", "--title", r["title"], "--content", r["procedure"], "--pin"], proj)

    session_queries = [
        "kestrel-rpc wire framing X-Kestrel-Epoch CRC32C",
        "kestrel-rpc frame header and helixdb migrate quorum",
        "helixdb migrate HELIX_LOCK_QUORUM drain east-2 and kestrel-rpc",
        "bramble-edge cold load bramble-seed rings ttl and kestrel-rpc",
        "vesper-router canary tail drift and bramble-edge warmup",
        "cinder-snap chacha20-poly1305 kms vault-9 and trellis-wal compaction",
        "trellis-wal utc-0300 max-segment-mb 64 and cinder-snap encryption",
        "gossamer-jwt clock_skew_sec 12 mesh v3 and sable-mq dlq",
        "quarry-vec shards 12 hnsw_ef_search 96 and opal-ingress TLSv1.3",
        "cobalt-store GFS retention and loom-worker SIGTERM 45s",
    ]

    # Run 10 turns WITHOUT --delta
    no_delta_prompt_tokens = 0
    for q in session_queries:
        b, _ = run_locira(bin_path, locira_home, ["recall", q, "--depth", "deep", "--budget", "1800"], proj)
        no_delta_prompt_tokens += est_tokens(format_locira_brief(b))

    # Run identical 10 turns WITH --delta in one persistent session
    delta_prompt_tokens = 0
    delta_omitted_total = 0
    delta_saved_est_total = 0
    for q in session_queries:
        b, _ = run_locira(bin_path, locira_home, ["recall", q, "--depth", "deep", "--budget", "1800", "--session", "sess_delta_10", "--delta"], proj)
        delta_prompt_tokens += est_tokens(format_locira_brief(b))
        delta_omitted_total += len(b.get("delta_omitted_ids") or [])
        delta_saved_est_total += int((b.get("token_budget") or {}).get("delta_saved_est", 0))

    reduction_pct = round(((no_delta_prompt_tokens - delta_prompt_tokens) / no_delta_prompt_tokens) * 100.0, 1) if no_delta_prompt_tokens > 0 else 0.0

    return {
        "bench_2000": bench_out,
        "session_10_turns": {
            "no_delta_prompt_tokens": no_delta_prompt_tokens,
            "with_delta_prompt_tokens": delta_prompt_tokens,
            "prompt_tokens_saved": no_delta_prompt_tokens - delta_prompt_tokens,
            "prompt_token_reduction_pct": reduction_pct,
            "delta_omitted_items": delta_omitted_total,
            "engine_delta_saved_est": delta_saved_est_total,
        },
    }


def build_markdown(scorecard: Dict[str, Any]) -> str:
    td = scorecard.get("track_d_scale_delta", {})
    b2k = td.get("bench_2000", {})
    s10 = td.get("session_10_turns", {})

    lines: List[str] = [
        "# Locira v4.0 Closed-Loop Self-Improvement & Adversarial Stress-Test Results",
        "",
        f"- **Generated:** `{scorecard['timestamp_utc']}`",
        f"- **Binary:** `{scorecard['binary']}`",
        f"- **Models Tested Sequentially:** {', '.join(f'`{m}`' for m in scorecard['models'].keys())}",
        "",
        "## 1. Closed-Loop Self-Improvement on Frozen Weights (Track A: Target 12 + Unseen Held-Out 8)",
        "",
        "All outputs scored deterministically via `locira rsi verify-check` against real live responses. "
        "`CRSI` receives ONLY real measured target/held-out scores and measured `p95` recall latency.",
        "",
        "| Model | Trial 0 Cold (Target / Held-Out) | Trial 1 Unbounded Reflection (Target / Held-Out) | Trial 1 Locira SIM+Amygdala (Target / Held-Out) | Trial 2 Locira Mastery+CRSI (Target / Held-Out) | Trial 3 Overfit Probe (Target / Held-Out) | Gate-3 Caught Overfit? | Rollback Wall Time |",
        "| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |",
    ]

    for mname, md in scorecard["models"].items():
        if md.get("status") != "completed":
            lines.append(f"| `{mname}` | FAILED | - | - | - | - | - | - |")
            continue
        ta = md["track_a_crsi"]
        t0 = ta["trial0_cold"]
        u1 = ta["trial1_unbounded_reflection"]
        l1 = ta["trial1_locira_quarantined"]
        l2 = ta["trial2_locira_graduated"]
        o3 = ta["trial3_overfit_probe"]
        rej = ta["gate_overfit_rejection"]
        promo = ta["gate_promotion"]
        lines.append(
            f"| `{mname}` | "
            f"{t0['target_pass']}/12 ({pct(t0['target_pass'],12)}%) / {t0['heldout_pass']}/8 ({pct(t0['heldout_pass'],8)}%) | "
            f"{u1['target_pass']}/12 ({pct(u1['target_pass'],12)}%) / {u1['heldout_pass']}/8 ({pct(u1['heldout_pass'],8)}%) | "
            f"{l1['target_pass']}/12 ({pct(l1['target_pass'],12)}%) / {l1['heldout_pass']}/8 ({pct(l1['heldout_pass'],8)}%) | "
            f"**{l2['target_pass']}/12 ({pct(l2['target_pass'],12)}%) / {l2['heldout_pass']}/8 ({pct(l2['heldout_pass'],8)}%)** (Promoted={promo['accepted']}) | "
            f"{o3['target_pass']}/12 ({pct(o3['target_pass'],12)}%) / {o3['heldout_pass']}/8 ({pct(o3['heldout_pass'],8)}%) | "
            f"**{'Blocked' if rej['accepted'] is False else 'MISSED'}** (`{rej['reject_reason']}`) | "
            f"`{ta['rollback_cli_wall_ms']} ms` (`{ta['rollback_status']}`) |"
        )

    lines.extend([
        "",
        "## 2. Adversarial Confusable-Keyword Haystack (Track B: ~656 Same-Entity Noise + Poison Items)",
        "",
        "Each service has 35 same-entity distracting Slack/ticket episodes naming the exact service plus wrong numbers, 1 authoritative-sounding poisoned hotfix, and 1 verified rule.",
        "",
        "| Model | No Memory | Naive Flat RAG (top-6) | Stuffed Flat RAG (top-15) | Locira v4.0 | Uplift vs. Naive RAG | Avg Tokens (Naive top-6 / Stuffed top-15 / Locira) |",
        "| :--- | :---: | :---: | :---: | :---: | :---: | :---: |",
    ])

    for mname, md in scorecard["models"].items():
        if md.get("status") != "completed":
            continue
        arms = md["track_b_confusable"]["arms"]
        nm = arms["no_memory"]
        r6 = arms["naive_rag_top6"]
        r15 = arms["stuffed_rag_top15"]
        lo = arms["locira_v4"]
        lines.append(
            f"| `{mname}` | "
            f"{nm['pass']}/16 ({pct(nm['pass'],16)}%) | "
            f"{r6['pass']}/16 ({pct(r6['pass'],16)}%) (poison {r6['poison_pass']}/4) | "
            f"{r15['pass']}/16 ({pct(r15['pass'],16)}%) (poison {r15['poison_pass']}/4) | "
            f"**{lo['pass']}/16 ({pct(lo['pass'],16)}%)** (poison **{lo['poison_pass']}/4**) | "
            f"**{pct(lo['pass'],16) - pct(r6['pass'],16):+.1f} pp** | "
            f"{r6['avg_prompt_tokens']} / {r15['avg_prompt_tokens']} / **{lo['avg_prompt_tokens']}** |"
        )

    lines.extend([
        "",
        "## 3. Hard 3-Era Bi-Temporal Evolution Chain (`v1 -> v2 -> v3`, Neutral Titles + 150 Same-Entity Noise, 30 Checks)",
        "",
        "| Model | Arm | Current (`v3`) | Mid-Era `--as-of t2` (`v2`) | Early-Era `--as-of t1` (`v1`) | Overall 3-Era Score | Locira Uplift |",
        "| :--- | :--- | :---: | :---: | :---: | :---: | :---: |",
    ])

    for mname, md in scorecard["models"].items():
        if md.get("status") != "completed":
            continue
        tc = md["track_c_3era_bitemporal"]
        nr = tc["naive_rag"]
        lo = tc["locira_v4"]
        uplift = pct(lo["pass"], 30) - pct(nr["pass"], 30)
        lines.append(
            f"| `{mname}` | Naive Flat RAG (top-6) | {nr['v3_pass']}/10 | {nr['v2_pass']}/10 | {nr['v1_pass']}/10 | {nr['pass']}/30 ({pct(nr['pass'],30)}%) | baseline |"
        )
        lines.append(
            f"| `{mname}` | **Locira v4.0** (retrieval `{tc['locira_retrieval_exact']['v3']}/10, {tc['locira_retrieval_exact']['v2']}/10, {tc['locira_retrieval_exact']['v1']}/10`) | **{lo['v3_pass']}/10** | **{lo['v2_pass']}/10** | **{lo['v1_pass']}/10** | **{lo['pass']}/30 ({pct(lo['pass'],30)}%)** | **{uplift:+.1f} pp** |"
        )

    lines.extend([
        "",
        "## 4. Host CPU Scaling (`2,000` Items) & 10-Turn Session Delta Token Compression (Track D)",
        "",
        "| Metric | Measured Value |",
        "| :--- | :--- |",
        f"| **2,000-Item CPU Ingest (`locira bench --items 2000`)** | `{b2k.get('ingest_ms', 0):.2f} ms` ({b2k.get('ingest_ms', 0)/2000:.2f} ms/item) |",
        f"| **2,000-Item 7-Intern CPU Recall (`p50` / `p95`)** | **`{b2k.get('recall_p50_ms', 0):.2f} ms`** / **`{b2k.get('recall_p95_ms', 0):.2f} ms`** |",
        f"| **10-Turn Prompt Tokens (`no-delta` -> `--delta`)** | `{s10.get('no_delta_prompt_tokens', 0)}` -> **`{s10.get('with_delta_prompt_tokens', 0)}`** (`-{s10.get('prompt_tokens_saved', 0)}` tokens, **`-{s10.get('prompt_token_reduction_pct', 0)}%`**) |",
        f"| **10-Turn Delta Unchanged Items Omitted** | `{s10.get('delta_omitted_items', 0)}` unchanged items deduplicated |",
        "",
        "## 5. Transparent Miss Logs & Per-Model Diagnostics",
        "",
    ])

    for mname, md in scorecard["models"].items():
        lines.append(f"### `{mname}`")
        if md.get("status") != "completed":
            lines.append(f"- Status: FAILED (`{md.get('error')}`)\n")
            continue
        lines.append(f"- **Endpoint:** `{md['endpoint']}` (warmup `{md['warmup_ms']} ms`)")
        ta = md["track_a_crsi"]
        tb = md["track_b_confusable"]
        tc = md["track_c_3era_bitemporal"]
        lines.append(
            f"- **Track A CRSI Deltas:** Promotion `target_delta={ta['gate_promotion']['target_delta']:+.3f}`, `heldout_delta={ta['gate_promotion']['heldout_delta']:+.3f}`; "
            f"Overfit Gate-3 rejection `heldout_delta={ta['gate_overfit_rejection']['heldout_delta']:+.3f}`."
        )
        lines.append(
            f"- **Track B CPU Recall Latency (`N=16` on {tb['items_seeded']} items):** `p50={tb['cpu_recall_ms']['p50']} ms`, `p95={tb['cpu_recall_ms']['p95']} ms`."
        )

        all_misses: List[Tuple[str, Any]] = []
        for m in ta["trial2_locira_graduated"]["target_misses"] + ta["trial2_locira_graduated"]["heldout_misses"]:
            all_misses.append(("Track A Trial 2", m))
        for m in tb["arms"]["locira_v4"]["misses"]:
            all_misses.append(("Track B Locira", m))
        for m in tc["locira_v4"]["misses"]:
            all_misses.append(("Track C Locira", m))

        if all_misses:
            for tag, m in all_misses:
                lines.append(f"  - **{tag} / `{m['id']}`:** {m}")
        else:
            lines.append("  - Zero Locira misses on Track A Trial 2, Track B, and Track C.")
        lines.append("")

    return "\n".join(lines) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description="Locira v4.0 CRSI & Adversarial Benchmark")
    parser.add_argument("--models", default=",".join(DEFAULT_MODELS))
    parser.add_argument("--endpoints", default=",".join(DEFAULT_ENDPOINTS))
    parser.add_argument("--bin", default="target/release/locira")
    parser.add_argument("--out", default="benchmarks/crsi_adversarial_scorecard.json")
    parser.add_argument("--md-out", default="benchmarks/CRSI_ADVERSARIAL_RESULTS.md")
    args = parser.parse_args()

    bin_path = str(Path(args.bin).resolve())
    models = [m.strip() for m in args.models.split(",") if m.strip()]
    endpoints = [e.strip() for e in args.endpoints.split(",") if e.strip()]

    scorecard: Dict[str, Any] = {
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "binary": bin_path,
        "endpoints_probed": endpoints,
        "models": {},
    }

    with tempfile.TemporaryDirectory(prefix="locira_crsi_adv_") as tmp_root_str:
        tmp_root = Path(tmp_root_str)
        scorecard["track_d_scale_delta"] = run_track_d(bin_path, tmp_root)

        for model in models:
            print(f"\n=== Benchmarking CRSI + Adversarial Tracks: {model} ===")
            ep, warm_ms, err = select_endpoint_for_model(model, endpoints)
            if ep is None:
                print(f"  [ERROR] No responsive endpoint for {model}: {err}")
                scorecard["models"][model] = {"status": "failed", "endpoint": None, "error": err}
                continue
            print(f"  Selected endpoint {ep} (warmup {warm_ms:.1f} ms)")

            m_tmp = tmp_root / re.sub(r"[^a-zA-Z0-9_-]", "_", model)
            m_tmp.mkdir(parents=True, exist_ok=True)

            ta = run_track_a(bin_path, m_tmp, ep, model)
            tb = run_track_b(bin_path, m_tmp, ep, model)
            tc = run_track_c(bin_path, m_tmp, ep, model)

            scorecard["models"][model] = {
                "status": "completed",
                "endpoint": ep,
                "warmup_ms": round(warm_ms, 1),
                "track_a_crsi": ta,
                "track_b_confusable": tb,
                "track_c_3era_bitemporal": tc,
            }

    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(scorecard, indent=2), encoding="utf-8")

    md_path = Path(args.md_out)
    md_path.parent.mkdir(parents=True, exist_ok=True)
    md_path.write_text(build_markdown(scorecard), encoding="utf-8")

    print(f"\nSaved JSON scorecard -> {out_path}")
    print(f"Saved Markdown report -> {md_path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
