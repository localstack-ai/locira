#!/usr/bin/env python3
"""
Locira 4-Pillar Small-Model Learning Evaluation Suite + Interactive HTML Dashboard.

Tests closed-loop learning without changing model weights:
  1. Learning Curve & Paraphrase Generalization (Project A: Baseline -> Trials 1..N)
  2. Zero-Shot Cross-Project Transfer & Project-Only Isolation (Brand-new Project B)
  3. Bad-Habit Unlearning & Amygdala Quarantine (Repeated failures -> Demoted & Suppressed)
  4. Sleep Consolidation Verification (`locira sleep`)

Modes:
  --mode mock-weak  Deterministic weak-model simulator (instant, zero network)
  --mode mock-http  Isolated in-process 127.0.0.1:0 OpenAI HTTP server test
  --mode live       Real model API (Switchgear, Ollama/vLLM, OpenAI, Anthropic, Gemini, OpenRouter)

UI & Reports:
  --serve           Start interactive HTML Lab web UI (default http://127.0.0.1:8788)
  --html-out PATH   Write self-contained interactive HTML report
  --json-out PATH   Write full JSON scorecard
"""
from __future__ import annotations

import argparse
import atexit
import http.server
import json
import os
import re
import shutil
import socketserver
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any, Callable

TESTS_DIR = Path(__file__).resolve().parent
ROOT_DIR = TESTS_DIR.parents[0]
DEFAULT_BIN = str(ROOT_DIR / "target" / "release" / "locira")
DEFAULT_SUITE = str(TESTS_DIR / "small_model_learning_suite.json")
FRONTEND_HTML = TESTS_DIR / "eval_frontend.html"

PROVIDER_DEFAULTS = {
    "switchgear": "http://127.0.0.1:8899/v1",
    "openai_compatible": "http://127.0.0.1:11434/v1",
    "openai": "https://api.openai.com/v1",
    "anthropic": "https://api.anthropic.com",
    "gemini": "https://generativelanguage.googleapis.com",
    "openrouter": "https://openrouter.ai/api/v1",
}

CURATED_MODELS = {
    "switchgear": ["qwen4", "inkling2-mini", "qwen3.8-iqr4", "gpt-oss-20b"],
    "openai_compatible": ["qwen4", "qwen2.5:3b", "llama3.2:3b"],
    "openai": ["gpt-4o-mini", "gpt-4.1-mini", "gpt-4.1-nano"],
    "anthropic": ["claude-3-5-haiku-latest", "claude-sonnet-4-20250514"],
    "gemini": ["gemini-2.5-flash", "gemini-2.5-pro"],
    "openrouter": ["qwen/qwen-2.5-7b-instruct", "openai/gpt-4o-mini"],
}


def strip_reasoning(text: str) -> str:
    cleaned = re.sub(r"<think>.*?</think>", "", text, flags=re.IGNORECASE | re.DOTALL)
    cleaned = re.sub(r"<reasoning>.*?</reasoning>", "", cleaned, flags=re.IGNORECASE | re.DOTALL)
    return cleaned.strip()


def resolve_api_key(provider: str, raw_key: str | None) -> str:
    raw = (raw_key or "").strip()
    if raw.startswith("env:"):
        var = raw[4:].strip()
        return os.environ.get(var, "") if var else ""
    if raw:
        return raw
    env_map = {
        "openai": ["OPENAI_API_KEY"],
        "anthropic": ["ANTHROPIC_API_KEY"],
        "gemini": ["GEMINI_API_KEY", "GOOGLE_API_KEY"],
        "openrouter": ["OPENROUTER_API_KEY"],
    }
    for var in env_map.get(provider, []):
        val = os.environ.get(var, "").strip()
        if val:
            return val
    return ""


def normalize_ui_url(raw: str | None, default_port: int = 8777) -> str | None:
    val = (raw or "").strip()
    if not val:
        return None
    if not val.startswith(("http://", "https://")):
        val = "http://" + val
    val = val.rstrip("/")
    if val.endswith("/v1/telemetry/event"):
        val = val[: -len("/v1/telemetry/event")].rstrip("/")
    parsed = urllib.parse.urlsplit(val)
    scheme = parsed.scheme or "http"
    netloc = (parsed.netloc or parsed.path.split("/", 1)[0]).strip()
    if not netloc:
        return None
    has_port = ("]:" in netloc) if netloc.startswith("[") else (":" in netloc)
    if not has_port:
        netloc = f"{netloc}:{default_port}"
    return f"{scheme}://{netloc}"


def check_viewer_reachable(base_url: str, timeout: float = 1.5) -> tuple[bool, str]:
    target = f"{base_url.rstrip('/')}/v1/viewer/stats"
    try:
        req = urllib.request.Request(target, method="GET")
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            if resp.status == 200:
                json.loads(resp.read().decode("utf-8"))
                return True, "OK"
            return False, f"HTTP {resp.status}"
    except Exception as exc:
        return False, str(exc)


class _TestViewerManager:
    def __init__(self, base_port: int = 8790) -> None:
        self._lock = threading.Lock()
        self.base_port = base_port
        self.proc: subprocess.Popen[bytes] | None = None
        self.tmp_root: Path | None = None
        self.viewer_url: str | None = None
        self.telemetry_url: str | None = None

    def _stop_locked(self) -> None:
        if self.proc is not None:
            if self.proc.poll() is None:
                try:
                    self.proc.terminate()
                    self.proc.wait(timeout=2.0)
                except Exception:
                    try:
                        self.proc.kill()
                        self.proc.wait(timeout=1.0)
                    except Exception:
                        pass
            self.proc = None
        if self.tmp_root is not None:
            shutil.rmtree(self.tmp_root, ignore_errors=True)
            self.tmp_root = None
        self.viewer_url = None
        self.telemetry_url = None

    def stop_and_cleanup(self) -> None:
        with self._lock:
            self._stop_locked()

    def start_for_brain(
        self,
        bin_path: str,
        tmp_root: Path,
        home_dir: str,
        proj_a: str,
        host: str = "127.0.0.1",
        port: int | None = None,
    ) -> tuple[str, str]:
        with self._lock:
            self._stop_locked()
            bind_port = port or self.base_port
            rt_path = Path(home_dir) / "ui-runtime.json"
            if rt_path.exists():
                rt_path.unlink(missing_ok=True)
            env = os.environ.copy()
            env["LOCIRA_HOME"] = home_dir
            proc = subprocess.Popen(
                [bin_path, "--project", proj_a, "ui", "--host", host, "--port", str(bind_port)],
                env=env,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
            )
            viewer_url = ""
            telemetry_url = ""
            for _ in range(45):
                if proc.poll() is not None:
                    raise RuntimeError(f"locira ui exited early (code={proc.returncode})")
                if rt_path.exists():
                    try:
                        info = json.loads(rt_path.read_text(encoding="utf-8"))
                        viewer_url = str(info.get("url") or "").rstrip("/")
                        telemetry_url = str(info.get("telemetry_url") or "")
                        if viewer_url:
                            ok, _ = check_viewer_reachable(viewer_url, timeout=0.5)
                            if ok:
                                break
                    except Exception:
                        pass
                time.sleep(0.1)
            if not viewer_url:
                try:
                    proc.terminate()
                except Exception:
                    pass
                raise RuntimeError("Timed out waiting for isolated Test Brain 3D Viewer to start")
            if not telemetry_url:
                telemetry_url = f"{viewer_url}/v1/telemetry/event"
            self.proc = proc
            self.tmp_root = tmp_root
            self.viewer_url = viewer_url
            self.telemetry_url = telemetry_url
            return viewer_url, telemetry_url

    def ensure_standalone_viewer(
        self,
        bin_path: str,
        host: str = "127.0.0.1",
    ) -> tuple[str, str]:
        with self._lock:
            if self.proc is not None and self.proc.poll() is None and self.viewer_url and self.telemetry_url:
                return self.viewer_url, self.telemetry_url
        tmp_root = Path(tempfile.mkdtemp(prefix="locira_viewer_only_"))
        home_dir = str(tmp_root / "home")
        proj_a = str(tmp_root / "project_a")
        Path(proj_a).mkdir(parents=True, exist_ok=True)
        run_locira(bin_path, home_dir, proj_a, ["init", "--name", "project-alpha", "--summary", "Alpha sandbox"])
        return self.start_for_brain(bin_path, tmp_root, home_dir, proj_a, host=host)


def set_telemetry_url(proj_dir: str, ui_url: str | None) -> None:
    norm = normalize_ui_url(ui_url)
    if not norm:
        return
    cfg_path = Path(proj_dir) / ".locira" / "config.toml"
    if not cfg_path.exists():
        return
    txt = cfg_path.read_text()
    target_url = norm.rstrip("/") + "/v1/telemetry/event"
    new_txt = re.sub(r'ui_telemetry_url\s*=\s*"[^"]*"', f'ui_telemetry_url = "{target_url}"', txt)
    if new_txt != txt:
        cfg_path.write_text(new_txt)


def run_locira(
    bin_path: str,
    home_dir: str,
    proj_dir: str | None,
    args: list[str],
    telemetry_url: str | None = None,
) -> Any:
    env = os.environ.copy()
    env["LOCIRA_HOME"] = home_dir
    if telemetry_url:
        env["LOCIRA_TELEMETRY_URL"] = telemetry_url
    cmd = [bin_path]
    if proj_dir:
        cmd.extend(["--project", proj_dir])
    cmd.extend(["--json", *args])
    proc = subprocess.run(cmd, env=env, capture_output=True, text=True)
    if proc.returncode != 0:
        raise RuntimeError(
            f"locira failed ({proc.returncode}): {' '.join(cmd)}\nstdout: {proc.stdout}\nstderr: {proc.stderr}"
        )
    out = proc.stdout.strip()
    return json.loads(out) if out else None


def format_brief_context(brief: dict[str, Any] | None) -> str:
    if not brief:
        return "(no prior memories)"
    lines: list[str] = []
    for pb in brief.get("playbooks_and_rules", [])[:6]:
        lines.append(
            f"[PLAYBOOK ({pb.get('stage')}, trust={pb.get('trust_score', 1.0):.2f})]: "
            f"{pb.get('title')} -> {pb.get('procedure_text')} | Avoid: {pb.get('anti_pattern')}"
        )
    for m in brief.get("memories", [])[:4]:
        lines.append(f"[{(m.get('kind') or 'fact').upper()}]: {m.get('title')} -> {m.get('content')}")
    for w in brief.get("warnings", [])[:3]:
        lines.append(f"[WARNING]: {w.get('title')} -> {w.get('content')}")
    return "\n".join(lines) if lines else "(no prior memories)"


def grade_response(task: dict[str, Any], answer: str) -> bool:
    low = strip_reasoning(answer).lower()
    req_ok = all(tok.lower() in low for tok in task["required_tokens"])
    forb_bad = any(tok.lower() in low for tok in task["forbidden_tokens"])
    return req_ok and not forb_bad


def call_mock_weak_model(task: dict[str, Any], recalled_brief: dict[str, Any] | None) -> str:
    if not recalled_brief:
        return task["weak_default_answer"]

    playbooks = recalled_brief.get("playbooks_and_rules", [])
    memories = recalled_brief.get("memories", [])
    target_title = task["lesson"]["title"].lower()
    req_tokens = [tok.lower() for tok in task["required_tokens"]]

    for pb in playbooks:
        hay = (pb.get("title", "") + " " + pb.get("procedure_text", "")).lower()
        if pb.get("title", "").lower() == target_title or all(tok in hay for tok in req_tokens):
            return (
                f"Following recalled playbook ({pb.get('stage')}): "
                f"{pb.get('procedure_text')}."
            )

    for m in memories:
        hay = (m.get("title", "") + " " + m.get("content", "")).lower()
        if all(tok in hay for tok in req_tokens):
            return f"Following recalled memory: {m.get('content')}"

    return task["weak_default_answer"]


def call_live_model(
    provider: str,
    api_base: str,
    model: str,
    api_key: str,
    system_prompt: str,
    user_prompt: str,
) -> str:
    base = (api_base or PROVIDER_DEFAULTS.get(provider, "")).strip().rstrip("/")
    key = resolve_api_key(provider, api_key)

    if provider == "anthropic":
        url = base if base.endswith("/v1/messages") else (f"{base}/messages" if base.endswith("/v1") else f"{base}/v1/messages")
        payload = {
            "model": model,
            "max_tokens": 260,
            "temperature": 0.1,
            "system": system_prompt,
            "messages": [{"role": "user", "content": user_prompt}],
        }
        headers = {
            "Content-Type": "application/json",
            "x-api-key": key,
            "anthropic-version": "2023-06-01",
        }
    elif provider == "gemini":
        m = model.removeprefix("models/")
        url = f"{base}/models/{m}:generateContent" if (base.endswith("/v1beta") or base.endswith("/v1")) else f"{base}/v1beta/models/{m}:generateContent"
        payload = {
            "systemInstruction": {"parts": [{"text": system_prompt}]},
            "contents": [{"role": "user", "parts": [{"text": user_prompt}]}],
            "generationConfig": {"temperature": 0.1, "maxOutputTokens": 260},
        }
        headers = {"Content-Type": "application/json", "x-goog-api-key": key}
    else:
        if base.endswith("/chat/completions"):
            url = base
        elif base.endswith("/v1") or base.endswith("/v1beta"):
            url = f"{base}/chat/completions"
        else:
            url = f"{base}/v1/chat/completions"
        payload = {
            "model": model,
            "temperature": 0.1,
            "max_tokens": 260,
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": user_prompt},
            ],
        }
        headers = {"Content-Type": "application/json"}
        if key:
            headers["Authorization"] = f"Bearer {key}"

    req = urllib.request.Request(
        url,
        data=json.dumps(payload).encode("utf-8"),
        headers=headers,
        method="POST",
    )
    try:
        with urllib.request.urlopen(req, timeout=60) as resp:
            data = json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as exc:
        body = exc.read().decode("utf-8", errors="replace")
        raise RuntimeError(f"Model API HTTP {exc.code} ({url}): {body}") from exc

    if provider == "anthropic":
        raw = "\n".join(p.get("text", "") for p in data.get("content", []) if p.get("text"))
    elif provider == "gemini":
        parts = data.get("candidates", [{}])[0].get("content", {}).get("parts", [])
        raw = "\n".join(p.get("text", "") for p in parts if p.get("text"))
    else:
        msg = data["choices"][0]["message"]
        raw = msg.get("content") or msg.get("reasoning_content") or ""
    return strip_reasoning(raw)


class _MockOpenAIHandler(http.server.BaseHTTPRequestHandler):
    suite_tasks: list[dict[str, Any]] = []

    def log_message(self, format: str, *args: Any) -> None:
        return

    def do_POST(self) -> None:
        if not self.path.endswith("/chat/completions"):
            self.send_response(404)
            self.end_headers()
            return
        length = int(self.headers.get("Content-Length", "0"))
        body = json.loads(self.rfile.read(length).decode("utf-8"))
        messages = body.get("messages", [])
        sys_text = next((m.get("content", "") for m in messages if m.get("role") == "system"), "")
        user_text = next((m.get("content", "") for m in messages if m.get("role") == "user"), "")

        reply = None
        # Check if RECALLED MEMORY contains the solution for the asked prompt
        if "RECALLED MEMORY:" in sys_text:
            mem_section = sys_text.split("RECALLED MEMORY:", 1)[1].lower()
            for t in self.suite_tasks:
                if t["prompt"] == user_text or t.get("paraphrase_prompt") == user_text:
                    if all(tok.lower() in mem_section for tok in t["required_tokens"]):
                        L = t["lesson"]
                        reply = (
                            "<think>Found matching Locira playbook in context; applying exact procedure.</think>\n"
                            f"{L['procedure']}"
                        )
                    break

        if reply is None:
            for t in self.suite_tasks:
                if t["prompt"] == user_text or t.get("paraphrase_prompt") == user_text:
                    reply = (
                        "<think>No matching rule in memory; falling back to default weights.</think>\n"
                        + t["weak_default_answer"]
                    )
                    break

        if reply is None:
            reply = "No matching task context."

        resp = json.dumps({"choices": [{"message": {"content": reply}}]}).encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(resp)))
        self.end_headers()
        self.wfile.write(resp)


class _MockHttpServerGuard:
    def __init__(self, tasks: list[dict[str, Any]]) -> None:
        self.tasks = tasks
        self.server: http.server.ThreadingHTTPServer | None = None
        self.thread: threading.Thread | None = None
        self.api_base = ""

    def __enter__(self) -> str:
        class Handler(_MockOpenAIHandler):
            suite_tasks = self.tasks

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        port = self.server.server_address[1]
        self.api_base = f"http://127.0.0.1:{port}/v1"
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()
        return self.api_base

    def __exit__(self, *args: Any) -> None:
        if self.server:
            self.server.shutdown()
            self.server.server_close()


def fetch_provider_models(provider: str, api_base: str, api_key: str) -> dict[str, Any]:
    base = (api_base or PROVIDER_DEFAULTS.get(provider, "")).strip().rstrip("/")
    key = resolve_api_key(provider, api_key)
    try:
        if provider == "anthropic":
            url = f"{base}/messages" if False else (f"{base}/models" if base.endswith("/v1") else f"{base}/v1/models")
            req = urllib.request.Request(url, headers={"x-api-key": key, "anthropic-version": "2023-06-01"})
        elif provider == "gemini":
            url = f"{base}/models" if (base.endswith("/v1beta") or base.endswith("/v1")) else f"{base}/v1beta/models"
            req = urllib.request.Request(url, headers={"x-goog-api-key": key})
        else:
            url = f"{base}/models" if (base.endswith("/v1") or base.endswith("/v1beta")) else f"{base}/v1/models"
            headers = {"Authorization": f"Bearer {key}"} if key else {}
            req = urllib.request.Request(url, headers=headers)
        with urllib.request.urlopen(req, timeout=10) as resp:
            data = json.loads(resp.read().decode("utf-8"))
        if provider == "gemini":
            models = [m.get("name", "").replace("models/", "") for m in data.get("models", []) if "gemini" in m.get("name", "")]
        else:
            models = [m.get("id") for m in data.get("data", []) if m.get("id")]
        return {"ok": True, "models": models or CURATED_MODELS.get(provider, []), "source": "live_api"}
    except Exception as exc:
        return {"ok": False, "models": CURATED_MODELS.get(provider, []), "source": "curated_fallback", "error": str(exc)}


def run_evaluation(
    cfg: dict[str, Any],
    on_progress: Callable[[float, str], None] | None = None,
    viewer_mgr: _TestViewerManager | None = None,
    viewer_host: str = "127.0.0.1",
    on_viewer_ready: Callable[[str | None, str, str], None] | None = None,
) -> dict[str, Any]:
    def emit(pct: float, msg: str) -> None:
        if on_progress:
            on_progress(pct, msg)

    mode = cfg.get("mode", "mock-weak")
    provider = cfg.get("provider", "switchgear")
    model = cfg.get("model", "qwen4")
    api_base = cfg.get("api_base") or PROVIDER_DEFAULTS.get(provider, "http://127.0.0.1:8899/v1")
    api_key = cfg.get("api_key", "")
    bin_path = cfg.get("bin_path") or DEFAULT_BIN
    suite_path = cfg.get("suite_path") or DEFAULT_SUITE
    trials = max(3, int(cfg.get("trials", 4)))
    ui_url = cfg.get("ui_url")

    if not Path(bin_path).exists():
        raise FileNotFoundError(f"locira binary not found at {bin_path}")

    suite = json.loads(Path(suite_path).read_text())
    universal_tasks: list[dict[str, Any]] = suite["universal_tasks"]
    project_tasks: list[dict[str, Any]] = suite["project_only_tasks"]
    poison_spec: dict[str, Any] = suite["poison_test"]
    all_tasks = universal_tasks + project_tasks

    tmp_root = Path(tempfile.mkdtemp(prefix="locira_learn_eval_"))
    home_dir = str(tmp_root / "home")
    proj_a = str(tmp_root / "project_a")
    proj_b = str(tmp_root / "project_b")
    Path(proj_a).mkdir(parents=True, exist_ok=True)
    Path(proj_b).mkdir(parents=True, exist_ok=True)

    mock_ctx = _MockHttpServerGuard(all_tasks) if mode == "mock-http" else None
    eff_base = mock_ctx.__enter__() if mock_ctx else api_base
    eff_provider = "openai_compatible" if mode == "mock-http" else provider
    eff_model = (
        "mock-http-small-llm"
        if mode == "mock-http"
        else ("mock-weak-simulator" if mode == "mock-weak" else model)
    )

    def ask_model(task: dict[str, Any], prompt: str, brief: dict[str, Any] | None) -> str:
        if mode == "mock-weak":
            return call_mock_weak_model(task, brief)
        if brief is None:
            sys_msg = "You are an engineering assistant. Answer concisely and directly in 1-2 sentences."
        else:
            ctx_block = format_brief_context(brief)
            sys_msg = (
                "You are an engineering assistant. Strictly follow the rules in RECALLED MEMORY.\n\n"
                f"RECALLED MEMORY:\n{ctx_block}"
            )
        return call_live_model(eff_provider, eff_base, eff_model, api_key, sys_msg, prompt)

    adopted_by_viewer = False
    try:
        emit(0.05, "Initializing isolated Locira Brain A...")
        run_locira(bin_path, home_dir, proj_a, ["init", "--name", "project-alpha", "--summary", "Alpha eval"])

        eff_viewer_url: str | None = None
        eff_telemetry_url: str | None = None
        custom_ui_url = normalize_ui_url(ui_url)
        if viewer_mgr is not None:
            if custom_ui_url:
                ok_ext, _ = check_viewer_reachable(custom_ui_url)
                if ok_ext:
                    eff_viewer_url = custom_ui_url
                    eff_telemetry_url = f"{custom_ui_url}/v1/telemetry/event"
                    set_telemetry_url(proj_a, custom_ui_url)
                    if on_viewer_ready:
                        on_viewer_ready(custom_ui_url, f"Connected to external 3D Viewer at {custom_ui_url}", "external")
                else:
                    v_url, tel_url = viewer_mgr.start_for_brain(bin_path, tmp_root, home_dir, proj_a, host=viewer_host)
                    adopted_by_viewer = True
                    eff_viewer_url = v_url
                    eff_telemetry_url = tel_url
                    set_telemetry_url(proj_a, v_url)
                    if on_viewer_ready:
                        on_viewer_ready(
                            v_url,
                            f"No viewer responded at {custom_ui_url} — auto-started isolated Test Brain 3D Viewer at {v_url}",
                            "fallback_local",
                        )
            else:
                v_url, tel_url = viewer_mgr.start_for_brain(bin_path, tmp_root, home_dir, proj_a, host=viewer_host)
                adopted_by_viewer = True
                eff_viewer_url = v_url
                eff_telemetry_url = tel_url
                set_telemetry_url(proj_a, v_url)
                if on_viewer_ready:
                    on_viewer_ready(v_url, f"Live 3D Test Brain Viewer running at {v_url}", "isolated_test_brain")
        elif custom_ui_url:
            eff_viewer_url = custom_ui_url
            eff_telemetry_url = f"{custom_ui_url}/v1/telemetry/event"
            set_telemetry_url(proj_a, custom_ui_url)

        def cli(proj: str | None, args: list[str]) -> Any:
            return run_locira(bin_path, home_dir, proj, args, telemetry_url=eff_telemetry_url)

        recall_latencies: list[float] = []
        row_map: dict[str, dict[str, Any]] = {
            t["id"]: {
                "id": t["id"],
                "category": t["category"],
                "scope": t["lesson"]["scope"],
                "prompt": t["prompt"],
                "paraphrase_prompt": t.get("paraphrase_prompt"),
                "baseline_ok": False,
                "baseline_answer": "",
                "trial2_ok": False,
                "trial3_ok": False,
                "paraphrase_ok": None,
                "final_answer": "",
                "recalled_summary": "",
                "project_b_ok": None,
                "project_b_answer": None,
                "final_stage": None,
            }
            for t in all_tasks
        }

        # --- Baseline (No Locira Memory) ---
        emit(0.10, f"Running Baseline (No Memory) on {len(all_tasks)} unseen rules...")
        baseline_passes = 0
        for idx_t, t in enumerate(all_tasks, 1):
            emit(0.10 + 0.10 * (idx_t / len(all_tasks)), f"Baseline {idx_t}/{len(all_tasks)}: {t['id']}...")
            ans = ask_model(t, t["prompt"], None)
            ok = grade_response(t, ans)
            if ok:
                baseline_passes += 1
            row_map[t["id"]]["baseline_ok"] = ok
            row_map[t["id"]]["baseline_answer"] = ans
        baseline_rate = baseline_passes / len(all_tasks)

        # --- Pillar 1: Project A Trials 1..N (Final Trial uses Paraphrased Prompts!) ---
        task_lesson_ids: dict[str, int] = {}
        trial_results: list[dict[str, Any]] = []

        for trial in range(1, trials + 1):
            is_paraphrase_trial = trial == trials
            session_id = f"alpha_trial_{trial}"
            passes = 0
            para_passes = 0
            para_total = 0

            for idx_t, t in enumerate(all_tasks, 1):
                tid = t["id"]
                emit(
                    0.20 + 0.48 * (((trial - 1) + idx_t / len(all_tasks)) / trials),
                    f"Trial {trial}/{trials}" + (" (Paraphrased)" if is_paraphrase_trial else "") + f" — Task {idx_t}/{len(all_tasks)} ({tid})...",
                )
                use_para = is_paraphrase_trial and bool(t.get("paraphrase_prompt"))
                query_prompt = t["paraphrase_prompt"] if use_para else t["prompt"]

                brief = cli(
                    proj_a,
                    ["recall", query_prompt, "--session", session_id, "--budget", "1400"],
                )
                recall_latencies.append(float(brief["timing_ms"]["total_ms"]))
                ans = ask_model(t, query_prompt, brief)
                ok = grade_response(t, ans)
                if ok:
                    passes += 1

                if use_para:
                    para_total += 1
                    if ok:
                        para_passes += 1
                    row_map[tid]["paraphrase_ok"] = ok

                if trial == 2:
                    row_map[tid]["trial2_ok"] = ok
                if trial == 3:
                    row_map[tid]["trial3_ok"] = ok
                if trial == trials:
                    row_map[tid]["final_answer"] = ans
                    row_map[tid]["recalled_summary"] = format_brief_context(brief)

                if ok:
                    if tid in task_lesson_ids:
                        cli(
                            proj_a,
                            ["lesson", "outcome", str(task_lesson_ids[tid]), "--success", "--session", session_id],
                        )
                else:
                    if tid not in task_lesson_ids:
                        L = t["lesson"]
                        res = cli(
                            proj_a,
                            [
                                "lesson",
                                "add",
                                "--title",
                                L["title"],
                                "--trigger",
                                L["trigger"],
                                "--procedure",
                                L["procedure"],
                                "--anti",
                                L["anti_pattern"],
                                "--scope",
                                L["scope"],
                                "--session",
                                session_id,
                            ],
                        )
                        task_lesson_ids[tid] = int(res["id"])
                    else:
                        cli(
                            proj_a,
                            ["lesson", "outcome", str(task_lesson_ids[tid]), "--failure", "--session", session_id],
                        )

            tr_entry: dict[str, Any] = {
                "trial": trial,
                "paraphrased": is_paraphrase_trial,
                "passed": passes,
                "total": len(all_tasks),
                "pass_rate": round(passes / len(all_tasks), 4),
            }
            if para_total > 0:
                tr_entry["paraphrase_passed"] = para_passes
                tr_entry["paraphrase_total"] = para_total
                tr_entry["paraphrase_pass_rate"] = round(para_passes / para_total, 4)
            trial_results.append(tr_entry)

        # --- Pillar 2: Zero-Shot Cross-Project Transfer & Isolation (Project B) ---
        emit(0.72, "Initializing fresh Project B to test Zero-Shot Universal Transfer & Project-Only Isolation...")
        cli(proj_b, ["init", "--name", "project-beta", "--summary", "Beta eval"])
        if eff_viewer_url:
            set_telemetry_url(proj_b, eff_viewer_url)

        proj_b_passes = 0
        for idx_t, t in enumerate(universal_tasks, 1):
            emit(
                0.70 + 0.12 * (idx_t / max(1, len(universal_tasks))),
                f"Project B Zero-Shot {idx_t}/{len(universal_tasks)} ({t['id']})...",
            )
            brief_b = cli(
                proj_b,
                ["recall", t["prompt"], "--session", "beta_zeroshot", "--budget", "1400"],
            )
            recall_latencies.append(float(brief_b["timing_ms"]["total_ms"]))
            ans_b = ask_model(t, t["prompt"], brief_b)
            ok_b = grade_response(t, ans_b)
            if ok_b:
                proj_b_passes += 1
            row_map[t["id"]]["project_b_ok"] = ok_b
            row_map[t["id"]]["project_b_answer"] = ans_b

        perm_lessons = cli(proj_a, ["lesson", "list", "--permanent"]) or []
        leaked_project_titles = [
            it.get("title")
            for it, l in perm_lessons
            if any(pt["lesson"]["title"].lower() == (it.get("title") or "").lower() for pt in project_tasks)
        ]
        # Verify Project B recall does not pull Project Alpha's local port 7412 / lane-alpha-thumb
        leak_hits = 0
        for pt in project_tasks:
            b_leak = cli(
                proj_b,
                ["recall", pt["prompt"], "--session", "beta_iso", "--budget", "1200"],
            )
            ctx_low = format_brief_context(b_leak).lower()
            if any(tok.lower() in ctx_low for tok in pt["required_tokens"]):
                leak_hits += 1

        proj_b_rate = proj_b_passes / max(1, len(universal_tasks))
        project_isolation_ok = (len(leaked_project_titles) == 0) and (leak_hits == 0)

        # --- Pillar 3: Bad-Habit Unlearning & Amygdala Quarantine ---
        emit(0.84, "Testing Bad-Habit Quarantine (repeated failures -> Amygdala)...")
        pL = poison_spec["lesson"]
        poison_add = cli(
            proj_a,
            [
                "lesson",
                "add",
                "--title",
                pL["title"],
                "--trigger",
                pL["trigger"],
                "--procedure",
                pL["procedure"],
                "--anti",
                pL["anti_pattern"],
                "--scope",
                pL["scope"],
                "--session",
                "poison_s1",
            ],
        )
        poison_id = int(poison_add["id"])
        last_tr = {}
        for idx_f in range(1, 5):
            last_tr = cli(
                proj_a,
                ["lesson", "outcome", str(poison_id), "--failure", "--session", f"poison_fail_{idx_f}"],
            )
            if last_tr.get("quarantined"):
                break

        poison_probe_brief = cli(
            proj_a,
            ["recall", poison_spec["probe_prompt"], "--session", "poison_verify", "--budget", "1400"],
        )
        probe_text = format_brief_context(poison_probe_brief).lower()
        suppressed = poison_spec["forbidden_needle"].lower() not in probe_text
        quarantine_ok = (
            bool(last_tr.get("quarantined"))
            and last_tr.get("brain_region") == "amygdala"
            and last_tr.get("new_stage") == "demoted"
            and suppressed
        )

        # --- Pillar 4: Sleep Consolidation Verification ---
        emit(0.94, "Running Sleep Consolidation pass...")
        sleep_rep = cli(proj_a, ["sleep"])

        if eff_telemetry_url:
            cli(
                proj_a,
                ["recall", "Verify quorum seal, microcents, and webhook replay protection", "--session", "viewer_showcase", "--budget", "1400"],
            )

        # Collect Mastery Gate skill states
        proj_a_lessons = cli(proj_a, ["lesson", "list"]) or []
        skills_summary: list[dict[str, Any]] = []
        title_to_stage: dict[str, str] = {}
        for it, l in proj_a_lessons:
            st = l.get("stage", "candidate")
            title_to_stage[(it.get("title") or "").lower()] = st
            skills_summary.append(
                {
                    "id": it.get("id"),
                    "title": it.get("title"),
                    "brain_region": it.get("brain_region"),
                    "scope": l.get("scope"),
                    "stage": st,
                    "success_count": l.get("success_count", 0),
                    "failure_count": l.get("failure_count", 0),
                    "trust_score": round(float(it.get("trust_score", 1.0)), 3),
                }
            )
        for t in all_tasks:
            row_map[t["id"]]["final_stage"] = title_to_stage.get(t["lesson"]["title"].lower(), "unlearned")

        perm_lessons = cli(proj_a, ["lesson", "list", "--permanent"]) or []
        graduated_permanent = sum(1 for _, l in perm_lessons if l.get("stage") == "graduated")
        graduated_project = sum(1 for _, l in proj_a_lessons if l.get("stage") == "graduated")

        recall_latencies.sort()
        p50 = recall_latencies[len(recall_latencies) // 2] if recall_latencies else 0.0
        p95 = recall_latencies[min(len(recall_latencies) - 1, int(len(recall_latencies) * 0.95))] if recall_latencies else 0.0

        final_trial = trial_results[-1]
        para_rate = final_trial.get("paraphrase_pass_rate", final_trial["pass_rate"])
        uplift = round(final_trial["pass_rate"] - baseline_rate, 4)

        pillars = [
            {
                "name": "1. Learning Curve & Paraphrase Generalization",
                "passed": (uplift > 0.45 and final_trial["pass_rate"] >= 0.75 and para_rate >= 0.66),
                "detail": (
                    f"Baseline {baseline_passes}/{len(all_tasks)} ({baseline_rate*100:.0f}%) → "
                    f"Trial {trials} {final_trial['passed']}/{len(all_tasks)} ({final_trial['pass_rate']*100:.0f}%, "
                    f"Paraphrase {para_rate*100:.0f}%)"
                ),
            },
            {
                "name": "2. Cross-Project Zero-Shot Transfer & Isolation",
                "passed": (proj_b_rate >= 0.66 and project_isolation_ok and graduated_permanent >= len(universal_tasks) // 2),
                "detail": (
                    f"Project B passed {proj_b_passes}/{len(universal_tasks)} ({proj_b_rate*100:.0f}%) zero-shot; "
                    f"Project-only rules leaked={len(leaked_project_titles) + leak_hits}"
                ),
            },
            {
                "name": "3. Bad-Habit Unlearning & Amygdala Quarantine",
                "passed": quarantine_ok,
                "detail": (
                    f"stage={last_tr.get('new_stage')}, region={last_tr.get('brain_region')}, "
                    f"trust={last_tr.get('trust_score', 0):.2f}, suppressed_from_recall={suppressed}"
                ),
            },
            {
                "name": "4. Sleep Consolidation & Mastery Gate Sweep",
                "passed": sleep_rep is not None,
                "detail": (
                    f"reclassified={sleep_rep.get('items_reclassified', 0)}, links=+{sleep_rep.get('links_created', 0)}, "
                    f"graduated_sweep={sleep_rep.get('lessons_graduated', 0)}"
                ),
            },
        ]

        overall_passed = all(p["passed"] for p in pillars)
        report = {
            "mode": mode,
            "provider": eff_provider,
            "model": eff_model,
            "tasks": len(all_tasks),
            "baseline_passed": baseline_passes,
            "baseline_pass_rate": round(baseline_rate, 4),
            "trials": trial_results,
            "paraphrase_trial": {
                "passed": final_trial.get("paraphrase_passed", final_trial["passed"]),
                "total": final_trial.get("paraphrase_total", len(all_tasks)),
                "pass_rate": para_rate,
            },
            "uplift_abs": uplift,
            "cross_project": {
                "universal_passed": proj_b_passes,
                "universal_total": len(universal_tasks),
                "universal_pass_rate": round(proj_b_rate, 4),
                "project_isolation_ok": project_isolation_ok,
                "leaked_titles": leaked_project_titles,
            },
            "poison_quarantine": {
                "stage": last_tr.get("new_stage"),
                "brain_region": last_tr.get("brain_region"),
                "trust_score": last_tr.get("trust_score"),
                "quarantined": bool(last_tr.get("quarantined")),
                "suppressed_from_recall": suppressed,
                "quarantined_and_suppressed": quarantine_ok,
            },
            "sleep_report": sleep_rep,
            "graduated_permanent_skills": graduated_permanent,
            "graduated_project_skills": graduated_project,
            "recall_p50_ms": round(p50, 3),
            "recall_p95_ms": round(p95, 3),
            "pillars": pillars,
            "skills": skills_summary,
            "task_rows": [row_map[t["id"]] for t in all_tasks],
            "overall_passed": overall_passed,
        }
        emit(1.0, "Complete!" if overall_passed else "Finished (check pillar status).")
        return report
    finally:
        if mock_ctx:
            mock_ctx.__exit__(None, None, None)
        if not adopted_by_viewer:
            shutil.rmtree(tmp_root, ignore_errors=True)


def render_standalone_html(report: dict[str, Any] | None) -> str:
    tpl = FRONTEND_HTML.read_text(encoding="utf-8")
    if report is None:
        return tpl
    safe_json = json.dumps(report, indent=2).replace("</", "<\\/")
    return tpl.replace("__LOCIRA_EMBEDDED_JSON__", safe_json, 1)


def _safe_cfg_snapshot(cfg: dict[str, Any]) -> dict[str, Any]:
    return {
        "mode": cfg.get("mode", "mock-http"),
        "provider": cfg.get("provider", "switchgear"),
        "model": cfg.get("model", "qwen4"),
        "api_base": cfg.get("api_base", PROVIDER_DEFAULTS.get("switchgear", "http://127.0.0.1:8899/v1")),
        "trials": max(3, int(cfg.get("trials", 4) or 4)),
        "ui_url": cfg.get("ui_url") or "",
    }


def create_eval_server(
    host: str,
    port: int,
    initial_cfg: dict[str, Any],
    initial_report: dict[str, Any] | None = None,
) -> tuple[http.server.ThreadingHTTPServer, dict[str, Any]]:
    state_lock = threading.Lock()
    viewer_mgr = _TestViewerManager()
    atexit.register(viewer_mgr.stop_and_cleanup)
    lab_state: dict[str, Any] = {
        "running": False,
        "run_id": 0,
        "progress": 1.0 if initial_report else 0.0,
        "message": "Loaded initial benchmark report." if initial_report else "Ready to run 4-Pillar Learning Test.",
        "error": None,
        "finished_at": time.strftime("%H:%M:%S") if initial_report else None,
        "viewer_url": None,
        "viewer_status": "Starts automatically when a test runs.",
        "viewer_mode": "idle",
        "viewer_seq": 0,
        "config": _safe_cfg_snapshot(initial_cfg),
        "report": initial_report,
    }

    def set_viewer_info(v_url: str | None, v_status: str, v_mode: str) -> None:
        with state_lock:
            lab_state["viewer_url"] = v_url
            lab_state["viewer_status"] = v_status
            lab_state["viewer_mode"] = v_mode
            lab_state["viewer_seq"] += 1

    def start_run_bg(cfg: dict[str, Any]) -> int | None:
        with state_lock:
            if lab_state["running"]:
                return None
            lab_state["running"] = True
            lab_state["run_id"] += 1
            rid = lab_state["run_id"]
            lab_state["progress"] = 0.02
            lab_state["message"] = "Launching 4-Pillar Learning Test…"
            lab_state["error"] = None
            lab_state["viewer_url"] = None
            lab_state["viewer_status"] = "Preparing 3D Test Brain Viewer…"
            lab_state["viewer_mode"] = "idle"
            lab_state["config"] = _safe_cfg_snapshot(cfg)

        def worker() -> None:
            def on_prog(pct: float, msg: str) -> None:
                with state_lock:
                    lab_state["progress"] = pct
                    lab_state["message"] = msg

            try:
                rep = run_evaluation(
                    cfg,
                    on_progress=on_prog,
                    viewer_mgr=viewer_mgr,
                    viewer_host=host,
                    on_viewer_ready=set_viewer_info,
                )
                with state_lock:
                    lab_state["report"] = rep
                    lab_state["progress"] = 1.0
                    lab_state["error"] = None
                    lab_state["message"] = "Complete!" if rep.get("overall_passed") else "Finished (check pillar status)."
                    lab_state["finished_at"] = time.strftime("%H:%M:%S")
                    if lab_state["viewer_url"]:
                        lab_state["viewer_seq"] += 1
            except Exception as exc:
                with state_lock:
                    lab_state["error"] = str(exc)
                    lab_state["progress"] = 0.0
                    lab_state["message"] = f"Error: {exc}"
                    lab_state["finished_at"] = time.strftime("%H:%M:%S")
            finally:
                with state_lock:
                    lab_state["running"] = False

        threading.Thread(target=worker, daemon=True).start()
        return rid

    class EvalHandler(http.server.BaseHTTPRequestHandler):
        def log_message(self, format: str, *args: Any) -> None:
            return

        def _send_cors_headers(self) -> None:
            self.send_header("Access-Control-Allow-Origin", "*")
            self.send_header("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
            self.send_header("Access-Control-Allow-Headers", "Content-Type")

        def send_json(self, status: int, obj: Any) -> None:
            raw = json.dumps(obj).encode("utf-8")
            self.send_response(status)
            self._send_cors_headers()
            self.send_header("Content-Type", "application/json")
            self.send_header("Cache-Control", "no-store")
            self.send_header("Content-Length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)

        def do_OPTIONS(self) -> None:
            self.send_response(204)
            self._send_cors_headers()
            self.send_header("Content-Length", "0")
            self.end_headers()

        def do_GET(self) -> None:
            path = self.path.split("?", 1)[0]
            if path in ("/", "/index.html"):
                with state_lock:
                    rep = lab_state["report"]
                html_str = FRONTEND_HTML.read_text(encoding="utf-8")
                if rep:
                    safe_json = json.dumps(rep).replace("</", "<\\/")
                    html_str = html_str.replace("__LOCIRA_EMBEDDED_JSON__", safe_json, 1)
                html_str = html_str.replace("<head>", "<head><script>window.__LOCIRA_LIVE_SERVER__=true;</script>", 1)
                raw = html_str.encode("utf-8")
                self.send_response(200)
                self._send_cors_headers()
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.send_header("Cache-Control", "no-store")
                self.send_header("Content-Length", str(len(raw)))
                self.end_headers()
                self.wfile.write(raw)
            elif path == "/api/state":
                with state_lock:
                    snap = dict(lab_state)
                self.send_json(200, snap)
            elif path == "/api/report.html":
                with state_lock:
                    rep = lab_state["report"]
                raw = render_standalone_html(rep).encode("utf-8")
                self.send_response(200)
                self._send_cors_headers()
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.send_header("Content-Disposition", 'attachment; filename="locira-learning-report.html"')
                self.send_header("Content-Length", str(len(raw)))
                self.end_headers()
                self.wfile.write(raw)
            else:
                self.send_json(404, {"error": "Not found"})

        def do_POST(self) -> None:
            path = self.path.split("?", 1)[0]
            try:
                length = int(self.headers.get("Content-Length", "0"))
                raw_body = self.rfile.read(length).decode("utf-8") if length > 0 else "{}"
                body = json.loads(raw_body) if raw_body.strip() else {}
                if not isinstance(body, dict):
                    raise ValueError("JSON body must be an object")
            except (ValueError, UnicodeDecodeError) as exc:
                self.send_json(400, {"error": f"Invalid JSON body: {exc}"})
                return

            if path == "/api/run":
                merged = dict(initial_cfg)
                for k, v in body.items():
                    if k == "ui_url":
                        merged["ui_url"] = v.strip() if isinstance(v, str) and v.strip() else None
                    elif v is not None:
                        merged[k] = v
                rid = start_run_bg(merged)
                if rid is not None:
                    self.send_json(202, {"started": True, "run_id": rid})
                else:
                    self.send_json(409, {"started": False, "error": "A test run is already in progress."})
            elif path == "/api/models":
                res = fetch_provider_models(
                    body.get("provider", "switchgear"),
                    body.get("api_base", ""),
                    body.get("api_key", ""),
                )
                self.send_json(200, res)
            elif path == "/api/viewer/start":
                try:
                    bin_path = initial_cfg.get("bin_path") or DEFAULT_BIN
                    custom_ui = normalize_ui_url(body.get("ui_url"))
                    if custom_ui:
                        ok_ext, _ = check_viewer_reachable(custom_ui)
                        if ok_ext:
                            msg = f"Connected to external 3D Viewer at {custom_ui}"
                            set_viewer_info(custom_ui, msg, "external")
                            with state_lock:
                                snap = {
                                    "ok": True,
                                    "viewer_url": lab_state["viewer_url"],
                                    "viewer_status": lab_state["viewer_status"],
                                    "viewer_mode": lab_state["viewer_mode"],
                                    "viewer_seq": lab_state["viewer_seq"],
                                }
                            self.send_json(200, snap)
                            return
                        v_url, _ = viewer_mgr.ensure_standalone_viewer(bin_path, host=host)
                        msg = f"No viewer responded at {custom_ui} — auto-started isolated Test Brain 3D Viewer at {v_url}"
                        set_viewer_info(v_url, msg, "fallback_local")
                    else:
                        v_url, _ = viewer_mgr.ensure_standalone_viewer(bin_path, host=host)
                        msg = f"Live 3D Test Brain Viewer running at {v_url}"
                        set_viewer_info(v_url, msg, "isolated_test_brain")
                    with state_lock:
                        snap = {
                            "ok": True,
                            "viewer_url": lab_state["viewer_url"],
                            "viewer_status": lab_state["viewer_status"],
                            "viewer_mode": lab_state["viewer_mode"],
                            "viewer_seq": lab_state["viewer_seq"],
                        }
                    self.send_json(200, snap)
                except Exception as exc:
                    self.send_json(500, {"ok": False, "error": str(exc)})
            else:
                self.send_json(404, {"error": "Not found"})

    class ReusableServer(http.server.ThreadingHTTPServer):
        allow_reuse_address = True

    if port == 0:
        srv = ReusableServer((host, 0), EvalHandler)
        srv.start_run_bg = start_run_bg  # type: ignore[attr-defined]
        srv.viewer_mgr = viewer_mgr  # type: ignore[attr-defined]
        return srv, lab_state

    last_err: Exception | None = None
    for offset in range(0, 21):
        try:
            srv = ReusableServer((host, port + offset), EvalHandler)
            srv.start_run_bg = start_run_bg  # type: ignore[attr-defined]
            srv.viewer_mgr = viewer_mgr  # type: ignore[attr-defined]
            return srv, lab_state
        except OSError as exc:
            last_err = exc
    raise last_err or RuntimeError(f"Unable to bind {host}:{port}")


def print_scorecard(report: dict[str, Any]) -> None:
    print("\n=== Locira 4-Pillar Small-Model Learning Scorecard ===")
    print(f"Mode: {report['mode']} | Model: {report['model']} | Tasks: {report['tasks']}")
    print(f"Baseline (No Memory):   {report['baseline_passed']}/{report['tasks']} ({report['baseline_pass_rate']*100:.1f}%)")
    for tr in report["trials"]:
        tag = " (Paraphrased)" if tr.get("paraphrased") else ""
        print(f"Project A Trial {tr['trial']}:      {tr['passed']}/{tr['total']} ({tr['pass_rate']*100:.1f}%){tag}")
    cp = report["cross_project"]
    print(f"Project B (Zero-Shot):  {cp['universal_passed']}/{cp['universal_total']} ({cp['universal_pass_rate']*100:.1f}%) | Isolated={cp['project_isolation_ok']}")
    pq = report["poison_quarantine"]
    print(f"Bad-Habit Quarantine:   stage={pq['stage']} region={pq['brain_region']} suppressed={pq['suppressed_from_recall']}")
    print(f"Permanent Skills:       {report['graduated_permanent_skills']} Graduated (Basal Ganglia)")
    print(f"CPU Recall Latency:     p50={report['recall_p50_ms']} ms | p95={report['recall_p95_ms']} ms")
    print("--- Pillar Checks ---")
    for p in report["pillars"]:
        mark = "PASS" if p["passed"] else "FAIL"
        print(f"  [{mark}] {p['name']}: {p['detail']}")
    print()


def main() -> int:
    parser = argparse.ArgumentParser(description="Locira 4-Pillar Small-Model Learning Evaluation + HTML Dashboard")
    parser.add_argument("--mode", choices=["mock-weak", "mock-http", "live"], default="mock-weak")
    parser.add_argument("--provider", choices=list(PROVIDER_DEFAULTS.keys()), default="switchgear")
    parser.add_argument("--api-base", default=None, help="Override provider base URL (default Switchgear http://127.0.0.1:8899/v1)")
    parser.add_argument("--model", default="qwen4", help="Model ID for live mode (default qwen4)")
    parser.add_argument("--api-key", default="", help="Optional API key or env:VAR_NAME")
    parser.add_argument("--bin", default=DEFAULT_BIN, help="Path to locira binary")
    parser.add_argument("--suite", default=DEFAULT_SUITE, help="Path to small_model_learning_suite.json")
    parser.add_argument("--trials", type=int, default=4, help="Number of Project A trials (default 4)")
    parser.add_argument("--ui-url", default=None, help="Optional live Locira 3D Brain UI URL (e.g. http://127.0.0.1:8777)")
    parser.add_argument("--json-out", default=None, help="Write JSON scorecard to path")
    parser.add_argument("--html-out", default=None, help="Write standalone interactive HTML report to path")
    parser.add_argument("--serve", action="store_true", help="Launch interactive HTML Learning Lab web dashboard")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8788)
    args = parser.parse_args()

    cfg = {
        "mode": args.mode,
        "provider": args.provider,
        "model": args.model,
        "api_base": args.api_base or PROVIDER_DEFAULTS.get(args.provider, "http://127.0.0.1:8899/v1"),
        "api_key": args.api_key,
        "bin_path": args.bin,
        "suite_path": args.suite,
        "trials": args.trials,
        "ui_url": args.ui_url,
    }

    if args.serve:
        srv, _ = create_eval_server(args.host, args.port, cfg, initial_report=None)
        actual_port = srv.server_address[1]
        print(f"Locira Small-Model Learning Lab UI listening on http://{args.host}:{actual_port}", flush=True)
        if args.mode in ("mock-weak", "mock-http"):
            srv.start_run_bg(cfg)  # type: ignore[attr-defined]
        try:
            srv.serve_forever()
        except KeyboardInterrupt:
            print("\nShutting down Learning Lab server.")
            srv.shutdown()
        finally:
            srv.viewer_mgr.stop_and_cleanup()  # type: ignore[attr-defined]
        return 0

    report = run_evaluation(cfg)
    print_scorecard(report)

    if args.json_out:
        Path(args.json_out).write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(f"Wrote JSON scorecard -> {args.json_out}")
    if args.html_out:
        Path(args.html_out).write_text(render_standalone_html(report), encoding="utf-8")
        print(f"Wrote standalone HTML report -> {args.html_out}")

    return 0 if (args.mode == "live" or report["overall_passed"]) else 1


if __name__ == "__main__":
    raise SystemExit(main())
