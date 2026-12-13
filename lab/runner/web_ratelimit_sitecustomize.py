"""Global cross-container DuckDuckGo (ddgs) rate limiter installed via sitecustomize.py.

Automatically wraps ddgs.DDGS.text and ddgs.DDGS.news inside /opt/hermes-venv so every
Hermes session shares a strict outbound rate budget without patching Hermes itself.
No queries or results are ever shared across containers — only timestamps and cooldowns.
"""
from __future__ import annotations

import fcntl
import json
import os
import random
import threading
import time
from pathlib import Path
from typing import Any

_IN_PROC_LOCK = threading.Lock()
_SESSION_CACHE: dict[tuple[str, str, int], Any] = {}
_SESSION_OUTBOUND_CALLS = 0


def _cfg_float(name: str, default: float) -> float:
    try:
        return max(0.0, float(os.environ.get(name, default)))
    except Exception:
        return default


def _cfg_int(name: str, default: int) -> int:
    try:
        return max(1, int(os.environ.get(name, default)))
    except Exception:
        return default


def _load_state(path: Path) -> dict[str, Any]:
    if not path.exists():
        return {"last_ts": 0.0, "timestamps": [], "cooldown_until": 0.0, "consecutive_429": 0}
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        if isinstance(data, dict):
            return {
                "last_ts": float(data.get("last_ts", 0.0)),
                "timestamps": [float(x) for x in (data.get("timestamps") or [])],
                "cooldown_until": float(data.get("cooldown_until", 0.0)),
                "consecutive_429": int(data.get("consecutive_429", 0)),
            }
    except Exception:
        pass
    return {"last_ts": 0.0, "timestamps": [], "cooldown_until": 0.0, "consecutive_429": 0}


def _save_state(path: Path, state: dict[str, Any]) -> None:
    tmp = path.with_suffix(".tmp")
    tmp.write_text(json.dumps(state), encoding="utf-8")
    tmp.replace(path)


def _acquire_slot(rate_dir: Path, min_interval: float, max_per_hour: int) -> str | None:
    """Block until spacing allows an outbound request, or return a cap/cooldown notice."""
    rate_dir.mkdir(parents=True, exist_ok=True)
    lock_path = rate_dir / "ddgs_rate.lock"
    state_path = rate_dir / "ddgs_rate.json"

    with lock_path.open("a+") as lf:
        fcntl.flock(lf.fileno(), fcntl.LOCK_EX)
        try:
            now = time.time()
            st = _load_state(state_path)
            cutoff = now - 3600.0
            recent = [t for t in st["timestamps"] if t >= cutoff]
            st["timestamps"] = recent

            if st["cooldown_until"] > now:
                rem = int(round(st["cooldown_until"] - now))
                _save_state(state_path, st)
                return f"Web search cooldown active ({rem}s remaining after upstream rate limit). Proceed using local reasoning, compiler errors, or stored memory."

            if len(recent) >= max_per_hour:
                _save_state(state_path, st)
                return f"Hourly web search budget reached ({max_per_hour}/hr across lab). Proceed using local reasoning, compiler diagnostics, or stored memory."

            target_ts = st["last_ts"] + min_interval + (random.uniform(0.0, min(5.0, min_interval * 0.25)) if min_interval > 0 else 0.0)
            wait_s = target_ts - now
            if wait_s > 0:
                time.sleep(wait_s)

            sent_at = time.time()
            st["last_ts"] = sent_at
            st["timestamps"].append(sent_at)
            _save_state(state_path, st)
            return None
        finally:
            fcntl.flock(lf.fileno(), fcntl.LOCK_UN)


def _record_upstream_outcome(rate_dir: Path, rate_limited: bool) -> None:
    lock_path = rate_dir / "ddgs_rate.lock"
    state_path = rate_dir / "ddgs_rate.json"
    with lock_path.open("a+") as lf:
        fcntl.flock(lf.fileno(), fcntl.LOCK_EX)
        try:
            st = _load_state(state_path)
            if rate_limited:
                c = st["consecutive_429"] + 1
                backoff = min(300.0, 60.0 * (2 ** (c - 1)))
                st["consecutive_429"] = c
                st["cooldown_until"] = time.time() + backoff
            else:
                st["consecutive_429"] = 0
            _save_state(state_path, st)
        finally:
            fcntl.flock(lf.fileno(), fcntl.LOCK_UN)


def _install_ddgs_ratelimiter() -> None:
    try:
        from ddgs.ddgs import DDGS as ddgs_cls
    except Exception:
        try:
            import ddgs
            ddgs_cls = getattr(ddgs, "DDGS", None)
        except Exception:
            return

    if ddgs_cls is None or getattr(ddgs_cls, "_locira_ratelimited", False):
        return

    def _wrap(method_name: str):
        orig = getattr(ddgs_cls, method_name, None)
        if orig is None:
            return None

        def wrapped(self, query: str = "", *args: Any, **kwargs: Any) -> Any:
            global _SESSION_OUTBOUND_CALLS
            norm_q = " ".join(str(query).strip().lower().split())
            max_res = int(kwargs.get("max_results", args[0] if args and isinstance(args[0], int) else 5))
            cache_key = (method_name, norm_q, max_res)

            with _IN_PROC_LOCK:
                if cache_key in _SESSION_CACHE:
                    return _SESSION_CACHE[cache_key]
                max_sess = _cfg_int("LAB_WEB_MAX_PER_SESSION", 4)
                if _SESSION_OUTBOUND_CALLS >= max_sess:
                    return [
                        {
                            "title": "Session web search cap reached",
                            "href": "",
                            "body": f"Reached per-session limit ({max_sess} searches). Use compiler feedback or recalled memory instead.",
                        }
                    ]

            rate_dir = Path(os.environ.get("LAB_WEB_RATELIMIT_DIR", "/lab/ratelimit"))
            min_interval = _cfg_float("LAB_WEB_MIN_INTERVAL_S", 20.0)
            max_per_hour = _cfg_int("LAB_WEB_MAX_PER_HOUR", 30)

            notice = _acquire_slot(rate_dir, min_interval, max_per_hour)
            if notice is not None:
                return [{"title": "Web search rate limit notice", "href": "", "body": notice}]

            with _IN_PROC_LOCK:
                _SESSION_OUTBOUND_CALLS += 1

            try:
                res = orig(self, query, *args, **kwargs)
                _record_upstream_outcome(rate_dir, False)
                res_list = list(res) if not isinstance(res, list) else res
                with _IN_PROC_LOCK:
                    _SESSION_CACHE[cache_key] = res_list
                return res_list
            except Exception as exc:
                msg = f"{type(exc).__name__}: {exc}".lower()
                if any(tok in msg for tok in ("ratelimit", "429", "202", "too many requests", "blocked")):
                    _record_upstream_outcome(rate_dir, True)
                    return [
                        {
                            "title": "Upstream search rate limit",
                            "href": "",
                            "body": f"Search backend rate-limited ({exc}). Entering global cooldown; continue with compiler diagnostics and memory.",
                        }
                    ]
                raise

        return wrapped

    for mname in ("text", "news"):
        w = _wrap(mname)
        if w is not None:
            setattr(ddgs_cls, mname, w)
    setattr(ddgs_cls, "_locira_ratelimited", True)


_install_ddgs_ratelimiter()
