#!/usr/bin/env python3
"""
Locira Live Proactive Curiosity, Sleep Dreaming & Emergent Self-Model Benchmark.

Tests the full awake/asleep curiosity loop end-to-end against live local LLMs in an
isolated temporary LOCIRA_HOME (the host ~/.locira/ brain is never touched):
  1. Clean init & default "curious" temperament (doc/self baseline, zero due pokes).
  2. Live `POST /v1/sleep` against the model (checking Sleep Dreaming seeds & Self-Model reflections).
  3. Curiosity Gap Scanner + Option-2 Poke Prompt (`score <= 0.62`, `[LOCIRA CURIOSITY RESEARCH POKE]`).
  4. Live LLM research turn -> stored as `origin="self_researched"` provisional halo node (`trust ~0.65`).
  5. Proactivity Slider (`0.0`, `0.45`, `0.90`) mode switching.
  6. Validation Lock-In (`loved` -> trust boost + `likes` trait) & Demotion (`flopped` -> trust drop + `dislikes` trait).
  7. Self Trait Prune (`DELETE /v1/self/traits/{id}`) + Recall `self_context` vs `--small-model` gating.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple


def strip_reasoning(text: str) -> str:
    cleaned = re.sub(r"<think>.*?</think>", "", text or "", flags=re.DOTALL)
    cleaned = re.sub(r"<\|channel\|>thought\s*.*?(?:<\|channel\|>final|<\|end\|>|$)", "", cleaned, flags=re.DOTALL)
    cleaned = re.sub(r"</?(?:thought|think)>", "", cleaned)
    return cleaned.strip()


def http_json(url: str, payload: Optional[Dict[str, Any]] = None, method: Optional[str] = None, timeout: int = 180) -> Any:
    data = None if payload is None else json.dumps(payload).encode("utf-8")
    req_method = method or ("POST" if payload is not None else "GET")
    headers = {"Content-Type": "application/json"} if payload is not None else {}
    req = urllib.request.Request(url, data=data, headers=headers, method=req_method)
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        raw = resp.read().decode("utf-8", errors="replace").strip()
        return json.loads(raw) if raw else {}


def list_endpoint_models(endpoint: str) -> List[str]:
    try:
        res = http_json(f"{endpoint.rstrip('/')}/models", timeout=10)
        return [m["id"] for m in res.get("data", []) if isinstance(m, dict) and m.get("id")]
    except Exception:
        return []


def chat_complete(
    endpoint: str,
    model: str,
    system_prompt: str,
    user_prompt: str,
    max_tokens: int = 384,
    temperature: float = 0.3,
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
        cleaned = strip_reasoning(msg.get("content") or "")
        if not cleaned and msg.get("reasoning_content"):
            cleaned = strip_reasoning(msg["reasoning_content"])
        return cleaned, ms, None
    except Exception as exc:
        return "", (time.perf_counter() - t0) * 1000.0, str(exc)


def select_endpoint_for_model(model: str, endpoints: List[str]) -> Tuple[Optional[str], float, Optional[str]]:
    last_err = None
    for ep in endpoints:
        avail = list_endpoint_models(ep)
        if avail and model not in avail:
            last_err = f"{model} not advertised on {ep}"
            continue
        ans, ms, err = chat_complete(ep, model, "Respond concisely.", "Warmup check. Reply OK.", max_tokens=64, timeout=90)
        if err is None and ans:
            return ep, ms, None
        last_err = f"{ep}: {err or 'empty warmup response'}"
    return None, 0.0, last_err


def find_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def run_locira(bin_path: str, locira_home: Path, args: List[str], parse_json: bool = True) -> Tuple[Any, float]:
    env = os.environ.copy()
    env["LOCIRA_HOME"] = str(locira_home)
    env["HOME"] = str(locira_home.parent)
    cmd = [bin_path]
    if parse_json:
        cmd.append("--json")
    cmd.extend(args)
    t0 = time.perf_counter()
    proc = subprocess.run(cmd, env=env, capture_output=True, text=True, check=False)
    ms = (time.perf_counter() - t0) * 1000.0
    if proc.returncode != 0:
        raise RuntimeError(f"locira failed ({proc.returncode}): {' '.join(cmd)}\nSTDOUT: {proc.stdout}\nSTDERR: {proc.stderr}")
    out = proc.stdout.strip()
    if not parse_json:
        return out, ms
    return (json.loads(out) if out else {}), ms


def bench_model(bin_path: str, model: str, endpoints: List[str]) -> Dict[str, Any]:
    ep, warmup_ms, ep_err = select_endpoint_for_model(model, endpoints)
    if ep is None:
        return {"model": model, "passed": False, "error": f"No live endpoint: {ep_err}"}

    with tempfile.TemporaryDirectory(prefix="locira_curiosity_bench_") as td:
        root = Path(td)
        locira_home = root / ".locira"
        locira_home.mkdir(parents=True, exist_ok=True)
        port = find_free_port()
        base_url = f"http://127.0.0.1:{port}"

        env = os.environ.copy()
        env["LOCIRA_HOME"] = str(locira_home)
        env["HOME"] = str(root)

        # 1. Clean baseline
        doc, _ = run_locira(bin_path, locira_home, ["doctor"])
        self_init, _ = run_locira(bin_path, locira_home, ["self", "show"])
        doctor_clean_ok = bool(doc.get("ok")) and doc.get("attention", {}).get("due_pokes_count") == 0
        base_temp_ok = (
            self_init.get("base_temperament") == "curious"
            and len(self_init.get("temperament", [])) == 3
        )

        # Launch ephemeral locira ui server
        srv = subprocess.Popen(
            [bin_path, "ui", "--host", "127.0.0.1", "--port", str(port)],
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        try:
            ready = False
            for _ in range(40):
                try:
                    http_json(f"{base_url}/v1/curiosity/status", timeout=2)
                    ready = True
                    break
                except Exception:
                    time.sleep(0.15)
            if not ready:
                raise RuntimeError("locira ui server failed to become ready")

            # 2. Configure Sleep LLM + Curiosity + Attention Executor for dry-run Option-2 pokes
            settings_res = http_json(
                f"{base_url}/v1/settings",
                {
                    "sleep.provider": "openai_compatible",
                    "sleep.api_base": ep,
                    "sleep.model": model,
                    "sleep.timeout_secs": 120,
                    "attention.executor": "opencode",
                    "attention.default_autonomy": "propose",
                    "curiosity.enabled": True,
                    "curiosity.proactivity": 0.65,
                    "curiosity.dream_in_sleep": True,
                    "curiosity.self_model_enabled": True,
                },
            )
            sleep_test = http_json(f"{base_url}/v1/sleep/test", {}, timeout=60)

            # 3. Seed rich cross-domain episodic + permanent memories for Dreaming & Gap Scanning
            seed_items = [
                ("Acid + fat pan sauce balance", "Off-heat citrus juice brightens rich butter-mounted pan sauces by balancing lipid coating on the palate.", "fact", "cooking/flavor", True),
                ("Shallow caramelization observation", "Noticed today that adding a spoonful of white miso paste halfway through caramelizing onions makes them savory and deeply brown faster.", "episode", "cooking/flavor", False),
                ("Maillard reaction amine sugars", "Reducing sugars and free amino acids react above 140C to produce melanoidins and roasted aroma compounds.", "fact", "cooking/chemistry", False),
                ("SQLite WAL contention pattern", "Single-writer WAL mode needs busy_timeout and short transactions to prevent concurrent reader/writer stalls.", "fact", "systems/sqlite", True),
                ("Bounded RSS arena allocation", "Reusing bump-allocated scratch arenas during recall cuts heap fragmentation under bursty queries.", "episode", "systems/rust", False),
            ]
            for title, content, kind, topic, perm in seed_items:
                http_json(
                    f"{base_url}/v1/remember",
                    {
                        "title": title,
                        "content": content,
                        "kind": kind,
                        "topic_path": topic,
                        "permanent": perm,
                    },
                )

            # 4. Run Live Sleep Consolidation + Dreaming
            t0 = time.perf_counter()
            sleep_rep = http_json(f"{base_url}/v1/sleep", {}, timeout=180)
            sleep_ms = (time.perf_counter() - t0) * 1000.0
            sleep_llm_ran = (
                sleep_rep.get("llm_items_processed", 0) > 0
                and not sleep_rep.get("sleep_warning")
            )
            dream_seeds = int(sleep_rep.get("llm_curiosity_seeds", 0))
            dream_reflections = int(sleep_rep.get("llm_self_reflections", 0))

            # 5. Seed explicit curiosity question & verify Option-2 Curiosity Gap Poke
            seed_out = http_json(
                f"{base_url}/v1/curiosity/seed",
                {"question": "Why does white miso amplify caramelized onions chemically?", "topic_path": "cooking/umami"},
            )
            cur_status_mid = http_json(f"{base_url}/v1/curiosity/status")
            run_locira(bin_path, locira_home, ["poke", "scan"])
            due_pokes, _ = run_locira(bin_path, locira_home, ["poke", "list"])
            cur_poke = next((p for p in due_pokes if p.get("kind") == "curiosity_gap"), None)
            dispatch_args = ["poke", "dispatch", "--dry-run"]
            if cur_poke is not None and cur_poke.get("id") is not None:
                dispatch_args = ["poke", "dispatch", "--id", str(cur_poke["id"]), "--dry-run"]
            poke_dry, _ = run_locira(bin_path, locira_home, dispatch_args)
            cmd_preview = poke_dry.get("command_preview") or ""
            full_prompt = poke_dry.get("output_excerpt") or ""
            poke_ok = (
                cur_poke is not None
                and float(cur_poke.get("score", 1.0)) <= 0.625
                and "CURIOSITY RESEARCH POKE" in cmd_preview.upper()
                and "CURIOSITY RESEARCH POKE" in full_prompt.upper()
                and poke_dry.get("autonomy") == "propose"
            )

            # 6. Execute live LLM research turn from the Option-2 Poke Prompt & store provisional node
            research_sys = (
                "You are executing a Locira Option-2 Curiosity Research Poke. "
                "Give a direct, crisp 3-sentence synthesis grounded in chemistry without meta commentary."
            )
            research_ans, research_ms, research_err = chat_complete(
                ep,
                model,
                research_sys,
                full_prompt or cmd_preview or "Why does white miso amplify caramelized onions chemically?",
                max_tokens=768,
            )
            research_ok = (research_err is None) and len(research_ans) >= 40
            prov_rem = http_json(
                f"{base_url}/v1/remember",
                {
                    "title": "White miso fermentation boosts Maillard & glutamate umami",
                    "content": research_ans or "Koji enzymes hydrolyze proteins into free glutamates and simple sugars that accelerate Maillard browning and savory depth.",
                    "kind": "fact",
                    "origin": "self_researched",
                    "topic_path": "cooking/umami",
                    "permanent": True,
                    "metadata_json": {"novelty_score": 0.90, "relevance_score": 0.90, "cross_topic_bridge": True},
                },
            )
            disc_id = int(prov_rem["id"])

            # Verify provisional outer-halo status + viewer origin
            discs_before = http_json(f"{base_url}/v1/curiosity/discoveries")
            viewer_items = http_json(f"{base_url}/v1/viewer/items")
            viewer_node = next((it for it in viewer_items.get("items", []) if it.get("id") == disc_id), None)
            provisional_trust = float((viewer_node or {}).get("trust_score", 0.0))
            provisional_halo_ok = (
                (viewer_node or {}).get("origin") == "self_researched"
                and 0.55 <= provisional_trust <= 0.75
                and any(d.get("id") == disc_id for d in discs_before.get("discoveries", []))
            )

            # 7. Test Proactivity Slider modes (0.0 -> 0.45 -> 0.90)
            slider_modes = {}
            for val in (0.0, 0.45, 0.90):
                p_res, _ = run_locira(bin_path, locira_home, ["curiosity", "proactivity", str(val)])
                slider_modes[str(val)] = p_res.get("band")
            slider_ok = len({v for v in slider_modes.values() if v}) == 3

            # 8. Test Validation Lock-In (loved) & Demotion (flopped) + Emergent Self-Model updates
            fb_loved = http_json(
                f"{base_url}/v1/curiosity/discoveries/{disc_id}/feedback",
                {"outcome": "loved", "note": "Practical mechanism with fermentation depth"},
            )
            weak_rem = http_json(
                f"{base_url}/v1/remember",
                {
                    "title": "Boil pasta in plain lukewarm water",
                    "content": "Low-signal filler culinary claim without mechanism.",
                    "kind": "fact",
                    "origin": "self_researched",
                    "topic_path": "cooking/misc",
                    "permanent": True,
                    "metadata_json": {"novelty_score": 0.68, "relevance_score": 0.68},
                },
            )
            weak_id = int(weak_rem["id"])
            fb_flopped = http_json(
                f"{base_url}/v1/curiosity/discoveries/{weak_id}/feedback",
                {"outcome": "flopped", "note": "Trivial filler advice"},
            )

            viewer_after = http_json(f"{base_url}/v1/viewer/items")
            loved_after = next((it for it in viewer_after.get("items", []) if it.get("id") == disc_id), {})
            flopped_after = next((it for it in viewer_after.get("items", []) if it.get("id") == weak_id), {})
            lock_in_ok = float(loved_after.get("trust_score", 0.0)) >= 0.80 and float(flopped_after.get("trust_score", 1.0)) <= 0.45

            self_after_fb = http_json(f"{base_url}/v1/self/profile")
            likes = self_after_fb.get("likes", [])
            dislikes = self_after_fb.get("dislikes", [])
            emergent_traits_ok = len(likes) >= 1 and len(dislikes) >= 1

            # 9. Test Self Trait Prune + Recall self_context vs --small-model gating
            prune_ok = False
            if likes:
                like_id = int(likes[0]["id"])
                http_json(f"{base_url}/v1/self/traits/{like_id}", method="DELETE")
                self_pruned = http_json(f"{base_url}/v1/self/profile")
                prune_ok = len(self_pruned.get("likes", [])) == len(likes) - 1

            recall_normal, recall_ms = run_locira(bin_path, locira_home, ["recall", "white miso caramelized onions"])
            recall_small, _ = run_locira(bin_path, locira_home, ["recall", "white miso caramelized onions", "--small-model"])
            recall_self_ok = (
                len(recall_normal.get("self_context", [])) >= 1
                and len(recall_small.get("self_context", [])) == 0
            )

            checks = {
                "doctor_clean_ok": doctor_clean_ok,
                "base_temperament_ok": base_temp_ok,
                "sleep_connection_ok": bool(sleep_test.get("ok")),
                "sleep_llm_ran_ok": sleep_llm_ran,
                "curiosity_poke_ok": poke_ok,
                "live_llm_research_ok": research_ok,
                "provisional_halo_ok": provisional_halo_ok,
                "slider_modes_ok": slider_ok,
                "validation_lock_in_and_demotion_ok": lock_in_ok,
                "emergent_likes_dislikes_ok": emergent_traits_ok,
                "self_prune_ok": prune_ok,
                "recall_self_budget_ok": recall_self_ok,
            }
            passed_count = sum(1 for v in checks.values() if v)
            return {
                "model": model,
                "endpoint": ep,
                "warmup_ms": round(warmup_ms, 1),
                "sleep_ms": round(sleep_ms, 1),
                "sleep_report": sleep_rep,
                "dream_curiosity_seeds": dream_seeds,
                "dream_self_reflections": dream_reflections,
                "curiosity_poke": cur_poke,
                "poke_dry_run": poke_dry,
                "research_ms": round(research_ms, 1),
                "research_excerpt": research_ans[:220],
                "provisional_trust": round(provisional_trust, 3),
                "loved_trust": round(float(loved_after.get("trust_score", 0.0)), 3),
                "flopped_trust": round(float(flopped_after.get("trust_score", 0.0)), 3),
                "slider_modes": slider_modes,
                "recall_ms": round(recall_ms, 2),
                "self_profile_after_sleep": self_after_fb.get("summary_stats") or {
                    "temperament": len(self_after_fb.get("temperament", [])),
                    "likes": len(likes),
                    "dislikes": len(dislikes),
                },
                "curiosity_status": cur_status_mid,
                "checks": checks,
                "checks_passed": passed_count,
                "checks_total": len(checks),
                "passed": all(checks.values()),
            }
        finally:
            srv.terminate()
            try:
                srv.wait(timeout=5)
            except subprocess.TimeoutExpired:
                srv.kill()


def write_markdown(path: Path, results: List[Dict[str, Any]], bin_path: str) -> None:
    lines = [
        "# Locira Live Proactive Curiosity, Sleep Dreaming & Self-Model Benchmark",
        "",
        f"- **Generated:** `{time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())}`",
        f"- **Binary:** `{bin_path}`",
        "",
        "## Headline Results",
        "",
        "| Model | Endpoint | Checks Passed | Sleep LLM (`ms`) | Dream Seeds / Reflections | Research Turn (`ms`) | Trust Lifecycle (`Prov -> Loved / Flopped`) | Recall (`ms`) |",
        "| :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: |",
    ]
    for r in results:
        if r.get("error"):
            lines.append(f"| `{r['model']}` | N/A | **0/12** (`{r['error']}`) | N/A | N/A | N/A | N/A | N/A |")
            continue
        lines.append(
            f"| `{r['model']}` | `{r['endpoint']}` | **{r['checks_passed']}/{r['checks_total']}** | "
            f"{r['sleep_ms']} ms | `{r['dream_curiosity_seeds']}` / `{r['dream_self_reflections']}` | "
            f"{r['research_ms']} ms | `{r['provisional_trust']} -> {r['loved_trust']} / {r['flopped_trust']}` | {r['recall_ms']} ms |"
        )

    lines.append("")
    lines.append("## Per-Model Details")
    for r in results:
        lines.append("")
        lines.append(f"### `{r['model']}`")
        if r.get("error"):
            lines.append(f"- **Error:** `{r['error']}`")
            continue
        lines.append(f"- **Checks:** `{json.dumps(r['checks'])}`")
        lines.append(f"- **Slider Modes (`0.0 / 0.45 / 0.90`):** `{json.dumps(r['slider_modes'])}`")
        lines.append(f"- **Sleep Report:** `{json.dumps(r['sleep_report'])}`")
        lines.append(f"- **Research Output Excerpt:** {r['research_excerpt']}")
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def main() -> int:
    ap = argparse.ArgumentParser(description="Live Proactive Curiosity & Sleep Dreaming benchmark")
    ap.add_argument("--models", default="Inkling-2-Mini-IQ4R,Qwen4-35B-A3B-Unbound")
    ap.add_argument("--endpoints", default="http://127.0.0.1:8000/v1,http://127.0.0.1:8899/v1")
    ap.add_argument("--bin", default="target/release/locira")
    ap.add_argument("--models-dir", default=None, help="ONNX models directory (defaults to ~/.locira/models if present)")
    ap.add_argument("--no-onnx", action="store_true", help="Disable ONNX models")
    ap.add_argument("--out", default="benchmarks/proactive_curiosity_scorecard.json")
    ap.add_argument("--md-out", default="benchmarks/PROACTIVE_CURIOSITY_RESULTS.md")
    args = ap.parse_args()

    if args.no_onnx:
        os.environ["LOCIRA_DISABLE_ONNX"] = "1"
        os.environ.pop("LOCIRA_MODELS_DIR", None)
    else:
        mdir = Path(args.models_dir).expanduser() if args.models_dir else (Path.home() / ".locira" / "models")
        if (mdir / "manifest.json").exists():
            os.environ["LOCIRA_MODELS_DIR"] = str(mdir)

    models = [m.strip() for m in args.models.split(",") if m.strip()]
    endpoints = [e.strip() for e in args.endpoints.split(",") if e.strip()]

    results = []
    for m in models:
        print(f"=== Proactive Curiosity + Sleep Dreaming Benchmark: {m} ===")
        res = bench_model(args.bin, m, endpoints)
        results.append(res)
        print(f"  Result: passed={res.get('passed')} ({res.get('checks_passed', 0)}/{res.get('checks_total', 0)})")

    payload = {"models": results, "overall_passed": all(r.get("passed") for r in results)}
    Path(args.out).write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    write_markdown(Path(args.md_out), results, args.bin)
    print(f"Saved JSON -> {args.out}")
    print(f"Saved Markdown -> {args.md_out}")
    return 0 if payload["overall_passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
