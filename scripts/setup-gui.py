#!/usr/bin/env python3
"""
Locira Interactive Web Setup & Install GUI Backend.

Serves scripts/setup_gui.html and provides local APIs for:
  1. Selecting & installing Locira MCP + SessionStart hooks across 10 AI agents
  2. Configuring Sleep & Learning Models (Switchgear, Ollama/vLLM, OpenAI, Anthropic, Gemini, OpenRouter, CPU)
  3. Configuring Ferro-inspired Attention Layer ("Pokes") & Autonomous Executor adapters + Dry-Run Test
  4. Managing Always-On Autostart, 3D Brain UI, Learning Lab, Ferro Import, and Health Doctor
"""
from __future__ import annotations

import argparse
import http.server
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
import webbrowser
from pathlib import Path
from typing import Any

try:
    import tomllib  # Python 3.11+
except ImportError:  # pragma: no cover
    tomllib = None  # type: ignore

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_DIR = SCRIPT_DIR.parent
SETUP_HTML = SCRIPT_DIR / "setup_gui.html"
TESTS_DIR = REPO_DIR / "tests"
if TESTS_DIR.is_dir() and str(TESTS_DIR) not in sys.path:
    sys.path.insert(0, str(TESTS_DIR))

try:
    import eval_small_model_learning as eval_mod  # type: ignore  # noqa: E402
except ImportError:
    class _FallbackEvalMod:
        PROVIDER_DEFAULTS = {
            "switchgear": "http://127.0.0.1:8899/v1",
            "openai_compatible": "http://127.0.0.1:11434/v1",
            "openai": "https://api.openai.com/v1",
            "anthropic": "https://api.anthropic.com",
            "gemini": "https://generativelanguage.googleapis.com",
            "openrouter": "https://openrouter.ai/api/v1",
        }

        @staticmethod
        def fetch_provider_models(provider: str, api_base: str = "", api_key: str = "") -> dict[str, Any]:
            base = (api_base or _FallbackEvalMod.PROVIDER_DEFAULTS.get(provider, "")).strip().rstrip("/")
            if not base:
                return {"ok": False, "models": [], "error": "No API base configured"}
            url = f"{base}/models" if (base.endswith("/v1") or base.endswith("/v1beta")) else f"{base}/v1/models"
            headers = {"Authorization": f"Bearer {api_key}"} if api_key else {}
            try:
                req = urllib.request.Request(url, headers=headers)
                with urllib.request.urlopen(req, timeout=10) as resp:
                    data = json.loads(resp.read().decode("utf-8"))
                models = [m.get("id", "") for m in (data.get("data") or []) if m.get("id")]
                return {"ok": True, "models": models, "source": "live"}
            except Exception as exc:
                return {"ok": False, "models": [], "error": str(exc)}

        @staticmethod
        def call_live_model(provider: str, api_base: str, model: str, api_key: str, sys_p: str, usr_p: str) -> str:
            base = (api_base or _FallbackEvalMod.PROVIDER_DEFAULTS.get(provider, "")).strip().rstrip("/")
            url = f"{base}/chat/completions" if base.endswith("/v1") else f"{base}/v1/chat/completions"
            headers = {"Content-Type": "application/json"}
            if api_key:
                headers["Authorization"] = f"Bearer {api_key}"
            payload = {"model": model, "max_tokens": 120, "messages": [{"role": "system", "content": sys_p}, {"role": "user", "content": usr_p}]}
            req = urllib.request.Request(url, data=json.dumps(payload).encode("utf-8"), headers=headers, method="POST")
            with urllib.request.urlopen(req, timeout=20) as resp:
                data = json.loads(resp.read().decode("utf-8"))
            return str(data["choices"][0]["message"].get("content") or "")

    eval_mod = _FallbackEvalMod()


def _load_install_agents_module() -> Any:
    spec = importlib.util.spec_from_file_location("locira_install_agents", SCRIPT_DIR / "install-agents.py")
    if spec is None or spec.loader is None:
        raise RuntimeError("Unable to load scripts/install-agents.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


install_agents = _load_install_agents_module()


def resolve_bin_path(explicit: str | None = None) -> str:
    if explicit and Path(explicit).exists():
        return explicit
    release_bin = REPO_DIR / "target" / "release" / "locira"
    if release_bin.exists():
        return str(release_bin)
    local_bin = Path.home() / ".local" / "bin" / "locira"
    if local_bin.exists():
        return str(local_bin)
    found = shutil.which("locira")
    return found or str(release_bin)


def _toml_scalar(val: Any) -> str:
    if isinstance(val, bool):
        return "true" if val else "false"
    if isinstance(val, int):
        return str(val)
    if isinstance(val, float):
        return repr(val)
    if isinstance(val, list):
        return "[" + ", ".join(_toml_scalar(x) for x in val) + "]"
    return json.dumps(str(val))


def dump_toml(data: dict[str, Any]) -> str:
    """Serialize nested TOML dict (scalars first at each level, then dotted [tables])."""
    lines: list[str] = []

    def emit_table(prefix: list[str], tbl: dict[str, Any]) -> None:
        scalars = [(k, v) for k, v in tbl.items() if not isinstance(v, dict)]
        subtables = [(k, v) for k, v in tbl.items() if isinstance(v, dict)]
        if prefix and (scalars or not subtables):
            lines.append(f"[{'.'.join(prefix)}]")
        for k, v in scalars:
            lines.append(f"{k} = {_toml_scalar(v)}")
        if prefix and scalars:
            lines.append("")
        for k, v in subtables:
            emit_table(prefix + [k], v)

    emit_table([], data)
    return "\n".join(lines).rstrip() + "\n"


def load_config_toml(locira_home: Path) -> dict[str, Any]:
    cfg_path = locira_home / "config.toml"
    if not cfg_path.exists() or not tomllib:
        return {}
    try:
        return tomllib.loads(cfg_path.read_text(encoding="utf-8"))
    except Exception:
        return {}


def save_config_toml(locira_home: Path, cfg: dict[str, Any]) -> None:
    locira_home.mkdir(parents=True, exist_ok=True)
    cfg_path = locira_home / "config.toml"
    tmp_path = cfg_path.with_name("config.toml.tmp")
    tmp_path.write_text(dump_toml(cfg), encoding="utf-8")
    tmp_path.replace(cfg_path)


def mask_api_key(raw: str, provider: str) -> tuple[bool, str]:
    s = (raw or "").strip()
    if s.startswith("env:"):
        var = s[4:].strip()
        is_set = bool(var and os.environ.get(var, "").strip())
        return is_set, s
    if s:
        if len(s) > 8:
            return True, f"{s[:4]}…{s[-4:]}"
        return True, "••••"
    env_map = {
        "openai": ["OPENAI_API_KEY"],
        "anthropic": ["ANTHROPIC_API_KEY"],
        "gemini": ["GEMINI_API_KEY", "GOOGLE_API_KEY"],
        "openrouter": ["OPENROUTER_API_KEY"],
    }
    for var in env_map.get(provider, []):
        if os.environ.get(var, "").strip():
            return True, f"env:{var} (detected)"
    return False, ""


def pid_alive(pid: Any) -> bool:
    try:
        p = int(pid)
        if p <= 0:
            return False
        os.kill(p, 0)
        return True
    except Exception:
        return False


def check_autostart_enabled(home: Path) -> dict[str, Any]:
    systemd_unit = home / ".config" / "systemd" / "user" / "locira-ui.service"
    desktop_file = home / ".config" / "autostart" / "locira-ui.desktop"
    unit_exists = systemd_unit.exists()
    desktop_exists = desktop_file.exists()
    systemctl = shutil.which("systemctl")
    sysd_enabled = False
    if unit_exists and systemctl:
        proc = subprocess.run([systemctl, "--user", "is-enabled", "locira-ui.service"], capture_output=True, text=True)
        sysd_enabled = proc.returncode == 0
    return {
        "enabled": bool(sysd_enabled or desktop_exists),
        "systemd_unit": str(systemd_unit) if unit_exists else None,
        "desktop_file": str(desktop_file) if desktop_exists else None,
    }


def read_ui_runtime(locira_home: Path) -> dict[str, Any]:
    rt_path = locira_home / "ui-runtime.json"
    if not rt_path.exists():
        return {"running": False, "url": None, "pid": None}
    try:
        data = json.loads(rt_path.read_text(encoding="utf-8"))
        alive = pid_alive(data.get("pid"))
        return {
            "running": alive,
            "url": data.get("url") if alive else None,
            "pid": data.get("pid") if alive else None,
        }
    except Exception:
        return {"running": False, "url": None, "pid": None}


def read_lab_runtime(locira_home: Path) -> dict[str, Any]:
    pid_path = locira_home / "lab.pid"
    if not pid_path.exists():
        return {"running": False, "url": None, "pid": None}
    try:
        pid = int(pid_path.read_text(encoding="utf-8").strip())
        if not pid_alive(pid):
            return {"running": False, "url": None, "pid": None}
        log_path = locira_home / "learning-lab.log"
        url = "http://127.0.0.1:8788"
        if log_path.exists():
            for ln in log_path.read_text(encoding="utf-8", errors="replace").splitlines():
                if "listening on http://" in ln:
                    idx = ln.find("http://")
                    if idx >= 0:
                        url = ln[idx:].strip()
                        break
        return {"running": True, "url": url, "pid": pid}
    except Exception:
        return {"running": False, "url": None, "pid": None}


def read_vr_https_runtime(locira_home: Path) -> dict[str, Any]:
    prereqs_ok = bool(shutil.which("caddy") and shutil.which("openssl"))
    pid_path = locira_home / "vr-https.pid"
    if not pid_path.exists():
        return {"running": False, "url": None, "pid": None, "prereqs_ok": prereqs_ok}
    try:
        pid = int(pid_path.read_text(encoding="utf-8").strip())
        if not pid_alive(pid):
            return {"running": False, "url": None, "pid": None, "prereqs_ok": prereqs_ok}
        ip_path = locira_home / "vr-ip.txt"
        ip = ip_path.read_text(encoding="utf-8").strip() if ip_path.exists() else "127.0.0.1"
        port = 8778
        caddy_path = locira_home / "vr-caddyfile"
        if caddy_path.exists():
            for ln in caddy_path.read_text(encoding="utf-8", errors="replace").splitlines():
                s = ln.strip()
                if s.startswith("https://:"):
                    raw_port = s[len("https://:") :].split()[0].rstrip("{")
                    if raw_port.isdigit():
                        port = int(raw_port)
                        break
        return {
            "running": True,
            "url": f"https://{ip or '127.0.0.1'}:{port}",
            "pid": pid,
            "prereqs_ok": prereqs_ok,
        }
    except Exception:
        return {"running": False, "url": None, "pid": None, "prereqs_ok": prereqs_ok}


def forward_settings_to_ui(locira_home: Path, patch: dict[str, Any]) -> None:
    rt = read_ui_runtime(locira_home)
    if not rt.get("running") or not rt.get("url"):
        return
    try:
        req = urllib.request.Request(
            f"{str(rt['url']).rstrip('/')}/v1/settings",
            data=json.dumps(patch).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        urllib.request.urlopen(req, timeout=2.0).close()
    except Exception:
        pass


def build_status(home: Path, locira_home: Path, bin_path: str) -> dict[str, Any]:
    catalog = install_agents.agent_catalog(home)
    agents_out = []
    for ag in catalog:
        aid = ag["id"]
        exec_bin = install_agents.HEADLESS_EXECUTOR_BINS.get(aid)
        agents_out.append(
            {
                "id": aid,
                "name": ag["name"],
                "config": str(ag["config"]),
                "detected": install_agents.is_agent_detected(ag),
                "installed": install_agents.is_locira_installed(ag),
                "supports_hook": aid in install_agents.HOOK_SUPPORTED_AGENTS,
                "hook_installed": install_agents.is_hook_installed(aid, home) if aid in install_agents.HOOK_SUPPORTED_AGENTS else False,
                "supports_headless": exec_bin is not None,
                "cli_found": bool(exec_bin and shutil.which(exec_bin)),
            }
        )

    cfg = load_config_toml(locira_home)
    sleep = cfg.get("sleep", {}) if isinstance(cfg.get("sleep"), dict) else {}
    att = cfg.get("attention", {}) if isinstance(cfg.get("attention"), dict) else {}
    qh = att.get("quiet_hours", {}) if isinstance(att.get("quiet_hours"), dict) else {}
    cur = cfg.get("curiosity", {}) if isinstance(cfg.get("curiosity"), dict) else {}

    s_prov = sleep.get("provider", "cpu_default")
    s_model = sleep.get("model", "cpu_default")
    s_base = sleep.get("api_base") or eval_mod.PROVIDER_DEFAULTS.get(s_prov, "")
    key_set, key_hint = mask_api_key(str(sleep.get("api_key") or ""), s_prov)

    ferro_db = home / ".ferro" / "memory.db"
    models_dir_env = os.environ.get("LOCIRA_MODELS_DIR", "").strip()
    models_dir = Path(models_dir_env) if models_dir_env else (locira_home / "models")
    manifest_path = models_dir / "manifest.json"
    onnx_disabled = os.environ.get("LOCIRA_NO_ONNX", "").strip().lower() in ("1", "true", "yes")
    onnx_ready = 0
    if manifest_path.exists():
        try:
            mdata = json.loads(manifest_path.read_text(encoding="utf-8"))
            entries = mdata.get("models") if isinstance(mdata, dict) else []
            if isinstance(entries, list):
                for e in entries:
                    if not (isinstance(e, dict) and e.get("ready") and e.get("path")):
                        continue
                    raw_p = Path(str(e["path"]))
                    resolved = raw_p if raw_p.is_absolute() else (models_dir / raw_p)
                    if resolved.exists():
                        onnx_ready += 1
        except Exception:
            onnx_ready = 0
    return {
        "ok": True,
        "home": str(home),
        "locira_home": str(locira_home),
        "bin_path": bin_path,
        "bin_exists": Path(bin_path).exists(),
        "agents": agents_out,
        "sleep": {
            "provider": s_prov,
            "model": s_model,
            "api_base": s_base,
            "api_key_set": key_set,
            "api_key_hint": key_hint,
            "max_items_per_run": sleep.get("max_items_per_run", 24),
        },
        "attention": {
            "enabled": att.get("enabled", True),
            "default_autonomy": att.get("default_autonomy", "notify"),
            "executor": att.get("executor", "none"),
            "executor_cmd": att.get("executor_cmd", ""),
            "webhook_url": att.get("webhook_url", ""),
            "cadence_hours": att.get("cadence_hours", 20.0),
            "threshold": att.get("threshold", 0.35),
            "tick_secs": att.get("tick_secs", 300),
            "max_attempts": att.get("max_attempts", 2),
            "desktop_notify": att.get("desktop_notify", True),
            "quiet_start": qh.get("start_hour", 22),
            "quiet_end": qh.get("end_hour", 8),
        },
        "curiosity": {
            "enabled": cur.get("enabled", False),
            "proactivity": cur.get("proactivity", 0.45),
            "max_pokes_per_day": cur.get("max_pokes_per_day", 2),
            "base_temperament": cur.get("base_temperament", "curious"),
            "self_model_enabled": cur.get("self_model_enabled", True),
            "dream_in_sleep": cur.get("dream_in_sleep", True),
        },
        "autostart": check_autostart_enabled(home),
        "ui_runtime": read_ui_runtime(locira_home),
        "lab_runtime": read_lab_runtime(locira_home),
        "vr_https_runtime": read_vr_https_runtime(locira_home),
        "ferro_detected": ferro_db.exists(),
        "ferro_default_url": "http://127.0.0.1:8766",
        "onnx_ready_count": onnx_ready,
        "onnx_active": (not onnx_disabled) and (onnx_ready >= 2),
        "pi_mcp_extension": install_agents.check_pi_mcp_extension(home),
        "executor_bins": {
            k: bool(shutil.which(v)) for k, v in install_agents.HEADLESS_EXECUTOR_BINS.items()
        },
    }


def create_setup_server(
    host: str,
    port: int,
    home: Path,
    locira_home: Path,
    bin_path: str,
) -> http.server.ThreadingHTTPServer:
    class SetupHandler(http.server.BaseHTTPRequestHandler):
        def log_message(self, format: str, *args: Any) -> None:
            return

        def _send_cors(self) -> None:
            self.send_header("Access-Control-Allow-Origin", "*")
            self.send_header("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
            self.send_header("Access-Control-Allow-Headers", "Content-Type")

        def send_json(self, status: int, obj: Any) -> None:
            raw = json.dumps(obj).encode("utf-8")
            self.send_response(status)
            self._send_cors()
            self.send_header("Content-Type", "application/json")
            self.send_header("Cache-Control", "no-store")
            self.send_header("Content-Length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)

        def do_OPTIONS(self) -> None:
            self.send_response(204)
            self._send_cors()
            self.send_header("Content-Length", "0")
            self.end_headers()

        def do_GET(self) -> None:
            path = self.path.split("?", 1)[0]
            if path in ("/", "/index.html"):
                raw = SETUP_HTML.read_bytes()
                self.send_response(200)
                self._send_cors()
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.send_header("Cache-Control", "no-store")
                self.send_header("Content-Length", str(len(raw)))
                self.end_headers()
                self.wfile.write(raw)
            elif path == "/api/status":
                self.send_json(200, build_status(home, locira_home, bin_path))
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
                self.send_json(400, {"ok": False, "error": f"Invalid JSON body: {exc}"})
                return

            if path == "/api/agents/apply":
                ids = body.get("agent_ids") or []
                uninstall = bool(body.get("uninstall", False))
                install_hooks = bool(body.get("install_hooks", True))
                by_id = {ag["id"]: ag for ag in install_agents.agent_catalog(home)}
                results = []
                for aid in ids:
                    ag = by_id.get(aid)
                    if not ag:
                        results.append({"id": aid, "status": "unknown", "detail": "Unknown agent ID"})
                        continue
                    st, det = install_agents.apply_agent(ag, bin_path, uninstall=uninstall, dry_run=False)
                    hook_st = None
                    hook_det = None
                    if install_hooks and aid in install_agents.HOOK_SUPPORTED_AGENTS:
                        hook_st, hook_det = install_agents.apply_session_hook(
                            aid, bin_path, home, uninstall=uninstall, dry_run=False
                        )
                    results.append(
                        {
                            "id": aid,
                            "name": ag["name"],
                            "status": st,
                            "detail": det,
                            "hook_status": hook_st,
                            "hook_detail": hook_det,
                        }
                    )
                self.send_json(200, {"ok": True, "results": results, "status": build_status(home, locira_home, bin_path)})

            elif path == "/api/models/fetch":
                prov = str(body.get("provider", "switchgear"))
                if prov == "cpu_default":
                    self.send_json(200, {"ok": True, "models": ["cpu_default"], "source": "local_cpu"})
                    return
                res = eval_mod.fetch_provider_models(
                    prov,
                    str(body.get("api_base", "")),
                    str(body.get("api_key", "")),
                )
                self.send_json(200, res)

            elif path == "/api/models/test":
                prov = str(body.get("provider", "cpu_default"))
                model = str(body.get("model", "cpu_default"))
                if prov == "cpu_default":
                    self.send_json(200, {"ok": True, "provider": prov, "model": model, "latency_ms": 0.1, "reply": "Built-in CPU consolidation ready."})
                    return
                cfg = load_config_toml(locira_home)
                sleep_sec = cfg.get("sleep", {}) if isinstance(cfg.get("sleep"), dict) else {}
                raw_key = str(body.get("api_key", "")).strip() or str(sleep_sec.get("api_key", ""))
                api_base = str(body.get("api_base", "")).strip() or eval_mod.PROVIDER_DEFAULTS.get(prov, "")
                t0 = time.monotonic()
                try:
                    reply = eval_mod.call_live_model(
                        prov,
                        api_base,
                        model,
                        raw_key,
                        "Reply concisely.",
                        "Say OK if ready.",
                    )
                    lat = round((time.monotonic() - t0) * 1000.0, 1)
                    self.send_json(200, {"ok": True, "provider": prov, "model": model, "latency_ms": lat, "reply": reply[:200]})
                except Exception as exc:
                    self.send_json(200, {"ok": False, "provider": prov, "model": model, "error": str(exc)})

            elif path == "/api/models/save":
                cfg = load_config_toml(locira_home)
                sleep = cfg.setdefault("sleep", {})
                if not isinstance(sleep, dict):
                    sleep = {}
                    cfg["sleep"] = sleep
                prov = str(body.get("provider", "cpu_default")).strip().lower()
                model = str(body.get("model", "cpu_default")).strip() or "cpu_default"
                api_base = str(body.get("api_base", "")).strip()
                max_items = max(1, min(200, int(body.get("max_items_per_run", 24) or 24)))
                clear_key = bool(body.get("clear_key", False))
                typed_key = str(body.get("api_key", "")).strip()

                sleep["provider"] = prov
                sleep["model"] = model
                sleep["api_base"] = api_base
                sleep["max_items_per_run"] = max_items
                if clear_key:
                    sleep["api_key"] = ""
                elif typed_key:
                    sleep["api_key"] = typed_key
                save_config_toml(locira_home, cfg)

                patch = {
                    "sleep.provider": prov,
                    "sleep.model": model,
                    "sleep.api_base": api_base,
                    "sleep.max_items_per_run": max_items,
                }
                if clear_key:
                    patch["sleep.api_key"] = ""
                elif typed_key:
                    patch["sleep.api_key"] = typed_key
                forward_settings_to_ui(locira_home, patch)
                self.send_json(200, {"ok": True, "status": build_status(home, locira_home, bin_path)})

            elif path == "/api/attention/save":
                cfg = load_config_toml(locira_home)
                att = cfg.setdefault("attention", {})
                if not isinstance(att, dict):
                    att = {}
                    cfg["attention"] = att
                att["enabled"] = bool(body.get("enabled", True))
                att["default_autonomy"] = str(body.get("default_autonomy", "notify")).strip().lower()
                att["executor"] = str(body.get("executor", "none")).strip().lower()
                att["executor_cmd"] = str(body.get("executor_cmd", "")).strip()
                att["webhook_url"] = str(body.get("webhook_url", "")).strip()
                att["cadence_hours"] = float(body.get("cadence_hours", 20.0) or 20.0)
                att["threshold"] = max(0.0, min(1.0, float(body.get("threshold", 0.35) or 0.35)))
                att["tick_secs"] = max(30, min(86400, int(body.get("tick_secs", 300) or 300)))
                att["max_attempts"] = max(1, min(20, int(body.get("max_attempts", 2) or 2)))
                att["desktop_notify"] = bool(body.get("desktop_notify", True))
                att["quiet_hours"] = {
                    "start_hour": max(0, min(23, int(body.get("quiet_start", 22)))),
                    "end_hour": max(0, min(23, int(body.get("quiet_end", 8)))),
                }
                save_config_toml(locira_home, cfg)

                forward_settings_to_ui(
                    locira_home,
                    {
                        "attention.enabled": att["enabled"],
                        "attention.default_autonomy": att["default_autonomy"],
                        "attention.executor": att["executor"],
                        "attention.executor_cmd": att["executor_cmd"],
                        "attention.webhook_url": att["webhook_url"],
                        "attention.cadence_hours": att["cadence_hours"],
                        "attention.threshold": att["threshold"],
                        "attention.tick_secs": att["tick_secs"],
                        "attention.max_attempts": att["max_attempts"],
                        "attention.desktop_notify": att["desktop_notify"],
                        "attention.quiet_hours": att["quiet_hours"],
                    },
                )
                self.send_json(200, {"ok": True, "status": build_status(home, locira_home, bin_path)})

            elif path == "/api/curiosity/save":
                cfg = load_config_toml(locira_home)
                cur = cfg.setdefault("curiosity", {})
                if not isinstance(cur, dict):
                    cur = {}
                    cfg["curiosity"] = cur
                cur["enabled"] = bool(body.get("enabled", False))
                cur["proactivity"] = max(0.0, min(1.0, float(body.get("proactivity", 0.45) if body.get("proactivity") is not None else 0.45)))
                cur["max_pokes_per_day"] = max(0, min(50, int(body.get("max_pokes_per_day", 2) if body.get("max_pokes_per_day") is not None else 2)))
                temp = str(body.get("base_temperament", "curious")).strip().lower()
                if temp not in ("curious", "craftsman", "synthesizer", "blank_slate"):
                    temp = "curious"
                cur["base_temperament"] = temp
                cur["self_model_enabled"] = bool(body.get("self_model_enabled", True))
                cur["dream_in_sleep"] = bool(body.get("dream_in_sleep", True))
                save_config_toml(locira_home, cfg)

                forward_settings_to_ui(
                    locira_home,
                    {
                        "curiosity.enabled": cur["enabled"],
                        "curiosity.proactivity": cur["proactivity"],
                        "curiosity.max_pokes_per_day": cur["max_pokes_per_day"],
                        "curiosity.base_temperament": cur["base_temperament"],
                        "curiosity.self_model_enabled": cur["self_model_enabled"],
                        "curiosity.dream_in_sleep": cur["dream_in_sleep"],
                    },
                )
                self.send_json(200, {"ok": True, "status": build_status(home, locira_home, bin_path)})

            elif path == "/api/attention/test":
                # Execute a completely isolated dry-run dispatch preview against temp LOCIRA_HOME
                tmp_root = Path(tempfile.mkdtemp(prefix="locira_att_dryrun_"))
                try:
                    t_home = tmp_root / "home"
                    t_proj = tmp_root / "sample_project"
                    t_proj.mkdir(parents=True, exist_ok=True)
                    cfg = load_config_toml(locira_home)
                    att = cfg.setdefault("attention", {})
                    if not isinstance(att, dict):
                        att = {}
                        cfg["attention"] = att
                    for k in ("default_autonomy", "executor", "executor_cmd", "webhook_url"):
                        if k in body and body[k] is not None:
                            att[k] = str(body[k]).strip()
                    att["enabled"] = True
                    save_config_toml(t_home, cfg)

                    env = os.environ.copy()
                    env["LOCIRA_HOME"] = str(t_home)
                    subprocess.run(
                        [bin_path, "--project", str(t_proj), "init", "--name", "sample-project"],
                        env=env,
                        capture_output=True,
                        text=True,
                        check=True,
                    )
                    subprocess.run(
                        [
                            bin_path,
                            "--project",
                            str(t_proj),
                            "remember",
                            "--kind",
                            "comet",
                            "--pin",
                            "--title",
                            "Sample Deadline Tomorrow: Verify CI checks",
                            "--content",
                            "Deadline tomorrow to verify Locira automated poke preview.",
                        ],
                        env=env,
                        capture_output=True,
                        text=True,
                        check=True,
                    )
                    proc = subprocess.run(
                        [bin_path, "--project", str(t_proj), "--json", "poke", "dispatch", "--dry-run"],
                        env=env,
                        capture_output=True,
                        text=True,
                    )
                    if proc.returncode != 0:
                        self.send_json(200, {"ok": False, "error": proc.stderr.strip() or proc.stdout.strip()})
                    else:
                        self.send_json(200, {"ok": True, "preview": json.loads(proc.stdout)})
                except Exception as exc:
                    self.send_json(200, {"ok": False, "error": str(exc)})
                finally:
                    shutil.rmtree(tmp_root, ignore_errors=True)

            elif path == "/api/services/autostart":
                action = "--disable" if body.get("action") == "disable" else "--enable"
                env = os.environ.copy()
                env["HOME"] = str(home)
                env["LOCIRA_HOME"] = str(locira_home)
                proc = subprocess.run(
                    ["bash", str(SCRIPT_DIR / "install-autostart.sh"), action],
                    env=env,
                    capture_output=True,
                    text=True,
                )
                self.send_json(
                    200,
                    {
                        "ok": proc.returncode == 0,
                        "output": (proc.stdout + "\n" + proc.stderr).strip(),
                        "status": build_status(home, locira_home, bin_path),
                    },
                )

            elif path == "/api/services/ui":
                act = "--stop" if body.get("action") == "stop" else "--background"
                env = os.environ.copy()
                env["HOME"] = str(home)
                env["LOCIRA_HOME"] = str(locira_home)
                env["LOCIRA_BIN"] = bin_path
                proc = subprocess.run(
                    ["bash", str(SCRIPT_DIR / "start-locira.sh"), act],
                    env=env,
                    capture_output=True,
                    text=True,
                )
                self.send_json(
                    200,
                    {
                        "ok": proc.returncode == 0,
                        "output": (proc.stdout + "\n" + proc.stderr).strip(),
                        "status": build_status(home, locira_home, bin_path),
                    },
                )

            elif path == "/api/services/lab":
                env = os.environ.copy()
                env["HOME"] = str(home)
                env["LOCIRA_HOME"] = str(locira_home)
                env["LOCIRA_BIN"] = bin_path
                proc = subprocess.run(
                    ["bash", str(SCRIPT_DIR / "start-learning-lab.sh"), "--background"],
                    env=env,
                    capture_output=True,
                    text=True,
                )
                self.send_json(
                    200,
                    {
                        "ok": proc.returncode == 0,
                        "output": (proc.stdout + "\n" + proc.stderr).strip(),
                        "status": build_status(home, locira_home, bin_path),
                    },
                )

            elif path == "/api/services/vr-https":
                cmd = ["bash", str(SCRIPT_DIR / "start-vr-https.sh")]
                if body.get("action") == "stop":
                    cmd.append("--stop")
                env = os.environ.copy()
                env["HOME"] = str(home)
                env["LOCIRA_HOME"] = str(locira_home)
                env["LOCIRA_BIN"] = bin_path
                proc = subprocess.run(
                    cmd,
                    env=env,
                    capture_output=True,
                    text=True,
                    start_new_session=True,
                )
                self.send_json(
                    200,
                    {
                        "ok": proc.returncode == 0,
                        "output": (proc.stdout + "\n" + proc.stderr).strip(),
                        "status": build_status(home, locira_home, bin_path),
                    },
                )

            elif path == "/api/services/import-ferro":
                url = str(body.get("url", "http://127.0.0.1:8766")).strip()
                cmd = [bin_path, "--json", "import-ferro", "--url", url]
                if body.get("permanent", True):
                    cmd.append("--permanent")
                if body.get("auto_split", True):
                    cmd.append("--auto-split")
                env = os.environ.copy()
                env["HOME"] = str(home)
                env["LOCIRA_HOME"] = str(locira_home)
                proc = subprocess.run(cmd, env=env, capture_output=True, text=True)
                if proc.returncode != 0:
                    self.send_json(200, {"ok": False, "error": proc.stderr.strip() or proc.stdout.strip()})
                else:
                    self.send_json(200, {"ok": True, "report": json.loads(proc.stdout)})

            elif path == "/api/models/pull":
                env = os.environ.copy()
                env["HOME"] = str(home)
                env["LOCIRA_HOME"] = str(locira_home)
                outputs = []
                ok = True
                for role in ("text_embed", "reranker"):
                    p = subprocess.run([bin_path, "models", "pull", "--role", role], env=env, capture_output=True, text=True)
                    outputs.append((p.stdout + "\n" + p.stderr).strip())
                    if p.returncode != 0:
                        ok = False
                vp = subprocess.run([bin_path, "--json", "models", "verify"], env=env, capture_output=True, text=True)
                verify_json = None
                if vp.returncode == 0 and vp.stdout.strip():
                    try:
                        verify_json = json.loads(vp.stdout)
                    except Exception:
                        verify_json = vp.stdout.strip()
                else:
                    ok = False
                self.send_json(200, {
                    "ok": ok,
                    "output": "\n".join(o for o in outputs if o),
                    "verify": verify_json,
                    "status": build_status(home, locira_home, bin_path),
                })

            elif path == "/api/services/doctor":
                env = os.environ.copy()
                env["HOME"] = str(home)
                env["LOCIRA_HOME"] = str(locira_home)
                proc = subprocess.run([bin_path, "--json", "doctor"], env=env, capture_output=True, text=True)
                if proc.returncode != 0:
                    self.send_json(200, {"ok": False, "error": proc.stderr.strip() or proc.stdout.strip()})
                else:
                    self.send_json(200, {"ok": True, "doctor": json.loads(proc.stdout)})
            else:
                self.send_json(404, {"error": "Not found"})

    class ReusableServer(http.server.ThreadingHTTPServer):
        allow_reuse_address = True

    if port == 0:
        return ReusableServer((host, 0), SetupHandler)

    last_err: Exception | None = None
    for offset in range(0, 21):
        try:
            return ReusableServer((host, port + offset), SetupHandler)
        except OSError as exc:
            last_err = exc
    raise last_err or RuntimeError(f"Unable to bind {host}:{port}")


def main() -> int:
    parser = argparse.ArgumentParser(description="Locira Interactive Setup & Install GUI")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8789)
    parser.add_argument("--home", default=None, help="Override $HOME directory")
    parser.add_argument("--locira-home", default=None, help="Override $LOCIRA_HOME directory")
    parser.add_argument("--bin", default=None, help="Path to locira release binary")
    parser.add_argument("--no-open", action="store_true", help="Do not auto-open browser")
    args = parser.parse_args()

    home = Path(args.home).expanduser() if args.home else Path.home()
    locira_home = (
        Path(args.locira_home).expanduser()
        if args.locira_home
        else Path(os.environ.get("LOCIRA_HOME", str(home / ".locira"))).expanduser()
    )
    bin_path = resolve_bin_path(args.bin)

    srv = create_setup_server(args.host, args.port, home, locira_home, bin_path)
    actual_port = srv.server_address[1]
    url = f"http://{args.host}:{actual_port}"
    print(f"Locira Setup & Install GUI listening on {url}", flush=True)
    if not args.no_open and (os.environ.get("DISPLAY") or os.environ.get("WAYLAND_DISPLAY")):
        try:
            webbrowser.open(url)
        except Exception:
            pass
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        print("\nShutting down Setup GUI.")
        srv.shutdown()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
