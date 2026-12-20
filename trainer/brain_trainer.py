#!/usr/bin/env python3
"""Simple host-native Overnight Brain Trainer for Locira + Hermes + local Qwen4-IQ4R.

Researches a topic in deep cycles (web search + max-reasoning Hermes agent), runs a full
Locira Sleep + Curiosity Dreaming + RSI cycle, exports a portable .ctxpack sub-brain plugin,
and syncs/plugs it into the user's Main Brain (~/.locira) for automatic tag-routed recall.
"""
from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import re
import shutil
import signal
import sqlite3
import subprocess
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any, Callable

import yaml

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_DIR = SCRIPT_DIR.parent
TOPICS_DIR = SCRIPT_DIR / "topics"
BRAINS_DIR = SCRIPT_DIR / "brains"
PACKS_DIR = SCRIPT_DIR / "packs"
PLUGIN_SRC = REPO_DIR / "plugins" / "hermes" / "locira" / "__init__.py"

DEFAULT_MODEL = "Qwen4-35B-A3B-Unbound"
DEFAULT_ENDPOINT = "http://127.0.0.1:8000/v1"
DEFAULT_REASONING = "max"
DEFAULT_STUDY_MINUTES = 10.0
DEFAULT_MAX_TURNS = 40
DEFAULT_COOLDOWN_SECS = 15

RESEARCH_PROFILES: dict[str, dict[str, Any]] = {
    "exact": {
        "label": "Exact (Math, Code, Formal Proofs)",
        "temperature": 0.15,
        "top_p": 0.85,
        "top_k": 20,
        "sleep_temperature": 0.10,
        "curiosity_depth": "practical",
        "guidance": (
            "Prioritize formal rigor, exact derivations, verifiable proofs, edge cases, "
            "counterexamples, and zero hand-waving."
        ),
    },
    "balanced": {
        "label": "Balanced (Applied Skills & Engineering)",
        "temperature": 0.35,
        "top_p": 0.90,
        "top_k": 40,
        "sleep_temperature": 0.15,
        "curiosity_depth": "practical",
        "guidance": (
            "Prioritize authoritative consensus, concrete numbers/ratios/protocols, "
            "actionable playbooks, and common pitfalls or myths."
        ),
    },
    "creative": {
        "label": "Creative (Cross-Domain Synthesis)",
        "temperature": 0.70,
        "top_p": 0.95,
        "top_k": 60,
        "sleep_temperature": 0.25,
        "curiosity_depth": "deep",
        "guidance": (
            "Prioritize cross-disciplinary synthesis, first-principles analogies, "
            "surprising unifying mechanisms, and connections across fields."
        ),
    },
    "frontier": {
        "label": "Frontier (Cutting-Edge Theory & Speculation)",
        "temperature": 0.90,
        "top_p": 0.95,
        "top_k": 80,
        "sleep_temperature": 0.35,
        "curiosity_depth": "unlimited",
        "guidance": (
            "Explore cutting-edge research, open debates, competing hypotheses, falsifiable "
            "predictions, and deep first-principles mechanisms without artificial scope limits."
        ),
    },
}

_QUESTION_STOPWORDS = frozenset({
    "what", "why", "how", "when", "where", "who", "which", "does", "do", "did",
    "is", "are", "was", "were", "be", "been", "being", "can", "could", "should",
    "would", "will", "may", "might", "the", "a", "an", "of", "in", "on", "at",
    "to", "for", "from", "by", "with", "about", "into", "through", "over",
    "between", "and", "or", "but", "if", "as", "that", "this", "these", "those",
    "it", "its", "we", "our", "us", "you", "your", "they", "their", "work",
    "works", "really", "actually",
})

_STOP_REQUESTED = False
_ACTIVE_PROC: subprocess.Popen[str] | None = None


def slugify(raw: str) -> str:
    s = re.sub(r"[^a-z0-9_-]+", "-", raw.strip().lower()).strip("-_")
    if not s:
        raise ValueError(f"Invalid topic/slug: {raw!r}")
    return s[:40]


def slugify_question(question: str) -> str:
    """Derive a compact filesystem-safe slug (<=36 chars) from a freeform research question."""
    raw_tokens = [tok for tok in re.split(r"[^a-z0-9]+", question.strip().lower()) if tok]
    if not raw_tokens:
        raise ValueError("Research question cannot be empty.")
    meaningful = [tok for tok in raw_tokens if tok not in _QUESTION_STOPWORDS and len(tok) >= 2]
    chosen = (meaningful or raw_tokens)[:5]
    candidate = "-".join(chosen)
    if len(candidate) > 36:
        trimmed: list[str] = []
        for tok in chosen:
            nxt = "-".join([*trimmed, tok]) if trimmed else tok
            if len(nxt) <= 36:
                trimmed.append(tok)
            else:
                break
        candidate = "-".join(trimmed) if trimmed else candidate[:36]
    return slugify(candidate)[:36].strip("-_")


def _clamp_float(val: Any, lo: float, hi: float, default: float) -> float:
    try:
        num = float(val)
    except (TypeError, ValueError):
        return default
    if num != num:  # NaN
        return default
    return max(lo, min(hi, num))


def resolve_training_settings(args: argparse.Namespace, topic: dict[str, Any]) -> dict[str, Any]:
    """Resolve effective research_profile, sampling params, and curiosity_depth."""
    req_profile = (getattr(args, "research_profile", None) or "auto").strip().lower()
    topic_profile = str(topic.get("research_profile") or "").strip().lower()
    if req_profile in RESEARCH_PROFILES:
        profile = req_profile
    elif topic_profile in RESEARCH_PROFILES:
        profile = topic_profile
    else:
        profile = "balanced"

    pdef = RESEARCH_PROFILES[profile]
    explicit_profile = req_profile in RESEARCH_PROFILES

    def _pick_float(arg_val: float | None, topic_key: str, prof_key: str, lo: float, hi: float) -> float:
        if arg_val is not None:
            return round(_clamp_float(arg_val, lo, hi, float(pdef[prof_key])), 3)
        if not explicit_profile and topic.get(topic_key) is not None:
            return round(_clamp_float(topic[topic_key], lo, hi, float(pdef[prof_key])), 3)
        return round(float(pdef[prof_key]), 3)

    def _pick_int(arg_val: int | None, topic_key: str, prof_key: str, lo: int, hi: int) -> int:
        if arg_val is not None:
            return max(lo, min(hi, int(arg_val)))
        if not explicit_profile and topic.get(topic_key) is not None:
            try:
                return max(lo, min(hi, int(topic[topic_key])))
            except (TypeError, ValueError):
                pass
        return int(pdef[prof_key])

    temperature = _pick_float(getattr(args, "temperature", None), "temperature", "temperature", 0.0, 2.0)
    top_p = _pick_float(getattr(args, "top_p", None), "top_p", "top_p", 0.05, 1.0)
    top_k = _pick_int(getattr(args, "top_k", None), "top_k", "top_k", 0, 500)
    sleep_temperature = _pick_float(
        getattr(args, "sleep_temperature", None), "sleep_temperature", "sleep_temperature", 0.0, 1.5
    )

    req_depth = getattr(args, "curiosity_depth", None)
    if req_depth in ("practical", "deep", "unlimited"):
        depth = req_depth
    elif not explicit_profile and str(topic.get("curiosity_depth") or "").strip().lower() in (
        "practical",
        "deep",
        "unlimited",
    ):
        depth = str(topic["curiosity_depth"]).strip().lower()
    else:
        depth = str(pdef["curiosity_depth"])

    return {
        "research_profile": profile,
        "temperature": temperature,
        "top_p": top_p,
        "top_k": top_k,
        "sleep_temperature": sleep_temperature,
        "curiosity_depth": depth,
    }


def resolve_locira_bin() -> str:
    for cand in (
        os.environ.get("LOCIRA_BIN", "").strip(),
        str(REPO_DIR / "target" / "release" / "locira"),
        shutil.which("locira") or "",
        str(Path.home() / ".local" / "bin" / "locira"),
    ):
        if cand and os.path.isfile(cand) and os.access(cand, os.X_OK):
            return cand
    raise FileNotFoundError("Could not find executable `locira` binary.")


def resolve_hermes_bin() -> str:
    for cand in (
        os.environ.get("HERMES_BIN", "").strip(),
        shutil.which("hermes") or "",
        str(Path.home() / ".local" / "bin" / "hermes"),
    ):
        if cand and os.path.isfile(cand) and os.access(cand, os.X_OK):
            return cand
    raise FileNotFoundError("Could not find executable `hermes` binary.")


def utc_now() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


def atomic_write_text(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(text, encoding="utf-8")
    tmp.replace(path)


def atomic_write_json(path: Path, obj: Any) -> None:
    atomic_write_text(path, json.dumps(obj, indent=2) + "\n")


def patch_toml_section(raw: str, section: str, updates: dict[str, str]) -> str:
    """Update key = value entries inside a TOML [section], creating keys if absent."""
    sec_re = re.compile(rf"(?ms)^\[{re.escape(section)}\][ \t]*\n(.*?)(?=^\[|\Z)")
    m = sec_re.search(raw)
    if not m:
        block_lines = [f"[{section}]"] + [f"{k} = {v}" for k, v in updates.items()]
        sep = "\n\n" if raw.strip() else ""
        return raw.rstrip() + sep + "\n".join(block_lines) + "\n"

    body = m.group(1)
    for key, val in updates.items():
        key_re = re.compile(rf"(?m)^{re.escape(key)}[ \t]*=.*$")
        if key_re.search(body):
            body = key_re.sub(f"{key} = {val}", body, count=1)
        else:
            if body and not body.endswith("\n"):
                body += "\n"
            body += f"{key} = {val}\n"

    return raw[: m.start()] + f"[{section}]\n" + body + raw[m.end() :]


def in_schedule_window(schedule: str) -> tuple[bool, int]:
    """Check if current local time is within HH:MM-HH:MM window. Returns (allowed, sleep_secs)."""
    s = (schedule or "").strip()
    if not s:
        return True, 0
    m = re.fullmatch(r"(\d{1,2}):(\d{2})\s*-\s*(\d{1,2}):(\d{2})", s)
    if not m:
        raise ValueError(f"Invalid --schedule format {schedule!r}; expected HH:MM-HH:MM (e.g. 22:00-07:00)")
    sh, sm, eh, em = (int(m.group(1)), int(m.group(2)), int(m.group(3)), int(m.group(4)))
    start_min = sh * 60 + sm
    end_min = eh * 60 + em
    now = dt.datetime.now()
    cur_min = now.hour * 60 + now.minute

    if start_min <= end_min:
        inside = start_min <= cur_min < end_min
    else:
        # Overnight wrap (e.g. 22:00-07:00)
        inside = cur_min >= start_min or cur_min < end_min

    if inside:
        return True, 0

    delta_min = (start_min - cur_min) % (24 * 60)
    wait_s = max(15, min(300, delta_min * 60 - now.second))
    return False, wait_s


def run_phase0_web_survey(
    *,
    hermes_bin: str,
    brain_dir: Path,
    question: str,
    endpoint: str,
    model: str,
    log_fn: Callable[[str], None] | None = None,
) -> str:
    """Run a brief Hermes web-search pass on the user's question to ground the curriculum."""
    p0_hermes = brain_dir / "phase0_hermes"
    p0_hermes.mkdir(parents=True, exist_ok=True)
    atomic_write_text(p0_hermes / ".env", "OPENAI_API_KEY=local\nWEB_TOOLS_DEBUG=0\n")
    p0_cfg = {
        "_config_version": 12,
        "model": {
            "default": model,
            "provider": "custom",
            "base_url": endpoint,
            "context_length": 200000,
            "api_mode": "chat_completions",
        },
        "web": {"backend": "ddgs"},
        "tools": {"tool_search": {"enabled": "off"}},
        "compression": {"enabled": False},
        "display": {
            "compact": True,
            "streaming": False,
            "personality": "technical",
            "in_app_tours": False,
            "in_app_tips": False,
        },
        "agent": {
            "max_turns": 8,
            "reasoning_effort": "medium",
            "disabled_toolsets": [
                "a2a", "browser", "clarify", "computer_use", "connections",
                "context_engine", "cronjob", "delegation", "discord", "discord_admin",
                "file", "image_gen", "kanban", "memory", "session_search", "skills",
                "stt", "terminal", "tts", "video", "video_gen", "vision", "x_search",
            ],
        },
        "memory": {
            "memory_enabled": False,
            "user_profile_enabled": False,
            "prefetch_spill_enabled": False,
        },
        "platform_toolsets": {"cli": ["web"]},
        "skills": {"creation_nudge_interval": 999999},
        "onboarding": {"run": False},
        "approvals": {"destructive_slash_confirm": False},
        "telemetry": {"shared_metrics": {"enabled": False, "send": False}},
    }
    atomic_write_text(p0_hermes / "config.yaml", yaml.safe_dump(p0_cfg, sort_keys=False))

    qfile = brain_dir / ".phase0_survey_prompt.txt"
    qfile.write_text(
        f"You are scoping a new autonomous research curriculum for the question:\n"
        f"{question}\n\n"
        "Run 3 to 5 targeted `web_search` queries (do NOT use `web_extract`) to survey:\n"
        "1. Core subfields, foundational theories, and key disciplines involved\n"
        "2. Authoritative consensus, seminal papers/benchmarks, and key quantitative anchors\n"
        "3. Active open debates, competing theories, or cutting-edge frontiers\n"
        "4. Recommended research style (exact, balanced, creative, or frontier)\n"
        "5. The 3 to 5 sharpest opening curiosity questions worth investigating first\n\n"
        "Return a crisp, structured scoping summary grounded in your search results.",
        encoding="utf-8",
    )

    p0_lhome = brain_dir / "locira_home"
    p0_ws = brain_dir / "workspace"
    env = os.environ.copy()
    env["HERMES_HOME"] = str(p0_hermes)
    env["LOCIRA_HOME"] = str(p0_lhome)
    env["LOCIRA_HOME_OVERRIDE"] = str(p0_lhome)
    env["LOCIRA_PROJECT_ROOT"] = str(p0_ws)
    env["LOCIRA_PROJECT_ROOT_OVERRIDE"] = str(p0_ws)
    env["OPENAI_API_KEY"] = env.get("OPENAI_API_KEY") or "local"
    env["NO_COLOR"] = "1"

    cmd = [
        hermes_bin,
        "chat",
        "-Q",
        "--oneshot",
        "--yolo",
        "--in",
        str(brain_dir),
        "--model",
        model,
        "--provider",
        "custom",
        "--base-url",
        endpoint,
        "--api-key",
        "local",
        "--reasoning",
        "medium",
        "--max-turns",
        "8",
        "--run-budget",
        "180",
        "--query-file",
        str(qfile),
    ]
    if log_fn:
        log_fn(f"Phase 0: Surveying live web literature for question: {question[:140]}")
    try:
        proc = subprocess.run(
            cmd,
            cwd=str(brain_dir),
            env=env,
            capture_output=True,
            text=True,
            timeout=210,
        )
        out = (proc.stdout or "").strip()
        if proc.returncode != 0 and log_fn:
            err_tail = (proc.stderr or "").strip()[-300:]
            log_fn(f"Phase 0 web survey exited rc={proc.returncode}; continuing with partial/local context. {err_tail}")
        if out and log_fn:
            log_fn(f"Phase 0 web survey collected {len(out)} chars of scoping notes.")
        return out[:10000]
    except Exception as exc:
        if log_fn:
            log_fn(f"Phase 0 web survey warning ({exc}); falling back to local model curriculum authoring.")
        return ""
    finally:
        qfile.unlink(missing_ok=True)
        try:
            stop_isolated_hermes_gateway(hermes_bin, p0_hermes, env)
        except Exception:
            pass


def generate_topic_curriculum(
    topic_name: str,
    slug: str,
    endpoint: str,
    model: str,
    *,
    question: str = "",
    web_survey: str = "",
    requested_profile: str = "auto",
    log_fn: Callable[[str], None] | None = None,
) -> dict[str, Any]:
    """Ask the local model once to build a structured curriculum + sampling profile JSON."""
    req_prof = (requested_profile or "auto").strip().lower()
    prof_hint = (
        f"Requested research_profile: '{req_prof}' (use this profile and matching temperature/top_p/sleep_temperature/curiosity_depth)."
        if req_prof in RESEARCH_PROFILES
        else (
            "Choose the best `research_profile` for the subject:\n"
            "- 'exact' (temperature ~0.15, top_p 0.85, sleep_temperature 0.10, curiosity_depth 'practical'): math, formal proofs, algorithms, strict safety/compliance.\n"
            "- 'balanced' (temperature ~0.35, top_p 0.90, sleep_temperature 0.15, curiosity_depth 'practical'): applied skills, engineering, medicine/nutrition, craftsmanship.\n"
            "- 'creative' (temperature ~0.70, top_p 0.95, sleep_temperature 0.25, curiosity_depth 'deep'): cross-disciplinary synthesis, design, systems thinking.\n"
            "- 'frontier' (temperature ~0.90, top_p 0.95, sleep_temperature 0.35, curiosity_depth 'unlimited'): cutting-edge theory, speculative physics/cosmology, novel hypotheses."
        )
    )

    sys_msg = (
        "You design expert mastery curricula for an autonomous research agent. "
        "Return ONLY valid JSON matching this schema:\n"
        "{\n"
        '  "slug": "short-slug",\n'
        '  "name": "Topic — Expert Persona Title",\n'
        '  "question": "Core north-star research question or empty string",\n'
        '  "persona": "Expert persona description",\n'
        '  "summary": "Concise 1-sentence summary for a sub-brain plugin",\n'
        '  "research_profile": "exact | balanced | creative | frontier",\n'
        '  "curiosity_depth": "practical | deep | unlimited",\n'
        '  "temperature": 0.35,\n'
        '  "top_p": 0.9,\n'
        '  "top_k": 40,\n'
        '  "sleep_temperature": 0.15,\n'
        '  "scope_guard": "Practical scope boundary, or empty string for frontier/unlimited theory",\n'
        '  "tags": ["15 to 30 lowercase trigger keywords for recall routing"],\n'
        '  "initial_seeds": ["3 to 5 sharpest opening curiosity research questions to investigate first"],\n'
        '  "modules": [\n'
        '    {"id": "m01_intro", "title": "...", "topic": "slug/subtopic", "goal": "Specific research goals..."}\n'
        "  ]\n"
        "}\n"
        f"{prof_hint}\n"
        "Include 8 to 12 concise, non-overlapping modules progressing from foundations -> core mechanisms -> "
        "applications, competing debates, or edge cases -> verification/synthesis. Keep each module `goal` crisp "
        "(1–2 sentences) and return strict RFC-8259 JSON (properly escape quotes, no comments, no trailing commas)."
    )

    user_parts = [f"Topic slug: {slug}"]
    if question.strip():
        user_parts.append(f"Primary Research Question / Goal:\n{question.strip()}")
    else:
        user_parts.append(f"Create an expert mastery curriculum for: {topic_name}")
    if web_survey.strip():
        user_parts.append(f"Live Web Scoping Survey:\n{web_survey.strip()}")

    def _extract_json_obj(raw: str) -> dict[str, Any] | None:
        cleaned = re.sub(r"(?is)<think>.*?</think>", "", raw or "")
        s_idx = cleaned.find("{")
        e_idx = cleaned.rfind("}")
        if s_idx == -1 or e_idx <= s_idx:
            return None
        snippet = cleaned[s_idx : e_idx + 1]
        snippet = re.sub(r",\s*([}\]])", r"\1", snippet)
        cand = json.loads(snippet)
        return cand if isinstance(cand, dict) else None

    parsed: dict[str, Any] | None = None
    last_err: Exception | None = None
    user_content = "\n\n".join(user_parts)
    for attempt_temp, extra_note in ((0.25, ""), (0.15, "\n\nKeep JSON compact (8 modules, brief strings) and ensure valid JSON syntax.")):
        body = {
            "model": model,
            "messages": [
                {"role": "system", "content": sys_msg},
                {"role": "user", "content": user_content + extra_note},
            ],
            "temperature": attempt_temp,
            "max_tokens": 12288,
        }
        req = urllib.request.Request(
            f"{endpoint.rstrip('/')}/chat/completions",
            data=json.dumps(body).encode("utf-8"),
            headers={"Content-Type": "application/json", "Authorization": "Bearer local"},
        )
        try:
            with urllib.request.urlopen(req, timeout=240) as resp:
                payload = json.loads(resp.read().decode("utf-8"))
            content = payload["choices"][0]["message"]["content"]
            cand = _extract_json_obj(content)
            if cand and cand.get("modules"):
                parsed = cand
                break
        except Exception as exc:
            last_err = exc
    if parsed is None and last_err is not None and log_fn:
        log_fn(f"Curriculum LLM warning ({last_err}); using structured fallback curriculum.")

    chosen_profile = req_prof if req_prof in RESEARCH_PROFILES else str((parsed or {}).get("research_profile") or "").strip().lower()
    if chosen_profile not in RESEARCH_PROFILES:
        chosen_profile = "creative" if question.strip() else "balanced"
    pdef = RESEARCH_PROFILES[chosen_profile]

    if parsed is not None:
        parsed["slug"] = slug
        if question.strip():
            parsed["question"] = question.strip()
        else:
            parsed["question"] = str(parsed.get("question") or "").strip()
        parsed["research_profile"] = chosen_profile
        raw_depth = str(parsed.get("curiosity_depth") or pdef["curiosity_depth"]).strip().lower()
        if req_prof in RESEARCH_PROFILES or raw_depth not in ("practical", "deep", "unlimited"):
            raw_depth = str(pdef["curiosity_depth"])
        parsed["curiosity_depth"] = raw_depth
        parsed["temperature"] = round(
            _clamp_float(
                pdef["temperature"] if req_prof in RESEARCH_PROFILES else parsed.get("temperature"),
                0.0,
                2.0,
                float(pdef["temperature"]),
            ),
            3,
        )
        parsed["top_p"] = round(
            _clamp_float(
                pdef["top_p"] if req_prof in RESEARCH_PROFILES else parsed.get("top_p"),
                0.05,
                1.0,
                float(pdef["top_p"]),
            ),
            3,
        )
        raw_topk = pdef["top_k"] if req_prof in RESEARCH_PROFILES else parsed.get("top_k", pdef["top_k"])
        try:
            parsed["top_k"] = max(0, min(500, int(raw_topk)))
        except (TypeError, ValueError):
            parsed["top_k"] = int(pdef["top_k"])
        parsed["sleep_temperature"] = round(
            _clamp_float(
                pdef["sleep_temperature"] if req_prof in RESEARCH_PROFILES else parsed.get("sleep_temperature"),
                0.0,
                1.5,
                float(pdef["sleep_temperature"]),
            ),
            3,
        )
        if chosen_profile == "frontier" or raw_depth == "unlimited":
            parsed["scope_guard"] = ""
        else:
            parsed["scope_guard"] = str(parsed.get("scope_guard") or "").strip()

        tags = [str(t).strip().lower() for t in (parsed.get("tags") or []) if str(t).strip()]
        if slug not in tags:
            tags.insert(0, slug)
        parsed["tags"] = tags[:40]

        mods = []
        for idx, m in enumerate(parsed.get("modules") or [], start=1):
            if not isinstance(m, dict):
                continue
            mid = re.sub(r"[^a-z0-9_]+", "_", str(m.get("id") or f"m{idx:02d}").lower()).strip("_") or f"m{idx:02d}"
            title = str(m.get("title") or f"Module {idx}").strip()
            mtopic = str(m.get("topic") or f"{slug}/m{idx:02d}").strip()
            goal = str(m.get("goal") or f"Research {title} thoroughly.").strip()
            mods.append({"id": mid, "title": title, "topic": mtopic, "goal": goal})
        if len(mods) >= 3:
            parsed["modules"] = mods[:18]
        else:
            parsed = None

    if parsed is not None:
        seeds = [str(s).strip() for s in (parsed.get("initial_seeds") or []) if str(s).strip()]
        if not seeds:
            if question.strip():
                seeds.append(question.strip())
            seeds.extend(
                f"What foundational mechanisms and open tensions govern {m['title']}?"
                for m in parsed["modules"][:3]
            )
        parsed["initial_seeds"] = seeds[:5]
        return parsed

    label = question.strip() or topic_name
    fallback_mods = [
        {
            "id": "m01_foundations",
            "title": f"{topic_name.title()} Foundations & First Principles",
            "topic": f"{slug}/foundations",
            "goal": f"Research foundational mental models, core terminology, and authoritative standards for: {label}.",
        },
        {
            "id": "m02_mechanisms",
            "title": f"{topic_name.title()} Mechanisms, Techniques & Empirical Anchors",
            "topic": f"{slug}/mechanisms",
            "goal": f"Research primary mechanisms, quantitative benchmarks, proven methods, and working frameworks for: {label}.",
        },
        {
            "id": "m03_debates_pitfalls",
            "title": f"{topic_name.title()} Open Debates, Pitfalls & Synthesis",
            "topic": f"{slug}/synthesis",
            "goal": f"Investigate competing hypotheses, failure modes, edge cases, and unifying synthesis around: {label}.",
        },
    ]
    fallback_seeds = []
    if question.strip():
        fallback_seeds.append(question.strip())
    fallback_seeds.extend(
        f"Investigate {m['title']} in relation to {label}" for m in fallback_mods[:3]
    )
    return {
        "slug": slug,
        "name": f"{topic_name.replace('-', ' ').title()} — Research Brain",
        "question": question.strip(),
        "persona": f"World-class domain researcher and practitioner investigating: {label}.",
        "summary": f"Specialized sub-brain plugin investigating: {label[:180]}.",
        "research_profile": chosen_profile,
        "curiosity_depth": pdef["curiosity_depth"],
        "temperature": pdef["temperature"],
        "top_p": pdef["top_p"],
        "top_k": pdef["top_k"],
        "sleep_temperature": pdef["sleep_temperature"],
        "scope_guard": "",
        "tags": [slug, *[t for t in slug.split("-") if len(t) >= 3]],
        "initial_seeds": fallback_seeds[:5],
        "modules": fallback_mods,
    }


def load_or_create_topic(
    topic_arg: str,
    slug: str,
    endpoint: str,
    model: str,
    *,
    question: str = "",
    rebuild: bool = False,
    requested_profile: str = "auto",
    hermes_bin: str | None = None,
    brain_dir: Path | None = None,
    log_fn: Callable[[str], None] | None = None,
) -> dict[str, Any]:
    candidate_path = Path(topic_arg) if topic_arg else None
    if candidate_path is not None and candidate_path.is_file() and not rebuild:
        data = json.loads(candidate_path.read_text(encoding="utf-8"))
        data["slug"] = slugify(data.get("slug") or candidate_path.stem)
        return data

    preset = TOPICS_DIR / f"{slug}.json"
    if preset.is_file() and not rebuild:
        return json.loads(preset.read_text(encoding="utf-8"))

    TOPICS_DIR.mkdir(parents=True, exist_ok=True)
    topic_label = (topic_arg or slug).replace("-", " ")
    web_survey = ""
    if question.strip() and hermes_bin and brain_dir is not None:
        web_survey = run_phase0_web_survey(
            hermes_bin=hermes_bin,
            brain_dir=brain_dir,
            question=question.strip(),
            endpoint=endpoint,
            model=model,
            log_fn=log_fn,
        )
    if log_fn:
        log_fn(f"Phase 0: Authoring curriculum JSON for '{slug}' (requested_profile={requested_profile})...")
    generated = generate_topic_curriculum(
        topic_label,
        slug,
        endpoint,
        model,
        question=question.strip(),
        web_survey=web_survey,
        requested_profile=requested_profile,
        log_fn=log_fn,
    )
    atomic_write_json(preset, generated)
    if log_fn:
        log_fn(
            f"Phase 0 COMPLETE: saved {preset.name} | profile={generated.get('research_profile')} | "
            f"T={generated.get('temperature')}, top_p={generated.get('top_p')}, "
            f"sleep_T={generated.get('sleep_temperature')} | depth={generated.get('curiosity_depth')} | "
            f"{len(generated.get('modules') or [])} modules | {len(generated.get('initial_seeds') or [])} seeds"
        )
    return generated


def locira_env(
    *,
    locira_home: Path,
    workspace: Path | None,
    hermes_home: Path | None = None,
    models_dir: Path | None = None,
) -> dict[str, str]:
    env = os.environ.copy()
    env["LOCIRA_HOME"] = str(locira_home)
    env["LOCIRA_HOME_OVERRIDE"] = str(locira_home)
    if workspace is not None:
        env["LOCIRA_PROJECT_ROOT"] = str(workspace)
        env["LOCIRA_PROJECT_ROOT_OVERRIDE"] = str(workspace)
    else:
        env.pop("LOCIRA_PROJECT_ROOT", None)
        env.pop("LOCIRA_PROJECT_ROOT_OVERRIDE", None)
    env["OPENAI_API_KEY"] = env.get("OPENAI_API_KEY") or "local"
    env["NO_COLOR"] = "1"
    if hermes_home is not None:
        env["HERMES_HOME"] = str(hermes_home)
    if models_dir is not None and (models_dir / "manifest.json").is_file():
        env["LOCIRA_MODELS_DIR"] = str(models_dir)
    return env


def run_locira(
    locira_bin: str,
    args: list[str],
    *,
    locira_home: Path,
    workspace: Path | None = None,
    models_dir: Path | None = None,
    timeout: int = 300,
    json_out: bool = True,
) -> Any:
    cmd = [locira_bin]
    if workspace is not None:
        cmd.extend(["--project", str(workspace)])
    if json_out:
        cmd.append("--json")
    cmd.extend(args)

    env = os.environ.copy()
    env["LOCIRA_HOME"] = str(locira_home)
    env["LOCIRA_HOME_OVERRIDE"] = str(locira_home)
    if workspace is not None:
        env["LOCIRA_PROJECT_ROOT"] = str(workspace)
        env["LOCIRA_PROJECT_ROOT_OVERRIDE"] = str(workspace)
    else:
        env.pop("LOCIRA_PROJECT_ROOT", None)
        env.pop("LOCIRA_PROJECT_ROOT_OVERRIDE", None)
    if models_dir is not None and (models_dir / "manifest.json").is_file():
        env["LOCIRA_MODELS_DIR"] = str(models_dir)
    env["OPENAI_API_KEY"] = env.get("OPENAI_API_KEY") or "local"

    p = subprocess.run(
        cmd,
        cwd=str(workspace) if workspace is not None else str(locira_home),
        env=env,
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    if p.returncode != 0:
        raise RuntimeError(
            f"locira {' '.join(args)} failed ({p.returncode}): {p.stderr.strip() or p.stdout.strip()}"
        )
    out = p.stdout.strip()
    if not out:
        return {}
    try:
        return json.loads(out)
    except json.JSONDecodeError:
        return {"raw": out}


def setup_isolated_environment(
    *,
    locira_bin: str,
    topic: dict[str, Any],
    brain_dir: Path,
    main_locira_home: Path,
    endpoint: str,
    model: str,
    reasoning: str,
    max_turns: int,
    temperature: float = 0.35,
    top_p: float = 0.90,
    top_k: int = 40,
    sleep_temperature: float = 0.15,
    curiosity_depth: str = "practical",
    target_locira_home: Path | None = None,
    target_workspace: Path | None = None,
    in_place: bool = False,
) -> dict[str, Any]:
    slug = topic["slug"]
    if in_place and target_locira_home is not None:
        locira_home = target_locira_home
        workspace = target_workspace
        scratch_dir = brain_dir / "scratch"
        scratch_dir.mkdir(parents=True, exist_ok=True)
        cwd = workspace if workspace is not None else scratch_dir
    else:
        locira_home = brain_dir / "locira_home"
        workspace = brain_dir / "workspace"
        workspace.mkdir(parents=True, exist_ok=True)
        cwd = workspace
    hermes_home = brain_dir / "hermes_home"

    locira_home.mkdir(parents=True, exist_ok=True)
    if workspace is not None:
        workspace.mkdir(parents=True, exist_ok=True)
    hermes_home.mkdir(parents=True, exist_ok=True)

    # Share read-only ONNX CPU embedding models from main ~/.locira/models if present
    main_models = main_locira_home / "models"
    local_models = locira_home / "models"
    if main_models.is_dir() and not local_models.exists():
        os.symlink(main_models, local_models)

    models_dir = local_models if (local_models / "manifest.json").is_file() else main_models

    # Initialize project brain only when creating a fresh sandbox or uninitialized workspace
    if workspace is not None and not (workspace / ".locira" / "memory.db").is_file():
        tags_csv = ",".join(topic.get("tags") or [slug])
        run_locira(
            locira_bin,
            [
                "init",
                "--name",
                slug,
                "--summary",
                topic.get("summary") or f"Trained sub-brain for {slug}",
                "--tags",
                tags_csv,
            ],
            locira_home=locira_home,
            workspace=workspace,
            models_dir=models_dir,
            json_out=True,
        )

    hop_depth_map = {"practical": "2", "deep": "5", "unlimited": "10"}
    max_hop_depth = hop_depth_map.get(curiosity_depth, "5")
    sleep_temp_clamped = round(_clamp_float(sleep_temperature, 0.0, 1.5, 0.15), 3)
    study_temp_clamped = round(_clamp_float(temperature, 0.0, 2.0, 0.35), 3)
    top_p_clamped = round(_clamp_float(top_p, 0.05, 1.0, 0.90), 3)
    top_k_clamped = max(0, min(500, int(top_k)))

    cfg_targets: list[Path] = [locira_home / "config.toml"]
    if workspace is not None:
        cfg_targets.append(workspace / ".locira" / "config.toml")

    for cfg_path in cfg_targets:
        raw = cfg_path.read_text(encoding="utf-8") if cfg_path.is_file() else ""
        if not in_place:
            raw = patch_toml_section(raw, "inference", {"provider": '"cpu_builtin"'})
            raw = patch_toml_section(raw, "ambient", {"enabled": "false"})
        raw = patch_toml_section(
            raw,
            "sleep",
            {
                "provider": '"openai_compatible"',
                "model": json.dumps(model),
                "api_base": json.dumps(endpoint),
                "api_key": '"local"',
                "max_items_per_run": "200",
                "temperature": f"{sleep_temp_clamped:.2f}",
                "timeout_secs": "300",
            },
        )
        raw = patch_toml_section(
            raw,
            "curiosity",
            {
                "enabled": "true",
                "proactivity": "0.75",
                "max_hop_depth": max_hop_depth,
                "max_pokes_per_day": "9999",
                "idle_only": "false",
                "dream_in_sleep": "true",
                "self_model_enabled": "true",
                "base_temperament": '"curious"',
                "autonomy": '"propose"',
            },
        )
        if not in_place:
            raw = patch_toml_section(
                raw,
                "rsi",
                {
                    "enabled": "true",
                    "auto_tune_recall_in_sleep": "true",
                    "auto_apply_cpu_weights": "true",
                },
            )
        atomic_write_text(cfg_path, raw)

    # Install Locira MemoryProvider plugin into isolated hermes_home
    if PLUGIN_SRC.is_file():
        plugin_dst = hermes_home / "plugins" / "locira" / "__init__.py"
        plugin_dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(PLUGIN_SRC, plugin_dst)

    env_lines = [
        "OPENAI_API_KEY=local",
        "WEB_TOOLS_DEBUG=0",
        f"LOCIRA_BIN={locira_bin}",
        f"LOCIRA_HOME={locira_home}",
    ]
    if workspace is not None:
        env_lines.append(f"LOCIRA_PROJECT_ROOT={workspace}")
    if models_dir.is_dir():
        env_lines.append(f"LOCIRA_MODELS_DIR={models_dir}")
    atomic_write_text(hermes_home / ".env", "\n".join(env_lines) + "\n")

    disabled_toolsets = [
        "a2a",
        "browser",
        "clarify",
        "computer_use",
        "connections",
        "context_engine",
        "cronjob",
        "delegation",
        "discord",
        "discord_admin",
        "file",
        "image_gen",
        "kanban",
        "session_search",
        "skills",
        "stt",
        "terminal",
        "tts",
        "video",
        "video_gen",
        "vision",
        "x_search",
    ]
    mcp_env = {
        "LOCIRA_HOME": str(locira_home),
    }
    if workspace is not None:
        mcp_env["LOCIRA_PROJECT_ROOT"] = str(workspace)
    if models_dir.is_dir():
        mcp_env["LOCIRA_MODELS_DIR"] = str(models_dir)

    extra_body: dict[str, Any] = {
        "temperature": study_temp_clamped,
        "top_p": top_p_clamped,
    }
    if top_k_clamped > 0:
        extra_body["top_k"] = top_k_clamped

    mem_cfg: dict[str, Any] = {
        "memory_enabled": True,
        "user_profile_enabled": True,
        "prefetch_spill_enabled": False,
        "memory_char_limit": 10000,
        "user_char_limit": 20000,
        "nudge_interval": 15,
        "provider": "locira",
        "locira_home": str(locira_home),
        "locira_sync_turns": False,
        "locira_read_only": False,
    }
    if workspace is not None:
        mem_cfg["locira_project_root"] = str(workspace)

    mcp_args = ["mcp", "--auto-init", "--project", str(workspace)] if workspace is not None else ["mcp"]

    hermes_cfg = {
        "_config_version": 12,
        "model": {
            "default": model,
            "provider": "custom",
            "base_url": endpoint,
            "context_length": 200000,
            "api_mode": "chat_completions",
        },
        "custom_providers": [
            {
                "name": "trainer-local",
                "base_url": endpoint,
                "api_key": "local",
                "model": model,
                "extra_body": extra_body,
            }
        ],
        "web": {"backend": "ddgs"},
        "tools": {"tool_search": {"enabled": "off"}},
        "compression": {
            "enabled": True,
            "checkpoint_required": False,
            "progress_notices": False,
            "threshold": 0.55,
        },
        "display": {
            "compact": True,
            "streaming": False,
            "personality": "technical",
            "in_app_tours": False,
            "in_app_tips": False,
        },
        "agent": {
            "max_turns": max_turns,
            "reasoning_effort": reasoning,
            "disabled_toolsets": sorted(disabled_toolsets),
        },
        "memory": mem_cfg,
        "platform_toolsets": {
            "cli": ["web", "memory", "todo"],
        },
        "skills": {"creation_nudge_interval": 999999},
        "auxiliary": {
            "compression": {
                "timeout": 180,
                "provider": "custom",
                "model": model,
                "base_url": endpoint,
                "reasoning_effort": "none",
            }
        },
        "onboarding": {
            "run": False,
            "seen": {
                "profile_build_offered": True,
                "busy_input_prompt": True,
                "tool_progress_prompt": True,
            },
        },
        "approvals": {"destructive_slash_confirm": False},
        "telemetry": {"shared_metrics": {"enabled": False, "send": False}},
        "mcp_servers": {
            "locira": {
                "command": locira_bin,
                "args": mcp_args,
                "env": mcp_env,
            }
        },
    }
    atomic_write_text(hermes_home / "config.yaml", yaml.safe_dump(hermes_cfg, sort_keys=False))

    return {
        "locira_home": locira_home,
        "workspace": workspace,
        "cwd": cwd,
        "hermes_home": hermes_home,
        "models_dir": models_dir,
        "in_place": in_place,
    }


def plant_initial_seeds(
    *,
    locira_bin: str,
    topic: dict[str, Any],
    locira_home: Path,
    workspace: Path | None,
    models_dir: Path,
    state: dict[str, Any],
    state_file: Path,
    log_fn: Callable[[str], None],
    extra_seeds: list[str] | None = None,
) -> int:
    """Anchor the core research question as a pinned PFC goal and plant initial curiosity seeds."""
    extra_list = [str(s).strip() for s in (extra_seeds or []) if str(s).strip()]
    already_planted = bool(state.get("initial_seeds_planted"))

    slug = topic["slug"]
    question = str(topic.get("question") or "").strip()

    if already_planted:
        if not extra_list:
            return 0
        seeds_to_plant = extra_list[:12]
    else:
        if question:
            try:
                run_locira(
                    locira_bin,
                    [
                        "remember",
                        "--kind",
                        "rule",
                        "--pin",
                        "--title",
                        "Core Research Question",
                        "--content",
                        question,
                        "--topic",
                        f"{slug}/goal",
                    ],
                    locira_home=locira_home,
                    workspace=workspace,
                    models_dir=models_dir,
                    timeout=60,
                )
                log_fn(f"Anchored pinned PFC goal for question: {question[:140]}")
            except Exception as exc:
                log_fn(f"Warning anchoring research goal: {exc}")

        merged: list[str] = []
        seen: set[str] = set()
        for raw_q in [*extra_list, *(topic.get("initial_seeds") or [])]:
            s = str(raw_q).strip()
            if s and s.lower() not in seen:
                seen.add(s.lower())
                merged.append(s)
        seeds_to_plant = merged[:12]

    planted = 0
    for seed_q in seeds_to_plant:
        try:
            run_locira(
                locira_bin,
                [
                    "curiosity",
                    "seed",
                    seed_q,
                    "--topic",
                    f"{slug}/curiosity",
                    "--depth",
                    "0",
                ],
                locira_home=locira_home,
                workspace=workspace,
                models_dir=models_dir,
                timeout=60,
            )
            planted += 1
        except Exception as exc:
            log_fn(f"Warning planting curiosity seed ({seed_q[:60]}): {exc}")

    if planted > 0:
        try:
            run_locira(
                locira_bin,
                ["poke", "scan"],
                locira_home=locira_home,
                workspace=workspace,
                models_dir=models_dir,
                timeout=120,
            )
        except Exception as exc:
            log_fn(f"Warning scanning seeded pokes: {exc}")
        log_fn(f"Seeded {planted} curiosity question(s) and activated live research pokes.")

    state["initial_seeds_planted"] = True
    state["initial_seeds_count"] = int(state.get("initial_seeds_count") or 0) + planted if already_planted else planted
    atomic_write_json(state_file, state)
    return planted


def stop_isolated_hermes_gateway(hermes_bin: str, hermes_home: Path, env: dict[str, str]) -> None:
    """Stop any auto-started Hermes gateway inside the trainer's isolated HERMES_HOME."""
    pid_path = hermes_home / "gateway.pid"
    if not pid_path.is_file():
        return
    try:
        subprocess.run(
            [hermes_bin, "gateway", "stop"],
            env=env,
            capture_output=True,
            text=True,
            timeout=15,
        )
    except Exception:
        pass
    if pid_path.is_file():
        try:
            pid = int(pid_path.read_text(encoding="utf-8").strip().splitlines()[0])
            if is_pid_alive(pid):
                os.kill(pid, signal.SIGTERM)
        except Exception:
            pass


def get_hermes_max_rowid(hermes_home: Path) -> int:
    db_path = hermes_home / "state.db"
    if not db_path.is_file():
        return 0
    try:
        con = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True, timeout=2.0)
        try:
            row = con.execute("SELECT COALESCE(MAX(rowid), 0) FROM sessions").fetchone()
            return int(row[0]) if row and row[0] is not None else 0
        finally:
            con.close()
    except Exception:
        return 0


def read_hermes_usage_since(hermes_home: Path, before_rowid: int, fallback_elapsed_s: float) -> dict[str, Any]:
    db_path = hermes_home / "state.db"
    empty = {
        "input_tokens": 0,
        "output_tokens": 0,
        "reasoning_tokens": 0,
        "turns": 0,
        "tool_calls": 0,
        "elapsed_s": round(fallback_elapsed_s, 1),
    }
    if not db_path.is_file():
        return empty
    try:
        con = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True, timeout=2.0)
        try:
            rows = con.execute(
                """
                SELECT COALESCE(input_tokens, 0), COALESCE(output_tokens, 0),
                       COALESCE(reasoning_tokens, 0), COALESCE(api_call_count, 0),
                       COALESCE(tool_call_count, 0)
                FROM sessions
                WHERE rowid > ?
                """,
                (before_rowid,),
            ).fetchall()
        finally:
            con.close()
    except Exception:
        return empty

    if not rows:
        return empty
    return {
        "input_tokens": sum(int(r[0] or 0) for r in rows),
        "output_tokens": sum(int(r[1] or 0) for r in rows),
        "reasoning_tokens": sum(int(r[2] or 0) for r in rows),
        "turns": sum(int(r[3] or 0) for r in rows),
        "tool_calls": sum(int(r[4] or 0) for r in rows),
        "elapsed_s": round(fallback_elapsed_s, 1),
    }


def sort_lessons_for_prompt(
    existing_lessons: list[Any],
    module: dict[str, Any] | None,
) -> list[tuple[dict[str, Any], dict[str, Any]]]:
    """Normalize [item, lesson] pairs and prioritize probationary / module-matching playbooks."""
    mod_words: set[str] = set()
    mod_topic = ""
    if module:
        mod_topic = str(module.get("topic") or "").lower()
        mod_words = {
            w
            for w in re.split(r"[^a-z0-9]+", (module.get("title") or "").lower())
            if len(w) >= 4
        }

    ranked: list[tuple[int, int, dict[str, Any], dict[str, Any]]] = []
    for idx, row in enumerate(existing_lessons):
        if isinstance(row, (list, tuple)) and len(row) >= 2:
            it = row[0] if isinstance(row[0], dict) else {}
            ls = row[1] if isinstance(row[1], dict) else {}
        elif isinstance(row, dict):
            it = row.get("item") or row
            ls = row.get("lesson") or {}
        else:
            continue
        stage = str(ls.get("stage") or "candidate").lower()
        if stage in ("graduated", "demoted"):
            continue
        title = str(it.get("title") or ls.get("trigger_pattern") or "").lower()
        topic_path = str(it.get("topic_path") or "").lower()
        topic_match = int(bool(mod_topic and mod_topic in topic_path))
        word_match = int(any(w in title for w in mod_words)) if mod_words else 0
        stage_pri = 2 if stage == "probationary" else 1
        wins = int(ls.get("success_count") or 0)
        score = stage_pri * 10 + topic_match * 5 + word_match * 3 + min(wins, 4)
        ranked.append((score, -idx, it, ls))

    ranked.sort(key=lambda x: (x[0], x[1]), reverse=True)
    return [(it, ls) for _, _, it, ls in ranked[:10]]


def build_study_prompt(
    *,
    topic: dict[str, Any],
    cycle: int,
    session_id: str,
    study_minutes: float,
    focus_kind: str,
    module: dict[str, Any] | None,
    curiosity_poke: dict[str, Any] | None,
    existing_lessons: list[dict[str, Any]],
    curiosity_depth: str = "practical",
    research_profile: str = "balanced",
) -> str:
    persona = topic.get("persona") or f"World-class researcher and specialist in {topic['name']}."
    core_question = str(topic.get("question") or "").strip()
    question_block = f"\nNorth-Star Research Question: {core_question}\n" if core_question else ""
    scope_guard = str(topic.get("scope_guard") or "").strip()
    scope_block = ""
    if scope_guard and curiosity_depth in ("practical", "deep"):
        scope_block = f"\nScope Boundary ({curiosity_depth} depth): {scope_guard}\n"
    prof_info = RESEARCH_PROFILES.get(research_profile) or RESEARCH_PROFILES["balanced"]
    style_guidance = prof_info["guidance"]

    lessons_block = ""
    top_lessons = sort_lessons_for_prompt(existing_lessons, module)
    if top_lessons:
        lines = []
        for it, ls in top_lessons:
            title = it.get("title") or ls.get("trigger_pattern") or "Lesson"
            stage = ls.get("stage") or "candidate"
            succ = ls.get("success_count") or 0
            lines.append(f"- [item_id={it.get('id')}] ({stage}, wins={succ}) {title}")
        lessons_block = "\nExisting playbooks you can cross-verify & strengthen via `memory_lesson_outcome`:\n" + "\n".join(lines) + "\n"

    anti_flattening_rule = (
        "\nAnti-Scalar-Flattening & Verification Rules:\n"
        "- Never flatten an evolving physical, mathematical, or statistical model into a bare scalar snapshot; "
        "record `model_schema` (`primary_citation`, `attribution_scope`, `ir_cutoff_or_domain_assumptions`, "
        "`uv_cutoff_or_free_parameters`, `governing_equation`, `parameterization`, `snapshot_and_derivative_tuple`, "
        "`dimensionality_caveat`, `limiting_cases`, `taxonomy_class`) in metadata when applicable.\n"
        "- When a primary source contradicts an existing Candidate/Probationary/Graduated playbook "
        "(wrong authors, cutoff, equation sign, or paper verdict), record `outcome=\"failure\"` via "
        "`memory_lesson_outcome` and challenge/supersede the playbook.\n"
        "- Multimodal Media: When a relevant figure, diagram, PDF paper, audio, or video from an authoritative "
        "source adds concrete value, download it into `.locira/media_staging/` and ingest it via "
        "`locira remember --media <path> --title \"...\" --topic \"...\"` so it is indexed in the brain.\n"
    )
    lessons_block = lessons_block + anti_flattening_rule

    if focus_kind == "curiosity" and curiosity_poke is not None:
        mission = (
            f"CURIOSITY RESEARCH GAP (#{curiosity_poke.get('id')}):\n"
            f"Title: {curiosity_poke.get('title', '')}\n"
            f"Question/Prompt: {curiosity_poke.get('body', '')}\n"
            f"Goal: Investigate this gap deeply via authoritative web sources, synthesize verified principles, "
            f"concrete parameters/mechanisms/protocols, and edge cases."
        )
        topic_path = f"{topic['slug']}/curiosity"
    elif focus_kind == "module_verify" and module is not None:
        mission = (
            f"DEEPEN & CROSS-VERIFY MODULE [{module['id']}]: {module['title']}\n"
            f"Topic Path: {module.get('topic', topic['slug'])}\n"
            f"Research Goal: First call `memory_recall` to audit what we already hold on this module, "
            f"fill missing authoritative tables/constants/edge cases ({module['goal']}), "
            f"and cross-verify existing candidate/probationary playbooks from authoritative web sources via "
            f"`memory_lesson_outcome(item_id=..., outcome='success', session_id='{session_id}')` so they graduate."
        )
        topic_path = module.get("topic") or topic["slug"]
    elif focus_kind == "synthesis":
        mission = (
            f"DEEP SYNTHESIS & CROSS-VERIFICATION CYCLE (Cycle {cycle}):\n"
            f"Review what your {topic['name']} brain already knows, identify blind spots or weak playbooks, "
            f"research authoritative references on the web to cross-verify existing candidate/probationary playbooks, "
            f"record `memory_lesson_outcome(item_id=..., outcome='success', session_id='{session_id}')` for verified playbooks, "
            f"and synthesize high-value cross-cutting frameworks, derivations, or decision rules."
        )
        topic_path = f"{topic['slug']}/synthesis"
    else:
        assert module is not None
        mission = (
            f"CURRICULUM MODULE [{module['id']}]: {module['title']}\n"
            f"Topic Path: {module.get('topic', topic['slug'])}\n"
            f"Research Goal: {module['goal']}"
        )
        topic_path = module.get("topic") or topic["slug"]

    if curiosity_depth == "practical":
        if focus_kind == "curiosity":
            seed_rule = (
                "   - **Do NOT call `memory_curiosity_seed` during a curiosity cycle** "
                "(curiosity depth is capped at 1 hop from curriculum modules to prevent rabbit holes)."
            )
        else:
            seed_rule = (
                "   - Optionally use `memory_curiosity_seed` for at most **1** broad, practitioner-level follow-up "
                "question directly relevant to core execution (avoid hyper-narrow tangents)."
            )
    elif curiosity_depth == "deep":
        seed_rule = (
            "   - Use `memory_curiosity_seed` for at most **1** focused mechanistic follow-up question "
            "that advances the core topic."
        )
    else:
        seed_rule = (
            "   - Use `memory_curiosity_seed` to plant 1–2 deep foundational follow-up questions "
            "(unlimited depth — follow first-principles mechanisms, paradoxes, and open hypotheses wherever the science leads)."
        )

    return f"""You are training a specialized Locira Sub-Brain Plugin for **{topic['name']}**.
Persona: {persona}
Research Style: {research_profile} — {style_guidance}
Cycle: {cycle} | Session ID: {session_id} | Budget: ~{study_minutes:.1f} minutes.
{question_block}{scope_block}
{mission}
{lessons_block}
Research & Memory Training Protocol:
1. **Recall First**: Call `memory_recall` on your target subtopic so you do NOT duplicate notes already stored and so you build deeper, sharper knowledge.
2. **Search Authoritatively & Politely**: Run **3 to 6 targeted web searches** (`web_search` only — `ddgs` is search-only so do NOT call `web_extract`) targeting authoritative primary sources, peer-reviewed studies, technical standards, reference handbooks, or leading researchers. Do not spam dozens of searches.
3. **Think Deeply & Save Structured Knowledge**:
   - Use `memory_remember` (`permanent=false`, `topic="{topic_path}"`) for concrete, high-signal facts: verified principles, quantitative constants/ratios/equations, empirical benchmarks, competing hypotheses with evidence, or practical workflows.
   - Use `memory_remember` (`kind="warning"`, `permanent=false`, `topic="{topic['slug']}/warnings"`) for critical failure modes, edge-case hazards, methodological pitfalls, or debunked myths (stored in Amygdala).
   - Use `memory_lesson_add` (`scope="universal"`, `trigger_pattern=...`, `procedure_text=...`, `anti_pattern=...`) for reusable step-by-step analytical or practitioner playbooks.
   - When you verify an existing Candidate/Probationary playbook against authoritative sources during this cycle, call `memory_lesson_outcome(item_id=<id>, outcome="success", session_id="{session_id}")` so proven playbooks graduate through the Mastery Gate.
   - **Primary-Source arXiv / Equation Verification**: Never rely on 200-char web snippets for equations, cutoffs, author attributions, or statistical exclusions. When researching papers or arXiv IDs, run `python3 trainer/arxiv_reader.py <arxiv_id_or_query>` via terminal/script if available, or fetch the full abstract & HTML equations directly before graduating claims.
   - **Contradiction-Driven Playbook Supersession**: When a primary source contradicts an existing Candidate, Probationary, or Graduated/pinned playbook (wrong authors, wrong IR/UV cutoff or equation, wrong derivative sign like w_a, or overturned paper verdict), call `memory_lesson_outcome(item_id=<id>, outcome="failure", session_id="{session_id}", note="<primary citation + contradiction>")` AND record a corrected replacement playbook/fact rather than appending caveats beneath a stale pinned rule.
   - **Anti-Scalar-Flattening Schema**: Never collapse an evolving physical or mathematical model into a bare scalar snapshot (e.g., never flatten evolving w(z) into constant w = -0.93). Always record: primary_citation, ir_cutoff_or_domain_assumptions, uv_cutoff_or_free_parameters, governing_equation, snapshot_and_derivative_tuple (e.g. w_0, w_a), and taxonomy_class.
{seed_rule}
4. **Quality Standard**: Every saved memory must be self-contained, specific (exact values, mechanisms, conditions, citations/sources when known), and free of fluff.
5. End with a concise summary of what you researched, saved, verified, and seeded.
"""


def run_hermes_study(
    *,
    hermes_bin: str,
    locira_bin: str,
    env: dict[str, str],
    workspace: Path | None,
    cwd: Path | None = None,
    hermes_home: Path,
    prompt: str,
    model: str,
    endpoint: str,
    reasoning: str,
    study_secs: int,
    max_turns: int,
    log_fn,
) -> dict[str, Any]:
    global _ACTIVE_PROC
    work_dir = cwd or workspace or hermes_home
    work_dir.mkdir(parents=True, exist_ok=True)
    qfile = work_dir / ".trainer_prompt.txt"
    qfile.write_text(prompt, encoding="utf-8")

    cmd = [
        hermes_bin,
        "chat",
        "-Q",
        "--oneshot",
        "--yolo",
        "--in",
        str(work_dir),
        "--model",
        model,
        "--provider",
        "custom",
        "--base-url",
        endpoint,
        "--api-key",
        "local",
        "--reasoning",
        reasoning,
        "--max-turns",
        str(max_turns),
        "--run-budget",
        str(study_secs),
        "--query-file",
        str(qfile),
    ]

    before_rowid = get_hermes_max_rowid(hermes_home)
    t0 = time.perf_counter()
    timed_out = False
    stdout_text = ""
    stderr_text = ""
    rc = -1
    try:
        proc = subprocess.Popen(
            cmd,
            cwd=str(work_dir),
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            start_new_session=True,
        )
        _ACTIVE_PROC = proc
        try:
            stdout_text, stderr_text = proc.communicate(timeout=study_secs + 90)
            rc = proc.returncode
        except subprocess.TimeoutExpired:
            timed_out = True
            log_fn(f"Hermes study reached timeout ({study_secs + 90}s); terminating process group.")
            try:
                os.killpg(proc.pid, signal.SIGTERM)
                stdout_text, stderr_text = proc.communicate(timeout=10)
            except Exception:
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except Exception:
                    pass
    finally:
        _ACTIVE_PROC = None
        if qfile.exists():
            qfile.unlink(missing_ok=True)

    elapsed_s = time.perf_counter() - t0
    usage = read_hermes_usage_since(hermes_home, before_rowid, elapsed_s)
    return {
        "returncode": rc,
        "timed_out": timed_out,
        "elapsed_s": round(elapsed_s, 1),
        "usage": usage,
        "stdout_tail": (stdout_text or "")[-1200:],
        "stderr_tail": (stderr_text or "")[-600:],
    }


_HARNESS_ERR_RE = re.compile(
    r"(backend_error|unexpected argument|not supported|tool [a-z0-9_]+ failed|Error executing tool|extract_backend|unknown tool)",
    re.IGNORECASE,
)


def snapshot_hermes_logs(hermes_home: Path) -> dict[str, int]:
    """Capture current byte offsets of Hermes log files before a study cycle."""
    logs_dir = hermes_home / "logs"
    offsets: dict[str, int] = {}
    if not logs_dir.is_dir():
        return offsets
    for p in logs_dir.glob("*.log"):
        try:
            offsets[str(p)] = p.stat().st_size
        except OSError:
            pass
    return offsets


def capture_harness_errors_to_main_brain(
    *,
    hermes_home: Path,
    before_offsets: dict[str, int],
    locira_bin: str,
    main_home: Path,
    brain_dir: Path,
    models_dir: Path | None,
    state: dict[str, Any],
    cycle: int,
    slug: str,
    write_main_brain: bool,
    log_fn,
) -> int:
    """Record novel recurring Hermes/tool failure caveats cleanly (only touching Main Brain if auto_plug)."""
    logs_dir = hermes_home / "logs"
    if not logs_dir.is_dir():
        return 0
    seen_sigs: set[str] = set(state.get("logged_harness_errors") or [])
    saved = 0
    local_err_log = brain_dir / "harness_errors.log"
    for p in sorted(logs_dir.glob("*.log")):
        start_off = before_offsets.get(str(p), 0)
        try:
            size = p.stat().st_size
            if size <= start_off:
                continue
            with p.open("rb") as f:
                f.seek(start_off)
                chunk = f.read(min(size - start_off, 262_144)).decode("utf-8", errors="replace")
        except OSError:
            continue
        for raw_line in chunk.splitlines():
            line = raw_line.strip()
            if not line or not _HARNESS_ERR_RE.search(line):
                continue
            norm = re.sub(r"\b\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}[^\s]*", "", line)
            norm = re.sub(r"\b\d+\b", "#", norm).strip()
            sig = " ".join(norm.lower().split())[:140]
            if not sig or sig in seen_sigs:
                continue
            seen_sigs.add(sig)
            try:
                with local_err_log.open("a", encoding="utf-8") as ef:
                    ef.write(f"[{utc_now()}] [c{cycle}] {p.name}: {line[:500]}\n")
            except OSError:
                pass
            if write_main_brain:
                title = f"Hermes harness tool error ({slug} c{cycle}): {sig[:72]}"
                content = (
                    f"Observed during isolated trainer run ({slug}, cycle #{cycle}) in {p.name}: "
                    f"{line[:500]}"
                )
                try:
                    run_locira(
                        locira_bin,
                        [
                            "remember",
                            "--permanent",
                            "--kind",
                            "warning",
                            "--topic",
                            "harnesses/hermes",
                            "--title",
                            title,
                            "--content",
                            content,
                        ],
                        locira_home=main_home,
                        workspace=None,
                        models_dir=models_dir,
                        timeout=30,
                    )
                    saved += 1
                except Exception as exc:
                    log_fn(f"Warning saving harness error to Main Brain: {exc}")
            if saved >= 3:
                break
        if saved >= 3:
            break
    state["logged_harness_errors"] = list(seen_sigs)[-200:]
    if saved:
        log_fn(f"Captured {saved} novel harness/tool warning(s) into Main Permanent Brain.")
    return saved


def normalize_poke_key(poke: dict[str, Any]) -> str:
    return " ".join(str(poke.get("title") or "").strip().lower().split())[:64]


_CURIOSITY_STOPWORDS = frozenset({
    "research", "seed", "what", "when", "where", "which", "does", "with", "from",
    "that", "this", "have", "into", "over", "under", "about", "exact", "between",
    "much", "many", "more", "than", "how", "why", "most", "best", "food", "cooking",
})


def _curiosity_tokens(text: str) -> set[str]:
    return {
        tok
        for tok in re.split(r"[^a-z0-9]+", text.lower())
        if len(tok) >= 4 and tok not in _CURIOSITY_STOPWORDS
    }


def _jaccard(a: set[str], b: set[str]) -> float:
    if not a or not b:
        return 0.0
    union = len(a | b)
    return (len(a & b) / union) if union else 0.0


def estimate_poke_recall_density(
    locira_bin: str,
    poke: dict[str, Any],
    *,
    locira_home: Path,
    workspace: Path | None,
    models_dir: Path,
) -> tuple[int, float]:
    """Probe how saturated the brain already is around a curiosity poke via CPU recall."""
    title = str(poke.get("title") or "").strip()
    body = str(poke.get("body") or "").strip()
    query = f"{title} {body[:140]}".strip()[:200]
    if not query:
        return (0, 0.0)
    try:
        brief = run_locira(
            locira_bin,
            ["recall", query, "--budget", "600"],
            locira_home=locira_home,
            workspace=workspace,
            models_dir=models_dir,
            timeout=30,
        )
    except Exception:
        return (0, 0.0)
    memories = brief.get("memories") or []
    scores: list[float] = []
    for m in memories:
        if not isinstance(m, dict):
            continue
        m_title = str(m.get("title") or "")
        if m_title.startswith("Research seed:"):
            continue
        scores.append(float(m.get("score") or 0.0))
    if not scores:
        return (0, 0.0)
    dense_hits = sum(1 for s in scores if s >= 0.55)
    top3_mean = sum(scores[:3]) / min(len(scores), 3)
    return (dense_hits, top3_mean)


def pick_best_curiosity_poke(
    pokes: list[dict[str, Any]],
    recent_texts: list[str],
    depth: str,
    density_fn: Callable[[dict[str, Any]], tuple[int, float]] | None = None,
) -> dict[str, Any] | None:
    """Select the next curiosity poke according to depth ('practical'|'deep'|'unlimited') and density."""
    if not pokes:
        return None

    def _density_penalty(poke: dict[str, Any], idx: int) -> float:
        if density_fn is None or idx >= 6:
            return 0.0
        try:
            dense_hits, top3_mean = density_fn(poke)
            return round(0.12 * float(dense_hits) + 0.50 * float(top3_mean), 4)
        except Exception:
            return 0.0

    if depth == "unlimited":
        if density_fn is None:
            return pokes[0]
        ranked = [
            (_density_penalty(p, idx), int(p.get("id", 0)), p)
            for idx, p in enumerate(pokes)
        ]
        ranked.sort(key=lambda item: (item[0], item[1]))
        return ranked[0][2]

    recent8 = [_curiosity_tokens(t) for t in recent_texts[-8:]]
    recent3 = recent8[-3:]
    filtered: list[tuple[float, int, dict[str, Any]]] = []
    for p in pokes:
        blob = f"{p.get('title') or ''} {p.get('body') or ''}"
        toks = _curiosity_tokens(blob)
        ov3 = max((_jaccard(toks, prev) for prev in recent3), default=0.0)
        if depth == "practical" and ov3 >= 0.30:
            continue
        ov8 = max((_jaccard(toks, prev) for prev in recent8), default=0.0)
        filtered.append((ov8, int(p.get("id", 0)), p))

    if not filtered:
        return None
    scored = [
        (round(ov8 + _density_penalty(p, idx), 4), pid, p)
        for idx, (ov8, pid, p) in enumerate(filtered)
    ]
    scored.sort(key=lambda item: (item[0], item[1]))
    return scored[0][2]


def load_state(state_path: Path) -> dict[str, Any]:
    data: dict[str, Any] = {}
    if state_path.is_file():
        try:
            loaded = json.loads(state_path.read_text(encoding="utf-8"))
            if isinstance(loaded, dict):
                data = loaded
        except Exception:
            pass
    data.setdefault("cycle", 0)
    data.setdefault("covered_modules", [])
    data.setdefault("total_study_secs", 0.0)
    data.setdefault("history", [])
    data.setdefault("poke_attempts", {})
    data.setdefault("skipped_pokes", [])
    data.setdefault("recent_curiosity_keys", [])
    data.setdefault("recent_curiosity_texts", [])
    data.setdefault("module_pass_counts", {})
    data.setdefault("logged_harness_errors", [])
    return data


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    ap = argparse.ArgumentParser(
        description="Simple Standalone Overnight Brain Trainer: researches a question/topic, sleeps, exports .ctxpack, and plugs in when requested."
    )
    ap.add_argument("topic", nargs="?", default=None, help="Topic name or slug (e.g. food) or path to topic JSON")
    ap.add_argument("--topic", dest="topic_opt", default=None, help="Topic name or slug (alternative flag)")
    ap.add_argument("--question", default="", help="Freeform research question/goal (researches web, builds curriculum, seeds curiosity, and trains)")
    ap.add_argument(
        "--research-profile",
        choices=["auto", "exact", "balanced", "creative", "frontier"],
        default="auto",
        help="Sampling & rigor preset: auto, exact (math/code), balanced (applied), creative (synthesis), frontier (cutting-edge theory)",
    )
    ap.add_argument("--temperature", type=float, default=None, help="Override study LLM temperature (0.0 to 2.0)")
    ap.add_argument("--top-p", type=float, default=None, help="Override study LLM top_p (0.05 to 1.0)")
    ap.add_argument("--top-k", type=int, default=None, help="Override study LLM top_k token cap (0 = model default, 1-500)")
    ap.add_argument("--sleep-temperature", type=float, default=None, help="Override Locira Sleep LLM temperature (0.0 to 1.5)")
    ap.add_argument("--rebuild-curriculum", action="store_true", help="Re-run Phase-0 research and regenerate topics/<slug>.json even if it exists")
    ap.add_argument("--plan-only", action="store_true", help="Run Phase-0 curriculum authoring, initialize isolated brain + initial seeds, and exit")
    ap.add_argument("--seed", action="append", default=[], help="Optional initial curiosity seed question (repeatable)")
    ap.add_argument("--model", default=DEFAULT_MODEL, help=f"Local model name (default: {DEFAULT_MODEL})")
    ap.add_argument("--endpoint", default=DEFAULT_ENDPOINT, help=f"OpenAI-compatible URL (default: {DEFAULT_ENDPOINT})")
    ap.add_argument("--reasoning", default=DEFAULT_REASONING, help=f"Hermes reasoning level (default: {DEFAULT_REASONING})")
    ap.add_argument(
        "--curiosity-depth",
        choices=["practical", "deep", "unlimited"],
        default=None,
        help="How deep curiosity dives: practical (1-hop, breadth-first), deep, or unlimited",
    )
    ap.add_argument("--study-minutes", type=float, default=DEFAULT_STUDY_MINUTES, help="Minutes per study cycle before sleep (default: 10)")
    ap.add_argument("--max-turns", type=int, default=DEFAULT_MAX_TURNS, help="Max Hermes turns per study cycle (default: 40)")
    ap.add_argument("--cooldown-secs", type=int, default=DEFAULT_COOLDOWN_SECS, help="Pause between cycles in seconds (default: 15)")
    ap.add_argument("--max-cycles", type=int, default=0, help="Stop after N cycles (0 = run continuously until shut down)")
    ap.add_argument("--schedule", default="", help="Optional local time window HH:MM-HH:MM (e.g. 22:00-07:00)")
    ap.add_argument("--plug-mode", choices=["sub-brain", "merge"], default="sub-brain", help="How to attach pack into Main Brain")
    ap.add_argument("--auto-plug", action="store_true", help="Also sync .ctxpack into Main Brain after each sleep cycle (default: standalone)")
    ap.add_argument("--no-auto-plug", action="store_true", help="Train standalone only (default)")
    ap.add_argument("--plug-only", action="store_true", help="Install an already-trained .ctxpack into Main Brain and exit")
    ap.add_argument("--main-locira-home", default=str(Path.home() / ".locira"), help="Main Locira home (default: ~/.locira)")
    ap.add_argument("--target-locira-home", default="", help="In-place retraining target LOCIRA_HOME directory")
    ap.add_argument("--target-workspace", default="", help="In-place retraining target workspace root (omit for profile/permanent store)")
    ap.add_argument("--daemon", action="store_true", help="Run detached in background and write trainer.pid")
    return ap.parse_args(argv)


def is_pid_alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
        return True
    except OSError:
        return False


def install_pack_into_main_brain(
    *,
    locira_bin: str,
    pack_path: Path,
    plug_mode: str,
    slug: str,
    tags_csv: str,
    summary: str,
    main_home: Path,
) -> dict[str, Any]:
    return run_locira(
        locira_bin,
        [
            "pack",
            "install",
            str(pack_path),
            "--mode",
            plug_mode,
            "--name",
            slug,
            "--tags",
            tags_csv,
            "--summary",
            summary,
            "--trust-pack",
        ],
        locira_home=main_home,
        workspace=None,
        models_dir=main_home / "models",
        timeout=300,
    )


def main() -> int:
    global _STOP_REQUESTED
    args = parse_args()
    question = (args.question or "").strip()
    raw_topic = (args.topic_opt or args.topic or "").strip()

    candidate_file = Path(raw_topic) if raw_topic else None
    if candidate_file is not None and candidate_file.is_file():
        loaded_meta = json.loads(candidate_file.read_text(encoding="utf-8"))
        slug = slugify(loaded_meta.get("slug") or candidate_file.stem)
    elif raw_topic and raw_topic != "__question__":
        slug = slugify(raw_topic)
    elif question:
        slug = slugify_question(question)
    else:
        raw_topic = "food"
        slug = "food"

    auto_plug = bool(args.auto_plug and not args.no_auto_plug)
    brain_dir = BRAINS_DIR / slug
    brain_dir.mkdir(parents=True, exist_ok=True)
    PACKS_DIR.mkdir(parents=True, exist_ok=True)
    pack_path = PACKS_DIR / f"{slug}.ctxpack"
    meta_path = PACKS_DIR / f"{slug}.meta.json"

    if args.plug_only:
        if not pack_path.is_file():
            print(f"Pack not found: {pack_path} (train '{slug}' first)", file=sys.stderr)
            return 1
        preset_path = candidate_file if (candidate_file and candidate_file.is_file()) else (TOPICS_DIR / f"{slug}.json")
        topic_meta = json.loads(preset_path.read_text(encoding="utf-8")) if preset_path.is_file() else {}
        tags_csv = ",".join(topic_meta.get("tags") or [slug])
        locira_bin = resolve_locira_bin()
        main_home = Path(os.path.expanduser(args.main_locira_home)).resolve()
        rep = install_pack_into_main_brain(
            locira_bin=locira_bin,
            pack_path=pack_path,
            plug_mode=args.plug_mode,
            slug=slug,
            tags_csv=tags_csv,
            summary=topic_meta.get("summary") or f"Trained sub-brain for {slug}",
            main_home=main_home,
        )
        print(json.dumps(rep, indent=2))
        return 0

    pid_file = brain_dir / "trainer.pid"
    log_file = brain_dir / "trainer.log"
    state_file = brain_dir / "state.json"

    if pid_file.is_file():
        try:
            old_pid = int(pid_file.read_text(encoding="utf-8").strip())
            if old_pid != os.getpid() and is_pid_alive(old_pid):
                print(f"Trainer for '{slug}' is already running (PID {old_pid}). Stop it first with ./trainer/stop.sh {slug}", file=sys.stderr)
                return 1
        except ValueError:
            pass

    if args.daemon:
        filtered_args = [a for a in sys.argv[1:] if a != "--daemon"]
        if not (args.topic_opt or args.topic) or raw_topic == "__question__":
            filtered_args.extend(["--topic", slug])
        child_argv = [sys.executable, str(Path(__file__).resolve()), *filtered_args]
        child_env = os.environ.copy()
        child_env["TRAINER_DAEMON_CHILD"] = "1"
        with log_file.open("a", encoding="utf-8") as lf:
            proc = subprocess.Popen(
                child_argv,
                cwd=str(REPO_DIR),
                env=child_env,
                stdout=lf,
                stderr=subprocess.STDOUT,
                stdin=subprocess.DEVNULL,
                start_new_session=True,
            )
        print(f"Started '{slug}' brain trainer in background (PID {proc.pid}).")
        print(f"  Log:   {log_file}")
        print(f"  Pack:  {PACKS_DIR / (slug + '.ctxpack')}")
        print(f"  Stop:  ./trainer/stop.sh {slug}")
        return 0

    def _handle_sig(signum, _frame):
        global _STOP_REQUESTED
        _STOP_REQUESTED = True
        if _ACTIVE_PROC is not None and _ACTIVE_PROC.poll() is None:
            try:
                os.killpg(_ACTIVE_PROC.pid, signal.SIGTERM)
            except Exception:
                pass

    signal.signal(signal.SIGINT, _handle_sig)
    signal.signal(signal.SIGTERM, _handle_sig)

    def log(msg: str) -> None:
        line = f"[{utc_now()}] [{slug}] {msg}"
        if not os.environ.get("TRAINER_DAEMON_CHILD"):
            print(line, flush=True)
        with log_file.open("a", encoding="utf-8") as f:
            f.write(line + "\n")

    atomic_write_text(pid_file, f"{os.getpid()}\n")
    try:
        locira_bin = resolve_locira_bin()
        hermes_bin = resolve_hermes_bin()
        main_home = Path(os.path.expanduser(args.main_locira_home)).resolve()

        topic = load_or_create_topic(
            raw_topic if raw_topic != "__question__" else slug,
            slug,
            args.endpoint,
            args.model,
            question=question,
            rebuild=bool(args.rebuild_curriculum),
            requested_profile=args.research_profile,
            hermes_bin=hermes_bin,
            brain_dir=brain_dir,
            log_fn=log,
        )
        tags_csv = ",".join(topic.get("tags") or [slug])
        eff = resolve_training_settings(args, topic)
        research_profile = eff["research_profile"]
        curiosity_depth = eff["curiosity_depth"]
        study_temp = eff["temperature"]
        study_top_p = eff["top_p"]
        study_top_k = eff["top_k"]
        sleep_temp = eff["sleep_temperature"]

        raw_t_home = (args.target_locira_home or topic.get("target_locira_home") or "").strip()
        raw_t_ws = (args.target_workspace or topic.get("target_workspace") or "").strip()
        in_place = bool(raw_t_home or topic.get("in_place"))
        target_locira_home = Path(os.path.expanduser(raw_t_home)).resolve() if raw_t_home else None
        target_workspace = Path(os.path.expanduser(raw_t_ws)).resolve() if raw_t_ws else None
        if in_place:
            auto_plug = False

        paths = setup_isolated_environment(
            locira_bin=locira_bin,
            topic=topic,
            brain_dir=brain_dir,
            main_locira_home=main_home,
            endpoint=args.endpoint,
            model=args.model,
            reasoning=args.reasoning,
            max_turns=args.max_turns,
            temperature=study_temp,
            top_p=study_top_p,
            top_k=study_top_k,
            sleep_temperature=sleep_temp,
            curiosity_depth=curiosity_depth,
            target_locira_home=target_locira_home,
            target_workspace=target_workspace,
            in_place=in_place,
        )
        locira_home = paths["locira_home"]
        workspace = paths["workspace"]
        cwd = paths["cwd"]
        hermes_home = paths["hermes_home"]
        models_dir = paths["models_dir"]
        env = locira_env(
            locira_home=locira_home,
            workspace=workspace,
            hermes_home=hermes_home,
            models_dir=models_dir,
        )
        if in_place:
            log(f"IN-PLACE RETRAINING active -> LOCIRA_HOME={locira_home} workspace={workspace or '(permanent store directly)'}")
        # Ensure any prior isolated gateway picks up updated config.yaml
        stop_isolated_hermes_gateway(hermes_bin, hermes_home, env)

        state = load_state(state_file)
        state["active_settings"] = {
            "question": str(topic.get("question") or question),
            "research_profile": research_profile,
            "curiosity_depth": curiosity_depth,
            "temperature": study_temp,
            "top_p": study_top_p,
            "top_k": study_top_k,
            "sleep_temperature": sleep_temp,
            "reasoning": args.reasoning,
            "model": args.model,
        }
        atomic_write_json(state_file, state)

        plant_initial_seeds(
            locira_bin=locira_bin,
            topic=topic,
            locira_home=locira_home,
            workspace=workspace,
            models_dir=models_dir,
            state=state,
            state_file=state_file,
            log_fn=log,
            extra_seeds=list(args.seed or []),
        )

        modules: list[dict[str, Any]] = topic.get("modules") or []
        study_secs = max(30, int(round(args.study_minutes * 60)))

        log(
            f"Brain Trainer online | topic='{topic['name']}' | profile={research_profile} | "
            f"T={study_temp}, top_p={study_top_p}, top_k={study_top_k}, sleep_T={sleep_temp} | depth={curiosity_depth} | "
            f"model={args.model} | reasoning={args.reasoning} | study={args.study_minutes:.1f}m | "
            f"auto_plug={auto_plug} | plug_mode={args.plug_mode}"
        )
        if topic.get("question"):
            log(f"Research Question: {topic['question']}")

        if args.plan_only:
            plan_summary = {
                "slug": slug,
                "name": topic.get("name"),
                "question": topic.get("question") or "",
                "topic_file": str(TOPICS_DIR / f"{slug}.json"),
                "research_profile": research_profile,
                "curiosity_depth": curiosity_depth,
                "temperature": study_temp,
                "top_p": study_top_p,
                "top_k": study_top_k,
                "sleep_temperature": sleep_temp,
                "modules_count": len(modules),
                "initial_seeds": topic.get("initial_seeds") or [],
            }
            log("Plan-only mode complete; curriculum generated and initial curiosity seeds planted.")
            if not os.environ.get("TRAINER_DAEMON_CHILD"):
                print(json.dumps(plan_summary, indent=2))
            return 0

        cycles_this_run = 0
        while not _STOP_REQUESTED:
            if args.max_cycles > 0 and cycles_this_run >= args.max_cycles:
                log(f"Reached --max-cycles={args.max_cycles}; exiting cleanly.")
                break

            allowed, wait_s = in_schedule_window(args.schedule)
            if not allowed:
                log(f"Outside schedule window '{args.schedule}'; waiting {wait_s}s...")
                for _ in range(wait_s):
                    if _STOP_REQUESTED:
                        break
                    time.sleep(1)
                continue

            cycles_this_run += 1
            state["cycle"] = int(state.get("cycle", 0)) + 1
            cycle = state["cycle"]
            session_id = f"trainer_{slug}_c{cycle}_{int(time.time())}"

            # Pick focus cleanly with dead-letter poke protection and multi-pass module revisits
            open_pokes = run_locira(
                locira_bin,
                ["poke", "list", "--status", "open"],
                locira_home=locira_home,
                workspace=workspace,
                models_dir=models_dir,
            )
            poke_list = open_pokes if isinstance(open_pokes, list) else []
            curiosity_pokes = [p for p in poke_list if p.get("kind") == "curiosity_gap"]

            skipped_pokes: set[int] = {int(x) for x in (state.get("skipped_pokes") or [])}
            poke_attempts: dict[str, int] = dict(state.get("poke_attempts") or {})
            recent_c_keys: list[str] = list(state.get("recent_curiosity_keys") or [])
            recent_c_texts: list[str] = list(state.get("recent_curiosity_texts") or [])
            non_dead_pokes = [
                p
                for p in curiosity_pokes
                if int(p.get("id", -1)) not in skipped_pokes
                and int(poke_attempts.get(str(p.get("id")), 0)) < 2
            ]
            fresh_pokes = [
                p for p in non_dead_pokes if normalize_poke_key(p) not in recent_c_keys[-3:]
            ]
            best_curiosity_poke = pick_best_curiosity_poke(
                fresh_pokes or non_dead_pokes,
                recent_c_texts,
                curiosity_depth,
                density_fn=lambda p: estimate_poke_recall_density(
                    locira_bin,
                    p,
                    locira_home=locira_home,
                    workspace=workspace,
                    models_dir=models_dir,
                ),
            )

            existing_lessons_raw = run_locira(
                locira_bin,
                ["lesson", "list"],
                locira_home=locira_home,
                workspace=workspace,
                models_dir=models_dir,
            )
            existing_lessons = existing_lessons_raw if isinstance(existing_lessons_raw, list) else []

            covered = list(state.get("covered_modules") or [])
            module_passes: dict[str, int] = dict(state.get("module_pass_counts") or {})
            for cid in covered:
                module_passes.setdefault(cid, 1)
            uncovered = [m for m in modules if m["id"] not in covered]

            focus_kind = "module"
            chosen_module: dict[str, Any] | None = None
            chosen_poke: dict[str, Any] | None = None

            if uncovered:
                if best_curiosity_poke is not None and cycle % 2 == 0:
                    focus_kind = "curiosity"
                    chosen_poke = best_curiosity_poke
                else:
                    focus_kind = "module"
                    chosen_module = uncovered[0]
            else:
                slot = cycle % 3
                if slot == 1 and modules:
                    focus_kind = "module_verify"
                    chosen_module = min(
                        modules,
                        key=lambda m: int(module_passes.get(m["id"], 0)),
                    )
                elif slot == 2 and best_curiosity_poke is not None:
                    focus_kind = "curiosity"
                    chosen_poke = best_curiosity_poke
                elif slot == 2 and modules:
                    focus_kind = "module_verify"
                    chosen_module = min(
                        modules,
                        key=lambda m: int(module_passes.get(m["id"], 0)),
                    )
                else:
                    focus_kind = "synthesis"

            focus_label = (
                chosen_module["title"]
                if chosen_module
                else (chosen_poke.get("title") if chosen_poke else "Deep Synthesis & Verification")
            )
            log(f"Cycle #{cycle} START ({focus_kind}): {focus_label}")

            prompt = build_study_prompt(
                topic=topic,
                cycle=cycle,
                session_id=session_id,
                study_minutes=args.study_minutes,
                focus_kind=focus_kind,
                module=chosen_module,
                curiosity_poke=chosen_poke,
                existing_lessons=existing_lessons,
                curiosity_depth=curiosity_depth,
                research_profile=research_profile,
            )

            log_offsets_before = snapshot_hermes_logs(hermes_home)
            study_res = run_hermes_study(
                hermes_bin=hermes_bin,
                locira_bin=locira_bin,
                env=env,
                workspace=workspace,
                cwd=cwd,
                hermes_home=hermes_home,
                prompt=prompt,
                model=args.model,
                endpoint=args.endpoint,
                reasoning=args.reasoning,
                study_secs=study_secs,
                max_turns=args.max_turns,
                log_fn=log,
            )
            if chosen_module is not None:
                mid = chosen_module["id"]
                if mid not in covered:
                    covered.append(mid)
                    state["covered_modules"] = covered
                module_passes[mid] = int(module_passes.get(mid, 0)) + 1
                state["module_pass_counts"] = module_passes

            if chosen_poke is not None:
                pid = int(chosen_poke["id"])
                pkey = str(pid)
                poke_attempts[pkey] = int(poke_attempts.get(pkey, 0)) + 1
                state["poke_attempts"] = poke_attempts
                norm_ckey = normalize_poke_key(chosen_poke)
                if norm_ckey:
                    recent_c_keys.append(norm_ckey)
                    state["recent_curiosity_keys"] = recent_c_keys[-12:]
                recent_c_texts.append(f"{chosen_poke.get('title') or ''} {chosen_poke.get('body') or ''}")
                state["recent_curiosity_texts"] = recent_c_texts[-12:]
                resolve_failed = False
                try:
                    run_locira(
                        locira_bin,
                        [
                            "poke",
                            "resolve",
                            str(pid),
                            "--done",
                            "--note",
                            f"Researched in trainer cycle #{cycle}",
                        ],
                        locira_home=locira_home,
                        workspace=workspace,
                        models_dir=models_dir,
                    )
                except Exception as exc:
                    resolve_failed = True
                    log(f"Warning resolving poke #{pid}: {exc}")
                if resolve_failed or poke_attempts[pkey] >= 2:
                    if pid not in skipped_pokes:
                        skipped_pokes.add(pid)
                        state["skipped_pokes"] = sorted(skipped_pokes)
                        reason = "resolve error" if resolve_failed else "attempt cap reached"
                        log(f"Dead-lettered poke #{pid} ({reason}) so future cycles move on.")

            capture_harness_errors_to_main_brain(
                hermes_home=hermes_home,
                before_offsets=log_offsets_before,
                locira_bin=locira_bin,
                main_home=main_home,
                brain_dir=brain_dir,
                models_dir=models_dir,
                state=state,
                cycle=cycle,
                slug=slug,
                write_main_brain=auto_plug,
                log_fn=log,
            )

            u = study_res["usage"]
            log(
                f"Cycle #{cycle} STUDY DONE in {study_res['elapsed_s']}s "
                f"(rc={study_res['returncode']}, timed_out={study_res['timed_out']}, "
                f"turns={u['turns']}, tools={u['tool_calls']}, "
                f"out_tok={u['output_tokens']}, reason_tok={u['reasoning_tokens']})"
            )
            if study_res["returncode"] != 0 or u["turns"] == 0:
                if study_res.get("stderr_tail"):
                    log(f"Hermes stderr tail: {study_res['stderr_tail'].strip()}")
                if study_res.get("stdout_tail"):
                    log(f"Hermes stdout tail: {study_res['stdout_tail'].strip()}")

            if _STOP_REQUESTED:
                log("Stop requested after study phase; running final sleep & export before exit...")

            # Full Sleep Consolidation + Dreaming + RSI + Poke Scan
            t_sleep = time.perf_counter()
            sleep_rep = run_locira(
                locira_bin,
                ["sleep"],
                locira_home=locira_home,
                workspace=workspace,
                models_dir=models_dir,
                timeout=600,
            )
            rsi_rep: Any = {}
            try:
                rsi_rep = run_locira(
                    locira_bin,
                    ["rsi", "tune-recall", "--apply"],
                    locira_home=locira_home,
                    workspace=workspace,
                    models_dir=models_dir,
                    timeout=180,
                )
            except Exception as exc:
                rsi_rep = {"error": str(exc)}

            try:
                run_locira(
                    locira_bin,
                    ["poke", "scan"],
                    locira_home=locira_home,
                    workspace=workspace,
                    models_dir=models_dir,
                    timeout=120,
                )
            except Exception as exc:
                log(f"Warning during poke scan: {exc}")

            sleep_s = round(time.perf_counter() - t_sleep, 1)
            log(
                f"Cycle #{cycle} SLEEP DONE in {sleep_s}s: "
                f"llm_items={sleep_rep.get('llm_items_processed', 0)}, "
                f"llm_lessons={sleep_rep.get('llm_lessons_extracted', 0)}, "
                f"llm_facts={sleep_rep.get('llm_facts_extracted', 0)}, "
                f"graduated={sleep_rep.get('lessons_graduated', 0)}, "
                f"links_created={sleep_rep.get('links_created', 0)}, "
                f"dupes={sleep_rep.get('duplicates_merged', 0)}"
            )
            if sleep_rep.get("sleep_warning"):
                log(f"Sleep warning: {sleep_rep['sleep_warning']}")

            # Export .ctxpack plugin and optionally sync into Main Brain
            export_rep = run_locira(
                locira_bin,
                [
                    "pack",
                    "export",
                    str(pack_path),
                    "--pack-id",
                    slug,
                    "--domain",
                    slug,
                    "--summary",
                    topic.get("summary") or f"Trained sub-brain for {slug}",
                    "--tags",
                    tags_csv,
                    "--model",
                    args.model,
                ],
                locira_home=locira_home,
                workspace=workspace,
                models_dir=models_dir,
                timeout=120,
            )

            plug_rep: dict[str, Any] = {"skipped": True, "standalone": not auto_plug}
            if auto_plug:
                plug_rep = install_pack_into_main_brain(
                    locira_bin=locira_bin,
                    pack_path=pack_path,
                    plug_mode=args.plug_mode,
                    slug=slug,
                    tags_csv=tags_csv,
                    summary=topic.get("summary") or f"Trained sub-brain for {slug}",
                    main_home=main_home,
                )
                log(
                    f"Cycle #{cycle} SYNCED TO MAIN BRAIN ({args.plug_mode}): "
                    f"+{plug_rep.get('imported', 0)} new, "
                    f"{plug_rep.get('skipped', 0)} skipped, "
                    f"{plug_rep.get('reindexed', 0)} embedded"
                )
            else:
                log(
                    f"Cycle #{cycle} EXPORTED STANDALONE PACK: "
                    f"{pack_path.name} ({export_rep.get('item_count', 0)} items; run ./trainer/plug.sh {slug} when ready)"
                )

            doc = run_locira(
                locira_bin,
                ["doctor"],
                locira_home=locira_home,
                workspace=workspace,
                models_dir=models_dir,
                timeout=60,
            )
            stats = doc.get("stats") or {}
            coverage_health = {
                "topic_coverage_entropy": round(float(sleep_rep.get("topic_coverage_entropy", 1.0)), 4),
                "max_topic_share": round(float(sleep_rep.get("max_topic_share", 0.0)), 4),
                "top_topic_path": sleep_rep.get("top_topic_path"),
            }

            meta = {
                "slug": slug,
                "name": topic["name"],
                "question": topic.get("question") or "",
                "summary": topic.get("summary"),
                "tags": topic.get("tags") or [slug],
                "model": args.model,
                "reasoning": args.reasoning,
                "research_profile": research_profile,
                "temperature": study_temp,
                "top_p": study_top_p,
                "top_k": study_top_k,
                "sleep_temperature": sleep_temp,
                "curiosity_depth": curiosity_depth,
                "cycle": cycle,
                "updated_at": utc_now(),
                "pack_path": str(pack_path),
                "sha256": export_rep.get("sha256"),
                "item_count": export_rep.get("item_count"),
                "stats": stats,
                "coverage_health": coverage_health,
                "plug_mode": args.plug_mode if auto_plug else None,
            }
            atomic_write_json(meta_path, meta)

            state["total_study_secs"] = round(float(state.get("total_study_secs", 0.0)) + study_res["elapsed_s"], 1)
            state["last_updated"] = utc_now()
            state["last_stats"] = stats
            state["coverage_health"] = coverage_health
            state["last_plug"] = plug_rep
            hist = list(state.get("history") or [])
            hist.append(
                {
                    "cycle": cycle,
                    "timestamp": utc_now(),
                    "focus_kind": focus_kind,
                    "focus": focus_label,
                    "study_s": study_res["elapsed_s"],
                    "sleep_s": sleep_s,
                    "turns": u["turns"],
                    "tool_calls": u["tool_calls"],
                    "output_tokens": u["output_tokens"],
                    "reasoning_tokens": u["reasoning_tokens"],
                    "pack_items": export_rep.get("item_count", 0),
                    "plug_imported": plug_rep.get("imported", 0),
                }
            )
            state["history"] = hist[-50:]
            atomic_write_json(state_file, state)

            if _STOP_REQUESTED:
                break
            if args.max_cycles > 0 and cycles_this_run >= args.max_cycles:
                break
            if args.cooldown_secs > 0:
                for _ in range(args.cooldown_secs):
                    if _STOP_REQUESTED:
                        break
                    time.sleep(1)

        log("Trainer shut down cleanly.")
        return 0
    finally:
        if "hermes_bin" in locals() and "hermes_home" in locals() and "env" in locals():
            stop_isolated_hermes_gateway(hermes_bin, hermes_home, env)
        if pid_file.is_file():
            try:
                if int(pid_file.read_text(encoding="utf-8").strip()) == os.getpid():
                    pid_file.unlink(missing_ok=True)
            except Exception:
                pid_file.unlink(missing_ok=True)


if __name__ == "__main__":
    raise SystemExit(main())
