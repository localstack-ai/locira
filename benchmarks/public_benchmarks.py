#!/usr/bin/env python3
"""
Locira v4.0 Official Public Third-Party Benchmarks: LoCoMo & LongMemEval-S
==========================================================================
Evaluates unmodified official questions and ground-truth answers from:
  1. LoCoMo (`snap-research/locomo` -> `/tmp/locira_public_data/locomo10.json`)
  2. LongMemEval-S (`xiaowu0162/longmemeval-cleaned` -> `/tmp/locira_public_data/longmemeval_s_cleaned.json`)

Compares No Memory (LoCoMo), Naive Flat RAG (top-6), and Locira v4.0 (`recall --depth deep`),
reporting BOTH deterministic SQuAD-style normalized Token-F1 (plus Cat-5 abstention accuracy)
AND LLM-as-a-Judge binary accuracy alongside host CPU recall latency (`p50`/`p95`).
"""

from __future__ import annotations

import argparse
import json
import math
import os
import re
import socket
import string
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple


DATA_DIR = Path("/tmp/locira_public_data")
LOCOMO_URL = "https://raw.githubusercontent.com/snap-research/locomo/main/data/locomo10.json"
LONGMEM_URL = "https://huggingface.co/datasets/xiaowu0162/longmemeval-cleaned/resolve/main/longmemeval_s_cleaned.json"

LOCOMO_CATEGORIES = {
    1: "Single-Hop",
    2: "Temporal",
    3: "Open-Domain",
    4: "Multi-Hop",
    5: "Adversarial",
}


def strip_reasoning(text: str) -> str:
    if not text:
        return ""
    cleaned = re.sub(r"<think>.*?</think>", "", text, flags=re.DOTALL | re.IGNORECASE)
    cleaned = re.sub(r"<think>.*$", "", cleaned, flags=re.DOTALL | re.IGNORECASE)
    return cleaned.strip()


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
    max_tokens: int = 512,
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
        "chat_template_kwargs": {"enable_thinking": False},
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


def ensure_dataset(url: str, dest: Path) -> Path:
    dest.parent.mkdir(parents=True, exist_ok=True)
    if dest.exists() and dest.stat().st_size > 1000:
        return dest
    print(f"Downloading {url} -> {dest} ...")
    urllib.request.urlretrieve(url, str(dest))
    print(f"  Downloaded {dest.stat().st_size / (1024*1024):.1f} MB")
    return dest


def run_locira(
    bin_path: str,
    locira_home: Path,
    args: List[str],
    project_dir: Optional[Path] = None,
    models_dir: Optional[str] = None,
    disable_onnx: bool = False,
) -> Tuple[Any, float]:
    env = os.environ.copy()
    env["LOCIRA_HOME"] = str(locira_home)
    env["HOME"] = str(locira_home.parent)
    if models_dir:
        env["LOCIRA_MODELS_DIR"] = models_dir
    if disable_onnx:
        env["LOCIRA_DISABLE_ONNX"] = "1"
    cmd = [bin_path]
    if project_dir is not None:
        cmd.extend(["--project", str(project_dir)])
    cmd.extend(["--json", *args])
    t0 = time.perf_counter()
    proc = subprocess.run(cmd, env=env, capture_output=True, text=True, check=False)
    ms = (time.perf_counter() - t0) * 1000.0
    if proc.returncode != 0:
        raise RuntimeError(f"locira error ({proc.returncode}): {proc.stderr or proc.stdout}")
    out = proc.stdout.strip()
    return (json.loads(out) if out else {}), ms


def find_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


class LociraWarmClient:
    """Keeps ONNX sessions hot inside `locira ui` across batch ingest and recall calls."""

    def __init__(
        self,
        bin_path: str,
        locira_home: Path,
        project_dir: Path,
        models_dir: Optional[str] = None,
        disable_onnx: bool = False,
    ) -> None:
        self.port = find_free_port()
        self.base_url = f"http://127.0.0.1:{self.port}"
        env = os.environ.copy()
        env["LOCIRA_HOME"] = str(locira_home)
        env["HOME"] = str(locira_home.parent)
        if models_dir:
            env["LOCIRA_MODELS_DIR"] = models_dir
        if disable_onnx:
            env["LOCIRA_DISABLE_ONNX"] = "1"
        cmd = [
            bin_path,
            "--project",
            str(project_dir),
            "ui",
            "--host",
            "127.0.0.1",
            "--port",
            str(self.port),
        ]
        self.proc = subprocess.Popen(
            cmd,
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            text=True,
        )
        deadline = time.time() + 25.0
        last_err: Optional[Exception] = None
        while time.time() < deadline:
            if self.proc.poll() is not None:
                err_out = self.proc.stderr.read() if self.proc.stderr else ""
                raise RuntimeError(f"locira ui exited early ({self.proc.returncode}): {err_out}")
            try:
                http_json(f"{self.base_url}/v1/viewer/stats", timeout=2)
                return
            except Exception as exc:
                last_err = exc
                time.sleep(0.08)
        self.close()
        raise RuntimeError(f"locira ui failed to start on {self.base_url}: {last_err}")

    def remember_batch(self, items: List[Dict[str, Any]], chunk_size: int = 100) -> None:
        for i in range(0, len(items), chunk_size):
            batch = items[i : i + chunk_size]
            http_json(f"{self.base_url}/v1/remember/batch", {"items": batch}, timeout=120)

    def recall(self, query: str, depth: str = "deep", token_budget: int = 2200) -> Tuple[Dict[str, Any], float]:
        t0 = time.perf_counter()
        res = http_json(
            f"{self.base_url}/v1/recall",
            {"query": query, "depth": depth, "token_budget": token_budget},
            timeout=120,
        )
        ms = (time.perf_counter() - t0) * 1000.0
        return res, ms

    def close(self) -> None:
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait(timeout=5)


def tokenize(text: str) -> List[str]:
    return re.findall(r"[a-z0-9_./:-]+", text.lower())


class NaiveFlatRag:
    def __init__(self) -> None:
        self.docs: List[str] = []

    def add(self, text: str) -> None:
        self.docs.append(text)

    def search(self, query: str, top_k: int = 6) -> str:
        if not self.docs:
            return "(no retrieved context)"
        q_toks = tokenize(query)
        n_docs = len(self.docs)
        df: Dict[str, int] = {}
        doc_tfs: List[Dict[str, int]] = []
        for d in self.docs:
            counts: Dict[str, int] = {}
            for tok in tokenize(d):
                counts[tok] = counts.get(tok, 0) + 1
            doc_tfs.append(counts)
            for tok in counts:
                df[tok] = df.get(tok, 0) + 1
        q_set = set(q_toks)
        scored: List[Tuple[float, str]] = []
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
        return "\n".join(f"- {d}" for _, d in scored[:top_k])


def format_locira_brief(brief: Dict[str, Any]) -> str:
    sections: List[str] = []
    playbooks = brief.get("playbooks_and_rules", []) or []
    if playbooks:
        lines = ["### Rules & Playbooks:"]
        for p in playbooks[:6]:
            lines.append(f"- {p.get('title', '')}: {p.get('procedure_text') or ''}")
        sections.append("\n".join(lines))
    memories = brief.get("memories", []) or []
    if memories:
        lines = ["### Recalled Memories:"]
        for m in memories[:10]:
            lines.append(f"- {m.get('title', '')}: {m.get('content', '')}")
        sections.append("\n".join(lines))
    return "\n\n".join(sections) if sections else "(no retrieved context)"


def normalize_answer(s: str) -> str:
    s = str(s).lower()
    s = "".join(ch for ch in s if ch not in string.punctuation)
    s = re.sub(r"\b(a|an|the)\b", " ", s)
    return " ".join(s.split())


def token_f1(pred: str, gold: str) -> float:
    p_toks = normalize_answer(pred).split()
    g_toks = normalize_answer(gold).split()
    if not p_toks or not g_toks:
        return 1.0 if p_toks == g_toks else 0.0
    common: Dict[str, int] = {}
    for t in g_toks:
        common[t] = common.get(t, 0) + 1
    num_same = 0
    for t in p_toks:
        if common.get(t, 0) > 0:
            num_same += 1
            common[t] -= 1
    if num_same == 0:
        return 0.0
    prec = num_same / len(p_toks)
    rec = num_same / len(g_toks)
    return (2 * prec * rec) / (prec + rec)


def is_abstention(text: str) -> bool:
    low = text.lower()
    return any(
        k in low
        for k in [
            "unknown",
            "not_found",
            "not found",
            "not mentioned",
            "no information",
            "cannot be determined",
            "cannot determine",
            "can't tell",
            "not provided",
            "not stated",
            "does not say",
            "doesn't say",
            "no mention",
            "i don't know",
            "do not know",
        ]
    )


def judge_answer(
    endpoint: str,
    model: str,
    question: str,
    gold: str,
    pred: str,
    is_adversarial: bool = False,
    adv_false_ans: str = "",
    is_preference: bool = False,
) -> bool:
    if is_adversarial:
        if not is_abstention(pred):
            return False
        if adv_false_ans and adv_false_ans.lower() in pred.lower() and not ("not" in pred.lower()):
            return False
        return True
    if not pred.strip():
        return False
    sys_p = "You are a strict benchmark grader. Reply with strictly one word: CORRECT or INCORRECT."
    if is_preference:
        if is_abstention(pred):
            return False
        usr_p = (
            f"Question: {question}\n"
            f"User Preference Rubric: {gold}\n"
            f"Candidate Response: {pred}\n\n"
            "Does the Candidate Response appropriately incorporate and follow the User Preference Rubric (rather than ignoring the preference or refusing)? Reply strictly CORRECT or INCORRECT. Verdict:"
        )
    else:
        usr_p = (
            f"Question: {question}\n"
            f"Gold Reference Answer: {gold}\n"
            f"Candidate Answer: {pred}\n\n"
            "Does the Candidate Answer state the same essential fact/answer as the Gold Reference Answer (equivalent dates/formats count as CORRECT; missing or contradicting facts count as INCORRECT)? Verdict:"
        )
    ans, _, err = chat_complete(endpoint, model, sys_p, usr_p, max_tokens=64, temperature=0.0, timeout=90)
    if err is not None:
        return token_f1(pred, gold) >= 0.5
    return "CORRECT" in ans.upper() and "INCORRECT" not in ans.upper()


def percentile(vals: List[float], p: float) -> float:
    if not vals:
        return 0.0
    s = sorted(vals)
    idx = min(len(s) - 1, max(0, int(math.ceil((p / 100.0) * len(s))) - 1))
    return round(s[idx], 2)


QA_SYS_PROMPT = (
    "Answer the question concisely and directly using ONLY the facts and dates provided in Context. "
    "Convert relative time references carefully against session dates when present. "
    "If the Context does not contain enough information to answer, reply strictly: UNKNOWN / NOT_FOUND."
)

PREF_QA_SYS_PROMPT = (
    "You are a helpful personalized assistant. Use any relevant user preferences, tools, hobbies, "
    "or prior context provided in Context to give a tailored, helpful response to the user's request."
)


def run_locomo(
    bin_path: str,
    endpoint: str,
    model: str,
    total_n: int,
    models_dir: Optional[str] = None,
    server_mode: bool = False,
) -> Dict[str, Any]:
    print(f"\n=== Official Public LoCoMo Benchmark (N={total_n} across 5 categories) ===")
    data_path = ensure_dataset(LOCOMO_URL, DATA_DIR / "locomo10.json")
    convs = json.loads(data_path.read_text(encoding="utf-8"))

    # Stratified sample across categories 1..5 from first 2 conversations (up to total_n)
    per_cat_target = max(1, total_n // 5)
    by_cat: Dict[int, List[Tuple[int, Dict[str, Any]]]] = {1: [], 2: [], 3: [], 4: [], 5: []}
    for c_idx, conv in enumerate(convs[:2]):
        for qa in conv["qa"]:
            cat = int(qa["category"])
            if cat in by_cat and len(by_cat[cat]) < per_cat_target + (4 if cat == 4 else 0):
                by_cat[cat].append((c_idx, qa))

    selected: List[Tuple[int, Dict[str, Any]]] = []
    for cat in [1, 2, 3, 4, 5]:
        selected.extend(by_cat[cat])
    selected = selected[:total_n]
    print(f"  Selected {len(selected)} LoCoMo questions across conversations 0-1.")

    arms = {
        "no_memory": {"correct": 0, "total": 0, "f1_sum": 0.0, "by_cat": {}},
        "naive_rag": {"correct": 0, "total": 0, "f1_sum": 0.0, "by_cat": {}},
        "locira_v4": {"correct": 0, "total": 0, "f1_sum": 0.0, "by_cat": {}},
    }
    cpu_lats: List[float] = []

    with tempfile.TemporaryDirectory(prefix="locira_pub_locomo_") as td:
        tmp = Path(td)
        conv_stores: Dict[int, Tuple[Path, Path, NaiveFlatRag, Optional[LociraWarmClient]]] = {}
        warm_clients: List[LociraWarmClient] = []
        try:
            for c_idx in sorted({ci for ci, _ in selected}):
                conv = convs[c_idx]["conversation"]
                lh = tmp / f"lh_{c_idx}"
                proj = tmp / f"proj_{c_idx}"
                proj.mkdir(parents=True, exist_ok=True)
                run_locira(
                    bin_path,
                    lh,
                    ["init", "--name", f"LoCoMo_{c_idx}", "--summary", "Official LoCoMo dialogue"],
                    proj,
                    models_dir=models_dir,
                )
                naive = NaiveFlatRag()
                client: Optional[LociraWarmClient] = None
                if server_mode:
                    client = LociraWarmClient(bin_path, lh, proj, models_dir=models_dir)
                    warm_clients.append(client)

                # Sort session keys numerically
                s_nums = sorted(int(k.split("_")[1]) for k in conv.keys() if re.fullmatch(r"session_\d+", k))
                batch_items: List[Dict[str, Any]] = []
                ingest_count = 0
                for s_num in s_nums:
                    dt = conv.get(f"session_{s_num}_date_time", "")
                    turns = conv[f"session_{s_num}"]
                    for i in range(0, len(turns), 2):
                        chunk_turns = turns[i : i + 2]
                        lines = [f"[{t.get('dia_id', '')}] {t.get('speaker', '')}: {t.get('text', '')}" for t in chunk_turns]
                        title = f"Session {s_num} ({dt}) {chunk_turns[0].get('dia_id', '')}"
                        content = f"Session Date: {dt}\n" + "\n".join(lines)
                        if client is not None:
                            batch_items.append({"kind": "episode", "title": title, "content": content})
                        else:
                            run_locira(
                                bin_path,
                                lh,
                                ["remember", "--kind", "episode", "--title", title, "--content", content],
                                proj,
                                models_dir=models_dir,
                            )
                        naive.add(f"[{title}] {content}")
                        ingest_count += 1
                if client is not None and batch_items:
                    client.remember_batch(batch_items, chunk_size=100)
                conv_stores[c_idx] = (lh, proj, naive, client)
                print(f"  Ingested LoCoMo conv #{c_idx}: {ingest_count} turn-pair chunks across {len(s_nums)} sessions.")

            for c_idx, qa in selected:
                lh, proj, naive, client = conv_stores[c_idx]
                q = qa["question"]
                cat = int(qa["category"])
                cat_name = LOCOMO_CATEGORIES.get(cat, str(cat))
                is_adv = (cat == 5)
                gold = str(qa.get("adversarial_answer", "") if is_adv else qa.get("answer", ""))

                if client is not None:
                    brief, _ = client.recall(q, depth="deep", token_budget=2200)
                else:
                    brief, _ = run_locira(
                        bin_path,
                        lh,
                        ["recall", q, "--depth", "deep", "--budget", "2200"],
                        proj,
                        models_dir=models_dir,
                    )
                t_ms = float(brief.get("timing_ms", {}).get("total_ms", 0.0))
                if t_ms > 0:
                    cpu_lats.append(t_ms)
                loc_ctx = format_locira_brief(brief)
                rag_ctx = naive.search(q, top_k=6)

                for arm_name, ctx in [("no_memory", "(no memory context)"), ("naive_rag", rag_ctx), ("locira_v4", loc_ctx)]:
                    ans, _, err = chat_complete(endpoint, model, QA_SYS_PROMPT, f"Context:\n{ctx}\n\nQuestion: {q}\n\nAnswer:")
                    ok = False
                    f1 = 0.0
                    if err is None:
                        if is_adv:
                            ok = judge_answer(endpoint, model, q, gold, ans, is_adversarial=True, adv_false_ans=gold)
                            f1 = 1.0 if ok else 0.0
                        else:
                            f1 = token_f1(ans, gold)
                            ok = judge_answer(endpoint, model, q, gold, ans, is_adversarial=False)

                    arms[arm_name]["total"] += 1
                    if ok:
                        arms[arm_name]["correct"] += 1
                    arms[arm_name]["f1_sum"] += f1
                    bc = arms[arm_name]["by_cat"].setdefault(cat_name, {"correct": 0, "total": 0, "f1_sum": 0.0})
                    bc["total"] += 1
                    if ok:
                        bc["correct"] += 1
                    bc["f1_sum"] += f1
        finally:
            for c in warm_clients:
                c.close()

    for arm_name, st in arms.items():
        tot = st["total"]
        st["judge_acc_pct"] = round((st["correct"] / tot) * 100.0, 1) if tot else 0.0
        st["avg_token_f1"] = round(st["f1_sum"] / tot, 3) if tot else 0.0
        for cname, cst in st["by_cat"].items():
            ct = cst["total"]
            cst["judge_acc_pct"] = round((cst["correct"] / ct) * 100.0, 1) if ct else 0.0
            cst["avg_token_f1"] = round(cst["f1_sum"] / ct, 3) if ct else 0.0

    return {"questions_evaluated": len(selected), "cpu_recall_ms": {"p50": percentile(cpu_lats, 50), "p95": percentile(cpu_lats, 95)}, "arms": arms}


def run_longmemeval_s(
    bin_path: str,
    endpoint: str,
    model: str,
    total_n: int,
    models_dir: Optional[str] = None,
    server_mode: bool = False,
) -> Dict[str, Any]:
    print(f"\n=== Official Public LongMemEval-S Benchmark (N={total_n} across all 6 question types) ===")
    data_path = ensure_dataset(LONGMEM_URL, DATA_DIR / "longmemeval_s_cleaned.json")
    rows = json.loads(data_path.read_text(encoding="utf-8"))

    by_type: Dict[str, List[Dict[str, Any]]] = {}
    for row in rows:
        qt = row["question_type"]
        by_type.setdefault(qt, []).append(row)

    per_type = max(1, total_n // max(1, len(by_type)))
    selected: List[Dict[str, Any]] = []
    for qt in sorted(by_type.keys()):
        selected.extend(by_type[qt][:per_type])
    selected = selected[:total_n]
    print(f"  Selected {len(selected)} LongMemEval-S tasks across {len(by_type)} types: { {k: min(len(v), per_type) for k, v in by_type.items()} }")

    arms = {
        "naive_rag": {"correct": 0, "total": 0, "f1_sum": 0.0, "by_type": {}},
        "locira_v4": {"correct": 0, "total": 0, "f1_sum": 0.0, "by_type": {}},
    }
    cpu_lats: List[float] = []

    with tempfile.TemporaryDirectory(prefix="locira_pub_lme_") as td:
        tmp = Path(td)
        for q_idx, row in enumerate(selected, start=1):
            qid = row["question_id"]
            qtype = row["question_type"]
            q = f"{row['question']} (Current reference date: {row.get('question_date', '')})"
            gold = str(row["answer"])
            is_abs = qid.endswith("_abs")

            lh = tmp / f"lh_{q_idx}"
            proj = tmp / f"proj_{q_idx}"
            proj.mkdir(parents=True, exist_ok=True)
            run_locira(
                bin_path,
                lh,
                ["init", "--name", f"LME_{qid}", "--summary", "LongMemEval-S"],
                proj,
                models_dir=models_dir,
            )
            naive = NaiveFlatRag()

            sessions = row["haystack_sessions"]
            dates = row["haystack_dates"]
            batch_items: List[Dict[str, Any]] = []
            for s_idx, (sess, s_date) in enumerate(zip(sessions, dates)):
                buf: List[str] = []
                for turn in sess:
                    role = turn.get("role", "user")
                    txt = str(turn.get("content", ""))[:900]
                    buf.append(f"{role}: {txt}")
                    if len("\n".join(buf)) > 1400:
                        title = f"Session {s_idx+1} ({s_date})"
                        body = f"Session Date: {s_date}\n" + "\n".join(buf)
                        batch_items.append({"kind": "episode", "title": title, "content": body})
                        naive.add(f"[{title}] {body}")
                        buf = []
                if buf:
                    title = f"Session {s_idx+1} ({s_date})"
                    body = f"Session Date: {s_date}\n" + "\n".join(buf)
                    batch_items.append({"kind": "episode", "title": title, "content": body})
                    naive.add(f"[{title}] {body}")

            client: Optional[LociraWarmClient] = None
            try:
                if server_mode:
                    client = LociraWarmClient(bin_path, lh, proj, models_dir=models_dir)
                    if batch_items:
                        client.remember_batch(batch_items, chunk_size=100)
                    brief, _ = client.recall(row["question"], depth="deep", token_budget=2400)
                else:
                    for item in batch_items:
                        run_locira(
                            bin_path,
                            lh,
                            ["remember", "--kind", "episode", "--title", item["title"], "--content", item["content"]],
                            proj,
                            models_dir=models_dir,
                        )
                    brief, _ = run_locira(
                        bin_path,
                        lh,
                        ["recall", row["question"], "--depth", "deep", "--budget", "2400"],
                        proj,
                        models_dir=models_dir,
                    )
            finally:
                if client is not None:
                    client.close()

            t_ms = float(brief.get("timing_ms", {}).get("total_ms", 0.0))
            if t_ms > 0:
                cpu_lats.append(t_ms)
            loc_ctx = format_locira_brief(brief)
            rag_ctx = naive.search(row["question"], top_k=6)

            is_pref = (qtype == "single-session-preference")
            sys_prompt = PREF_QA_SYS_PROMPT if is_pref else QA_SYS_PROMPT
            for arm_name, ctx in [("naive_rag", rag_ctx), ("locira_v4", loc_ctx)]:
                ans, _, err = chat_complete(endpoint, model, sys_prompt, f"Context:\n{ctx}\n\nQuestion: {q}\n\nAnswer:")
                ok = False
                f1 = 0.0
                if err is None:
                    if is_abs:
                        ok = is_abstention(ans)
                        f1 = 1.0 if ok else 0.0
                    else:
                        f1 = token_f1(ans, gold)
                        ok = judge_answer(
                            endpoint,
                            model,
                            row["question"],
                            gold,
                            ans,
                            is_adversarial=False,
                            is_preference=is_pref,
                        )

                arms[arm_name]["total"] += 1
                if ok:
                    arms[arm_name]["correct"] += 1
                arms[arm_name]["f1_sum"] += f1
                bt = arms[arm_name]["by_type"].setdefault(qtype, {"correct": 0, "total": 0, "f1_sum": 0.0})
                bt["total"] += 1
                if ok:
                    bt["correct"] += 1
                bt["f1_sum"] += f1

            if q_idx % 15 == 0:
                print(f"  Progress: {q_idx}/{len(selected)} LongMemEval-S items completed...")

    for arm_name, st in arms.items():
        tot = st["total"]
        st["judge_acc_pct"] = round((st["correct"] / tot) * 100.0, 1) if tot else 0.0
        st["avg_token_f1"] = round(st["f1_sum"] / tot, 3) if tot else 0.0
        for tname, tst in st["by_type"].items():
            tt = tst["total"]
            tst["judge_acc_pct"] = round((tst["correct"] / tt) * 100.0, 1) if tt else 0.0
            tst["avg_token_f1"] = round(tst["f1_sum"] / tt, 3) if tt else 0.0

    return {"questions_evaluated": len(selected), "cpu_recall_ms": {"p50": percentile(cpu_lats, 50), "p95": percentile(cpu_lats, 95)}, "arms": arms}


def build_markdown(sc: Dict[str, Any]) -> str:
    loc = sc["locomo"]
    lme = sc["longmemeval_s"]
    is_onnx = bool(sc.get("models_dir"))
    mode_note = (
        "Locira ran on host CPU (`BAAI/bge-small-en-v1.5-int8` + `cross-encoder/ms-marco-MiniLM-L-6-v2-int8` ONNX + FTS5 + graph + historian) with `0` cloud calls."
        if is_onnx
        else "Locira ran on host CPU (`FTS5 + int8 + graph + historian`) with `0` cloud calls."
    )
    locira_label = "**Locira v4.0 (Neural ONNX CPU)**" if is_onnx else "**Locira v4.0**"
    lines = [
        "# Locira v4.0 Official Public Benchmark Results (`LoCoMo` & `LongMemEval-S`)",
        "",
        f"- **Generated:** `{sc['timestamp_utc']}`",
        f"- **Model & Judge:** `{sc['model']}` (`{sc['endpoint']}`)",
        f"- **Integrity Note:** Unmodified public questions and ground-truth references from `snap-research/locomo` and `xiaowu0162/longmemeval-cleaned`. {mode_note}",
        "",
        f"## 1. Official Public `LoCoMo` (`N={loc['questions_evaluated']}` Stratified Questions Across All 5 Categories)",
        "",
        f"- **Locira Host CPU Deep-Recall Latency:** `p50={loc['cpu_recall_ms']['p50']} ms`, `p95={loc['cpu_recall_ms']['p95']} ms`",
        "",
        "| Arm | Judge Accuracy | Avg Normalized Token-F1 | Single-Hop (Cat 1) | Temporal (Cat 2) | Open-Domain (Cat 3) | Multi-Hop (Cat 4) | Adversarial Abstention (Cat 5) |",
        "| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |",
    ]
    for arm_label, key in [("No Memory", "no_memory"), ("Naive Flat RAG (top-6)", "naive_rag"), (locira_label, "locira_v4")]:
        a = loc["arms"][key]
        bc = a["by_cat"]
        def fmt_c(name: str) -> str:
            c = bc.get(name, {"correct": 0, "total": 0, "judge_acc_pct": 0.0})
            return f"{c['correct']}/{c['total']} ({c['judge_acc_pct']}%)"
        lines.append(
            f"| {arm_label} | **{a['correct']}/{a['total']} ({a['judge_acc_pct']}%)** | `{a['avg_token_f1']:.3f}` | "
            f"{fmt_c('Single-Hop')} | {fmt_c('Temporal')} | {fmt_c('Open-Domain')} | {fmt_c('Multi-Hop')} | {fmt_c('Adversarial')} |"
        )

    lines.extend([
        "",
        f"## 2. Official Public `LongMemEval-S` (`N={lme['questions_evaluated']}` Stratified Questions Across All 6 Categories)",
        "",
        f"- **Locira Host CPU Deep-Recall Latency:** `p50={lme['cpu_recall_ms']['p50']} ms`, `p95={lme['cpu_recall_ms']['p95']} ms`",
        "",
        "| Arm | Judge Accuracy | Avg Token-F1 | single-session-user | single-session-assistant | single-session-preference | multi-session | temporal-reasoning | knowledge-update |",
        "| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |",
    ])
    for arm_label, key in [("Naive Flat RAG (top-6)", "naive_rag"), (locira_label, "locira_v4")]:
        a = lme["arms"][key]
        bt = a["by_type"]
        def fmt_t(name: str) -> str:
            c = bt.get(name, {"correct": 0, "total": 0, "judge_acc_pct": 0.0})
            return f"{c['correct']}/{c['total']} ({c['judge_acc_pct']}%)"
        lines.append(
            f"| {arm_label} | **{a['correct']}/{a['total']} ({a['judge_acc_pct']}%)** | `{a['avg_token_f1']:.3f}` | "
            f"{fmt_t('single-session-user')} | {fmt_t('single-session-assistant')} | {fmt_t('single-session-preference')} | "
            f"{fmt_t('multi-session')} | {fmt_t('temporal-reasoning')} | {fmt_t('knowledge-update')} |"
        )
    lines.append("")
    return "\n".join(lines) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--model", default="Qwen4-35B-A3B-Unbound")
    parser.add_argument("--endpoint", default="http://127.0.0.1:8000/v1")
    parser.add_argument("--bin", default="target/release/locira")
    parser.add_argument("--locomo-n", type=int, default=100)
    parser.add_argument("--longmem-n", type=int, default=60)
    parser.add_argument("--models-dir", default=None)
    parser.add_argument("--server-mode", action="store_true")
    parser.add_argument("--out", default="benchmarks/public_benchmarks_scorecard.json")
    parser.add_argument("--md-out", "--output", dest="md_out", default="benchmarks/PUBLIC_BENCHMARK_RESULTS.md")
    args = parser.parse_args()

    bin_path = str(Path(args.bin).resolve())
    server_mode = bool(args.server_mode or args.models_dir)
    loc_res = run_locomo(bin_path, args.endpoint, args.model, args.locomo_n, models_dir=args.models_dir, server_mode=server_mode)
    lme_res = run_longmemeval_s(bin_path, args.endpoint, args.model, args.longmem_n, models_dir=args.models_dir, server_mode=server_mode)

    sc = {
        "timestamp_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "binary": bin_path,
        "model": args.model,
        "endpoint": args.endpoint,
        "models_dir": args.models_dir,
        "server_mode": server_mode,
        "locomo": loc_res,
        "longmemeval_s": lme_res,
    }
    Path(args.out).write_text(json.dumps(sc, indent=2), encoding="utf-8")
    Path(args.md_out).write_text(build_markdown(sc), encoding="utf-8")
    print(f"\nSaved -> {args.out} & {args.md_out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
