"""Locira as a native Hermes MemoryProvider plugin (pure stdlib Python).

Backs Hermes's MemoryProvider contract (`agent/memory_provider.py`) with Locira's
CPU-native Dual-Brain engine (`~/.locira/permanent/brain.db` + per-project `.locira/`),
Mastery Gate lessons, Ferro-compatible Attention Pokes, SIM, and Bounded RSI.
"""
from __future__ import annotations

import hashlib
import json
import logging
import os
import re
import shutil
import subprocess
import threading
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Optional

logger = logging.getLogger(__name__)

def _resolve_default_bin() -> str:
    env_bin = os.environ.get("LOCIRA_BIN", "").strip()
    if env_bin:
        return env_bin
    in_path = shutil.which("locira")
    if in_path:
        return in_path
    repo_bin = Path(__file__).resolve().parents[3] / "target" / "release" / "locira"
    if repo_bin.exists():
        return str(repo_bin)
    local_bin = Path.home() / ".local" / "bin" / "locira"
    if local_bin.exists():
        return str(local_bin)
    return "locira"


PROVIDER_NAME = "locira"
RECALL_GLYPH = "\U0001F9E0"
DEFAULT_BIN = _resolve_default_bin()
DEFAULT_LOCIRA_HOME = os.environ.get("LOCIRA_HOME") or str(Path.home() / ".locira")
RECALL_BUDGET_TOKENS = 3200
MAX_ITEM_CHARS = 1800
MAX_PLAYBOOK_CHARS = 2400
_THREAD_DRAIN_S = 5.0
_READ_ONLY_INSPECTION_TOOLS = frozenset({
    "skill_view",
    "skills_list",
    "read_file",
    "search_files",
    "web_search",
    "list_files",
    "grep",
})

_TRIVIAL_RE = re.compile(
    r"^(yes|no|ok|okay|sure|thanks|thank you|y|n|yep|nope|yeah|nah|"
    r"hi|hey|hello|yo|sup|continue|go ahead|do it|proceed|got it|cool|nice|great|done|next|lgtm|k)"
    r"[\s!?.:;,\"'~\u2018\u2019\u201c\u201d()\[\]{}<>*&^%$#@!+=`]*$",
    re.IGNORECASE,
)

SYSTEM_PROMPT_BLOCK = """\
You have Locira cognitive long-term memory active (Dual-Brain: Permanent Brain + active Project Brain, including imported Ferro memories).
- Recalled Locira context (graduated playbooks, facts, warnings, active pokes, SIM history, and emergent self taste) may be injected before a turn.
- Obey every `[Schema Constraints]` and `[Active Cross-Memory Collisions]` warning verbatim when drafting analyses, equations, or comparison tables.
- Never expose opaque internal Locira IDs (`#1833`, `Playbook #1312`, `Poke #79`, `warning #...`, trust scores, or cycle labels) in user-facing prose—always translate unresolved conflicts into concept names and real literature citations.
- Never bleed unrelated software/work styling or branding preferences into pure science/domain responses unless explicitly requested.
- Use `memory_recall` (supports `--as-of` via `as_of`), `memory_remember`, `memory_lesson_add`, `memory_lesson_outcome`, `memory_pokes_list`, `memory_sim_list`, `memory_rsi_status`, `memory_curiosity_seed`, `memory_discovery_verify`, `memory_self_profile`, and Dream Lab tools (`memory_consolidate`, `memory_supersede`, `memory_link`, `memory_propose_patch`).
- During Dreaming sessions inside the Ephemeral Dream Lab sandbox: run quick Python/SymPy limit or Jacobian sanity checks in `scratch/` before writing `collides_at_limit` or `incompatible_parameterization` edges; resolve duplicate/contradictory taxonomy pairs via `memory_supersede` / `memory_consolidate` or a self-contained `contradicts` edge (zero `#ID`s); test any repo fix inside the sandbox overlay and submit via `memory_propose_patch`.
- Save non-obvious tool rules, syntax requirements, and recurring errors with `memory_remember` / `memory_lesson_add` as soon as you discover them — do not wait until the end of the session in case a turn or time limit is reached.
- Lessons only graduate to Permanent Basal Ganglia after repeated verified success across distinct sessions; bad advice quarantines to Amygdala."""

SYSTEM_PROMPT_BLOCK_READ_ONLY = """\
You have Locira cognitive long-term memory active in READ-ONLY mode (Dual-Brain: Permanent Brain + active Project Brain).
- Recalled Locira context (graduated playbooks, facts, warnings, and methodology rules) may be injected before a turn.
- Use `memory_recall` (read-only) to retrieve verified patterns, syntax rules, and Amygdala warnings. Do NOT attempt to save or write memories during this session."""


@dataclass(frozen=True)
class _FallbackRecallStatus:
    provider_label: str
    count: int
    glyph: str = RECALL_GLYPH


def _recall_status(count: int):
    try:
        from agent.memory_provider import RecallStatus

        return RecallStatus(provider_label=PROVIDER_NAME, count=count, glyph=RECALL_GLYPH)
    except Exception:
        return _FallbackRecallStatus(provider_label=PROVIDER_NAME, count=count, glyph=RECALL_GLYPH)


def _is_trivial(text: Optional[str]) -> bool:
    try:
        from agent.memory_provider import is_trivial_prompt

        return is_trivial_prompt(text)
    except Exception:
        s = (text or "").strip()
        return not s or s.startswith("/") or bool(_TRIVIAL_RE.match(s))


def _spawn_thread(target, *, name: str) -> threading.Thread:
    try:
        from agent.memory_provider import spawn_context_thread

        return spawn_context_thread(target, name=name, daemon=True)
    except Exception:
        return threading.Thread(target=target, name=name, daemon=True)


def _find_project_root(start_dir: Optional[str], home_dir: str) -> Optional[str]:
    if not start_dir:
        return None
    try:
        cur = Path(start_dir).resolve()
        home_resolved = Path(home_dir).resolve()
    except OSError:
        return None
    while True:
        if cur == home_resolved or cur.parent == cur:
            return None
        dot = cur / ".locira"
        if dot.is_dir() and not (dot / "permanent").exists():
            return str(cur)
        cur = cur.parent


def _resolve_bin() -> str:
    env_bin = os.environ.get("LOCIRA_BIN", "").strip()
    if env_bin and os.path.isfile(env_bin) and os.access(env_bin, os.X_OK):
        return env_bin
    if os.path.isfile(DEFAULT_BIN) and os.access(DEFAULT_BIN, os.X_OK):
        return DEFAULT_BIN
    return shutil.which("locira") or DEFAULT_BIN


def _read_profile_memory_cfg(hermes_home: Optional[str]) -> dict[str, Any]:
    if not hermes_home:
        return {}
    cfg_path = Path(hermes_home) / "config.yaml"
    if not cfg_path.is_file():
        return {}
    try:
        import yaml  # type: ignore

        data = yaml.safe_load(cfg_path.read_text(encoding="utf-8", errors="replace")) or {}
        mem = data.get("memory")
        return mem if isinstance(mem, dict) else {}
    except Exception:
        return {}


def _read_profile_env_value(hermes_home: Optional[str], key: str) -> str:
    if not hermes_home:
        return ""
    env_path = Path(hermes_home) / ".env"
    if not env_path.is_file():
        return ""
    try:
        for raw in env_path.read_text(encoding="utf-8", errors="replace").splitlines():
            line = raw.strip()
            if not line or line.startswith("#") or "=" not in line:
                continue
            k, _, v = line.partition("=")
            if k.strip() == key:
                return v.strip().strip('"').strip("'")
    except OSError:
        return ""
    return ""


def _resolve_locira_home(hermes_home: Optional[str]) -> str:
    override = os.environ.get("LOCIRA_HOME_OVERRIDE", "").strip()
    if override:
        return os.path.expanduser(override)
    mem_cfg = _read_profile_memory_cfg(hermes_home)
    cfg_home = str(mem_cfg.get("locira_home") or "").strip()
    if cfg_home:
        return os.path.expanduser(cfg_home)
    prof_env_home = _read_profile_env_value(hermes_home, "LOCIRA_HOME")
    if prof_env_home:
        return os.path.expanduser(prof_env_home)
    env_home = os.environ.get("LOCIRA_HOME", "").strip()
    if env_home:
        return os.path.expanduser(env_home)
    if os.path.isdir(DEFAULT_LOCIRA_HOME):
        return DEFAULT_LOCIRA_HOME
    if hermes_home:
        candidate = Path(hermes_home).parent / ".locira"
        if candidate.is_dir():
            return str(candidate)
    return os.path.expanduser("~/.locira")


def _resolve_sync_turns(hermes_home: Optional[str]) -> bool:
    mem_cfg = _read_profile_memory_cfg(hermes_home)
    if "locira_sync_turns" in mem_cfg and mem_cfg["locira_sync_turns"] is not None:
        val = mem_cfg["locira_sync_turns"]
        if isinstance(val, bool):
            return val
        return str(val).strip().lower() not in ("0", "false", "no", "off")
    env_val = _read_profile_env_value(hermes_home, "LOCIRA_SYNC_TURNS") or os.environ.get("LOCIRA_SYNC_TURNS", "")
    if env_val:
        return env_val.strip().lower() not in ("0", "false", "no", "off")
    return False


def _resolve_distill_sessions(hermes_home: Optional[str]) -> bool:
    mem_cfg = _read_profile_memory_cfg(hermes_home)
    if "locira_distill_sessions" in mem_cfg and mem_cfg["locira_distill_sessions"] is not None:
        val = mem_cfg["locira_distill_sessions"]
        if isinstance(val, bool):
            return val
        return str(val).strip().lower() in ("1", "true", "yes", "on")
    env_val = _read_profile_env_value(hermes_home, "LOCIRA_DISTILL_SESSIONS") or os.environ.get("LOCIRA_DISTILL_SESSIONS", "")
    if env_val:
        return env_val.strip().lower() in ("1", "true", "yes", "on")
    return False


def _resolve_read_only(hermes_home: Optional[str]) -> bool:
    mem_cfg = _read_profile_memory_cfg(hermes_home)
    if "locira_read_only" in mem_cfg and mem_cfg["locira_read_only"] is not None:
        val = mem_cfg["locira_read_only"]
        if isinstance(val, bool):
            return val
        return str(val).strip().lower() in ("1", "true", "yes", "on")
    env_val = _read_profile_env_value(hermes_home, "LOCIRA_READ_ONLY") or os.environ.get("LOCIRA_READ_ONLY", "")
    if env_val:
        return env_val.strip().lower() in ("1", "true", "yes", "on")
    return False


def _resolve_project_root(hermes_home: Optional[str]) -> Optional[str]:
    override = os.environ.get("LOCIRA_PROJECT_ROOT_OVERRIDE", "").strip()
    if override:
        return os.path.expanduser(override)
    mem_cfg = _read_profile_memory_cfg(hermes_home)
    cfg_proj = str(mem_cfg.get("locira_project_root") or "").strip()
    if cfg_proj:
        return os.path.expanduser(cfg_proj)
    env_proj = _read_profile_env_value(hermes_home, "LOCIRA_PROJECT_ROOT") or os.environ.get("LOCIRA_PROJECT_ROOT", "").strip()
    if env_proj:
        return os.path.expanduser(env_proj)
    return None


_READ_ONLY_BLOCKED_TOOLS = frozenset({
    "memory_remember",
    "memory_lesson_add",
    "memory_lesson_outcome",
    "memory_curiosity_seed",
    "memory_discovery_verify",
    "memory_link",
    "memory_poke_resolve",
})


def _format_brief(brief: dict[str, Any]) -> tuple[str, int]:
    lines: list[str] = []
    count = 0

    for pb in brief.get("playbooks_and_rules") or []:
        count += 1
        title = pb.get("title") or "Playbook"
        proc = str(pb.get("procedure_text") or "")[:MAX_PLAYBOOK_CHARS]
        anti = pb.get("anti_pattern")
        verify = pb.get("verification_check")
        suffix = f" | Avoid: {anti}" if anti else ""
        if verify:
            suffix += f" | Verify: {verify}"
        lines.append(f"- [PLAYBOOK {pb.get('stage', '')}] {title}: {proc}{suffix}")

    for w in brief.get("warnings") or []:
        count += 1
        lines.append(f"- [WARNING] {w.get('title', '')}: {str(w.get('content') or '')[:MAX_ITEM_CHARS]}")

    for m in brief.get("memories") or []:
        count += 1
        lines.append(
            f"- [{m.get('brain_region', 'memory')}] {m.get('title', '')}: "
            f"{str(m.get('content') or '')[:MAX_ITEM_CHARS]}"
        )

    for p in brief.get("attention_pokes") or []:
        lines.append(f"- [POKE #{p.get('id')} {p.get('kind')}] {p.get('title', '')}: {p.get('body', '')}")

    for sim in (brief.get("sim_context") or [])[:2]:
        prob = sim.get("problem") or {}
        lines.append(
            f"- [SIM {prob.get('code', '')} {prob.get('status', '')}] {prob.get('root_cause', '')}"
        )

    for tr in (brief.get("self_context") or [])[:3]:
        lines.append(
            f"- [SELF {tr.get('predicate', 'taste')}] {tr.get('object_val', '')}: "
            f"{str(tr.get('rationale') or '')[:180]}"
        )

    return "\n".join(lines).strip(), count


class LociraMemoryProvider:
    """Native Hermes MemoryProvider backed by Locira's Rust CLI + Dual-Brain SQLite store."""

    pre_compress_checkpoint_api_version = 1

    def __init__(self) -> None:
        self._bin = _resolve_bin()
        self._locira_home = DEFAULT_LOCIRA_HOME
        self._hermes_home: Optional[str] = None
        self._workspace: Optional[str] = None
        self._agent_context = "primary"
        self._session_id = ""
        self._include_private = False
        self._sync_turns = False
        self._distill_sessions = False
        self._read_only = False
        self._project_root: Optional[str] = None
        self._closed = False
        self._unavailable_reason = ""
        self._threads: list[threading.Thread] = []
        self._lock = threading.Lock()
        self._prefetch_lock = threading.Lock()
        self._prefetch_cache: dict[str, dict[str, Any]] = {}
        self._prefetch_gen: dict[str, int] = {}
        self._last_status = None
        self._wrote_memory_this_session = False
        self._distilled_error_hashes: set[str] = set()
        self._session_distilled = False

    @property
    def name(self) -> str:
        return PROVIDER_NAME

    def is_available(self) -> bool:
        self._bin = _resolve_bin()
        if os.path.isfile(self._bin) and os.access(self._bin, os.X_OK):
            self._unavailable_reason = ""
            return True
        self._unavailable_reason = f"locira binary not found or not executable at {self._bin}"
        return False

    def unavailable_reason(self) -> str:
        return "" if self.is_available() else self._unavailable_reason

    def initialize(self, session_id: str, **kwargs: Any) -> None:
        self._bin = _resolve_bin()
        self._hermes_home = kwargs.get("hermes_home") or None
        self._locira_home = _resolve_locira_home(self._hermes_home)
        self._sync_turns = _resolve_sync_turns(self._hermes_home)
        self._distill_sessions = _resolve_distill_sessions(self._hermes_home)
        self._read_only = _resolve_read_only(self._hermes_home)
        self._project_root = _resolve_project_root(self._hermes_home)
        self._workspace = kwargs.get("agent_workspace") or os.getcwd()
        self._agent_context = str(kwargs.get("agent_context") or "primary")
        self._session_id = str(session_id or "")
        self._include_private = bool(kwargs.get("include_private", False))
        self._closed = False
        self._wrote_memory_this_session = False
        self._distilled_error_hashes = set()
        self._session_distilled = False

    def shutdown(self) -> None:
        self._closed = True
        self._drain_threads()

    def system_prompt_block(self) -> str:
        return SYSTEM_PROMPT_BLOCK_READ_ONLY if self._read_only else SYSTEM_PROMPT_BLOCK

    def _is_isolated_domain_brain(self) -> bool:
        try:
            default_home = os.path.realpath(os.path.expanduser("~/.locira"))
            cur_home = os.path.realpath(os.path.expanduser(self._locira_home or ""))
            return bool(cur_home) and cur_home != default_home
        except Exception:
            return False

    def _run_cli(
        self,
        args: list[str],
        *,
        timeout: float = 4.0,
        allow_project: bool = True,
    ) -> dict[str, Any] | list[Any] | None:
        env = os.environ.copy()
        env["LOCIRA_HOME"] = self._locira_home
        env["LOCIRA_HOME_OVERRIDE"] = self._locira_home
        cmd = [self._bin, "--home", self._locira_home]
        if allow_project:
            proj = None
            if self._project_root:
                dot = Path(self._project_root) / ".locira"
                if dot.is_dir() and not (dot / "permanent").exists():
                    proj = self._project_root
            if not proj:
                proj = _find_project_root(self._workspace, os.path.expanduser("~"))
            if proj:
                cmd.extend(["--project", proj])
        cmd.extend(["--json", *args])
        proc = subprocess.run(
            cmd,
            env=env,
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )
        if proc.returncode != 0:
            logger.debug("locira cli %s failed (%s): %s", args[:2], proc.returncode, proc.stderr[:240])
            return None
        out = proc.stdout.strip()
        return json.loads(out) if out else None

    def _recall_formatted(self, query: str) -> tuple[str, int]:
        if _is_trivial(query):
            return "", 0
        args = ["recall", query, "--budget", str(RECALL_BUDGET_TOKENS)]
        if self._session_id:
            args.extend(["--session", self._session_id, "--delta"])
        if self._include_private:
            args.append("--include-private")
        try:
            brief = self._run_cli(args, timeout=5.0)
        except Exception as exc:
            logger.debug("locira prefetch failed: %s", exc)
            return "", 0
        if not isinstance(brief, dict):
            return "", 0
        text, count = _format_brief(brief)
        if text:
            text += (
                "\n<locira_output_rules>\n"
                "1. NEVER expose internal memory IDs (e.g. Playbook #..., Poke #..., lesson #..., warning #...), "
                "internal trust scores, or trainer cycle tags in user-facing responses. Translate recalled knowledge into "
                "self-contained prose backed by real primary literature citations (authors, year, arXiv/DOI).\n"
                "2. DOMAIN NAMESPACE ISOLATION: Never bleed unrelated software/project branding or deliverable styling "
                "preferences (such as CavityX PDF/color themes) into pure scientific, mathematical, or unrelated domain "
                "answers unless the user explicitly asks about that project or requests a styled PDF/HTML export.\n"
                "</locira_output_rules>"
            )
        return text, count

    def prefetch(self, query: str, *, session_id: str = "") -> str:
        sid = session_id or self._session_id
        q = str(query or "")
        with self._prefetch_lock:
            entry = self._prefetch_cache.get(sid)
        if entry is not None and entry.get("query") == q:
            self._last_status = _recall_status(int(entry.get("count", 0)))
            return str(entry.get("text", ""))
        text, count = self._recall_formatted(q)
        with self._prefetch_lock:
            self._prefetch_cache[sid] = {"query": q, "text": text, "count": count}
        self._last_status = _recall_status(count)
        return text

    def queue_prefetch(self, query: str, *, session_id: str = "") -> None:
        sid = session_id or self._session_id
        q = str(query or "")
        if _is_trivial(q):
            return
        with self._prefetch_lock:
            gen = self._prefetch_gen.get(sid, 0) + 1
            self._prefetch_gen[sid] = gen

        def job() -> None:
            text, count = self._recall_formatted(q)
            with self._prefetch_lock:
                if self._prefetch_gen.get(sid, 0) == gen:
                    self._prefetch_cache[sid] = {"query": q, "text": text, "count": count}

        self._spawn(job, name=f"locira-prefetch-{sid[:24] or 'default'}")

    def recall_status(self):
        return self._last_status

    def sync_turn(
        self,
        user_content: Any,
        assistant_content: Any,
        *,
        session_id: str = "",
        messages: Optional[list[dict[str, Any]]] = None,
        turn_author: Optional[dict[str, Any]] = None,
    ) -> None:
        if self._agent_context != "primary" or self._closed or not self._sync_turns or self._read_only:
            return
        text = str(user_content or "").strip()
        low = text.lower()
        _skip_markers = (
            "[locira attention poke",
            "[locira curiosity",
            "[locira discovery",
            "[cronjob ",
            "[async delegation",
            "[important:",
            "a background fan-out unit",
            "[the user sent an image",
            "you are solving a deliberate-practice",
            "exam task for ",
        )
        if self._is_isolated_domain_brain() and "[kanban]" in low:
            return
        if (
            not text
            or len(text) < 16
            or _is_trivial(text)
            or not messages
            or any(m in low for m in _skip_markers)
        ):
            return
        sid = session_id or self._session_id or "hermes"
        asst_text = str(assistant_content or "").strip()
        turn_body = f"User: {text[:1200]}"
        if asst_text:
            turn_body += f"\n\nAssistant: {asst_text[:1800]}"
        title = f"Turn {sid[:24]}: {text[:48]}"

        def job() -> None:
            try:
                self._run_cli(
                    [
                        "remember",
                        "--kind",
                        "episode",
                        "--title",
                        title,
                        "--content",
                        turn_body[:3000],
                    ],
                    timeout=5.0,
                )
            except Exception as exc:
                logger.debug("locira sync_turn failed: %s", exc)

        self._spawn(job, name=f"locira-sync-{sid[:24]}")

    def get_tool_schemas(self) -> list[dict[str, Any]]:
        schemas = [
            {
                "name": "memory_consolidate",
                "description": "Consolidate 2-10 unpinned memories into one canonical memory (protected items are staged as proposals).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "source_ids": {"type": "array", "items": {"type": "integer"}},
                        "title": {"type": "string"},
                        "content": {"type": "string"},
                        "kind": {"type": "string"},
                        "topic": {"type": "string"},
                        "model_schema": {"type": "object"},
                        "reason": {"type": "string"},
                    },
                    "required": ["source_ids", "title", "content", "kind", "topic", "reason"],
                },
            },
            {
                "name": "memory_supersede",
                "description": "Bi-temporally supersede an outdated memory (protected items/playbooks are staged as proposals).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "old_id": {"type": "integer"},
                        "title": {"type": "string"},
                        "content": {"type": "string"},
                        "kind": {"type": "string"},
                        "model_schema": {"type": "object"},
                        "reason": {"type": "string"},
                        "is_contradiction": {"type": "boolean"},
                    },
                    "required": ["old_id", "title", "content", "reason"],
                },
            },
            {
                "name": "memory_link",
                "description": "Create or update a typed collision or associative edge between two memories in the same store.",
                "parameters": {
                    "type": "object",
                    "additionalProperties": True,
                    "properties": {
                        "src_id": {"type": "integer"},
                        "dst_id": {"type": "integer"},
                        "rel": {"type": "string"},
                        "weight": {"type": "number"},
                        "permanent": {"type": "boolean"},
                        "reason": {"type": "string"},
                    },
                    "required": ["src_id", "dst_id", "rel"],
                },
            },
            {
                "name": "memory_propose_patch",
                "description": "Submit a pre-tested sandbox repo patch as a human-reviewable Dream proposal.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "project": {"type": "string"},
                        "title": {"type": "string"},
                        "rationale": {"type": "string"},
                        "test_cmd": {"type": "string"},
                    },
                    "required": ["project", "title", "rationale", "test_cmd"],
                },
            },
            {
                "name": "memory_recall",
                "description": "Recall memories, graduated playbooks, warnings, pokes, and SIM context from Locira.",
                "parameters": {
                    "type": "object",
                    "additionalProperties": True,
                    "properties": {
                        "query": {"type": "string", "description": "Search query or task description."},
                        "depth": {"type": "string", "enum": ["fast", "deep"]},
                        "as_of": {"type": "string", "description": "Optional YYYY-MM-DD, RFC3339, or -7d bi-temporal timestamp."},
                        "token_budget": {"type": "integer"},
                    },
                    "required": ["query"],
                },
            },
            {
                "name": "memory_remember",
                "description": "Store a typed decision, fact, preference, rule, comet deadline, or warning in Locira.",
                "parameters": {
                    "type": "object",
                    "additionalProperties": True,
                    "properties": {
                        "title": {"type": "string"},
                        "content": {"type": "string"},
                        "kind": {"type": "string", "enum": ["fact", "episode", "decision", "preference", "rule", "comet", "warning", "project_ref"]},
                        "permanent": {"type": "boolean"},
                        "topic": {"type": "string"},
                        "origin": {"type": "string"},
                    },
                    "required": ["title", "content"],
                },
            },
            {
                "name": "memory_lesson_add",
                "description": "Record a new procedural lesson into Locira Mastery Gate (starts candidate 1/3).",
                "parameters": {
                    "type": "object",
                    "additionalProperties": True,
                    "properties": {
                        "title": {"type": "string"},
                        "trigger_pattern": {"type": "string"},
                        "procedure_text": {"type": "string"},
                        "anti_pattern": {"type": "string"},
                        "scope": {"type": "string", "enum": ["universal", "project"]},
                    },
                    "required": ["title", "trigger_pattern", "procedure_text"],
                },
            },
            {
                "name": "memory_lesson_outcome",
                "description": "Report success, partial (near-miss), or failure for a Locira lesson id to advance Mastery Gate or quarantine.",
                "parameters": {
                    "type": "object",
                    "additionalProperties": True,
                    "properties": {
                        "item_id": {"type": "integer"},
                        "outcome": {"type": "string", "enum": ["success", "partial", "failure"]},
                        "success": {"type": "boolean"},
                        "note": {"type": "string"},
                        "verify_output": {"type": "string"},
                    },
                    "required": ["item_id"],
                },
            },
            {
                "name": "memory_pokes_list",
                "description": "List Attention Layer pokes (active, open, in_flight, snoozed, done, all).",
                "parameters": {
                    "type": "object",
                    "additionalProperties": False,
                    "properties": {
                        "status": {"type": "string", "enum": ["active", "open", "in_flight", "snoozed", "done", "all"]},
                    },
                    "required": [],
                },
            },
            {
                "name": "memory_poke_resolve",
                "description": "Mark a Locira attention/curiosity poke done or snoozed.",
                "parameters": {
                    "type": "object",
                    "additionalProperties": False,
                    "properties": {
                        "id": {"type": "integer"},
                        "status": {"type": "string", "enum": ["done", "snoozed"]},
                        "snooze_hours": {"type": "number"},
                        "note": {"type": "string"},
                    },
                    "required": ["id"],
                },
            },
            {
                "name": "memory_sim_list",
                "description": "Inspect Self-Improvement Memory (SIM) problems, attempt histories, and predictions.",
                "parameters": {
                    "type": "object",
                    "additionalProperties": False,
                    "properties": {
                        "query": {"type": "string"},
                        "status": {"type": "string", "enum": ["open", "resolved", "all"]},
                    },
                    "required": [],
                },
            },
            {
                "name": "memory_rsi_status",
                "description": "Inspect Locira active model-tiered harness profiles and Bounded RSI history.",
                "parameters": {
                    "type": "object",
                    "additionalProperties": False,
                    "properties": {},
                    "required": [],
                },
            },
            {
                "name": "memory_curiosity_seed",
                "description": "Queue a question or topic for Locira's proactive curiosity research loop.",
                "parameters": {
                    "type": "object",
                    "additionalProperties": True,
                    "properties": {
                        "question": {"type": "string"},
                        "topic_path": {"type": "string"},
                    },
                    "required": ["question"],
                },
            },
            {
                "name": "memory_discovery_verify",
                "description": "Record empirical verification or refutation for an existing Locira discovery.",
                "parameters": {
                    "type": "object",
                    "additionalProperties": True,
                    "properties": {
                        "item_id": {"type": "integer"},
                        "outcome": {"type": "string", "enum": ["verified", "debunked"]},
                        "note": {"type": "string"},
                    },
                    "required": ["item_id", "outcome"],
                },
            },
            {
                "name": "memory_self_profile",
                "description": "Inspect Locira's emergent self-model (temperament, likes, dislikes, mind-changes).",
                "parameters": {
                    "type": "object",
                    "additionalProperties": False,
                    "properties": {},
                    "required": [],
                },
            },
        ]
        if self._read_only:
            return [s for s in schemas if s["name"] not in _READ_ONLY_BLOCKED_TOOLS]
        return schemas

    def handle_tool_call(self, name: str, args: dict[str, Any], **kwargs: Any) -> str:
        args = args or {}
        if self._read_only and name in _READ_ONLY_BLOCKED_TOOLS:
            return json.dumps({"ok": False, "error": "Locira memory is in read-only mode"})
        try:
            if name == "memory_recall":
                cmd = ["recall", str(args.get("query", ""))]
                if args.get("token_budget"):
                    cmd.extend(["--budget", str(int(args["token_budget"]))])
                if args.get("depth") == "deep":
                    cmd.extend(["--depth", "deep"])
                if args.get("as_of"):
                    cmd.extend(["--as-of", str(args["as_of"])])
                res = self._run_cli(cmd, timeout=8.0)
                return json.dumps(res or {"error": "recall returned empty"}, ensure_ascii=False)

            if name == "memory_remember":
                cmd = [
                    "remember",
                    "--kind",
                    str(args.get("kind") or "fact"),
                    "--title",
                    str(args.get("title") or ""),
                    "--content",
                    str(args.get("content") or ""),
                ]
                if args.get("permanent"):
                    cmd.append("--permanent")
                if args.get("topic"):
                    cmd.extend(["--topic", str(args["topic"])])
                if args.get("origin"):
                    cmd.extend(["--origin", str(args["origin"])])
                meta = {}
                for mk in ("sources", "novelty_score", "relevance_score"):
                    if mk in args and args[mk] is not None:
                        meta[mk] = args[mk]
                if meta:
                    cmd.extend(["--metadata-json", json.dumps(meta)])
                res = self._run_cli(cmd, timeout=5.0)
                if res is not None:
                    self._wrote_memory_this_session = True
                return json.dumps(res or {"ok": False}, ensure_ascii=False)

            if name == "memory_lesson_add":
                cmd = [
                    "lesson",
                    "add",
                    "--title",
                    str(args.get("title") or ""),
                    "--trigger",
                    str(args.get("trigger_pattern") or ""),
                    "--procedure",
                    str(args.get("procedure_text") or ""),
                    "--scope",
                    str(args.get("scope") or "universal"),
                    "--session",
                    self._session_id or "hermes_s1",
                ]
                if args.get("anti_pattern"):
                    cmd.extend(["--anti", str(args["anti_pattern"])])
                res = self._run_cli(cmd, timeout=5.0)
                if res is not None:
                    self._wrote_memory_this_session = True
                return json.dumps(res or {"ok": False}, ensure_ascii=False)

            if name == "memory_lesson_outcome":
                outcome_val = str(args.get("outcome") or "").strip().lower()
                if outcome_val == "partial":
                    flag = "--partial"
                elif outcome_val == "failure" or (not outcome_val and args.get("success") is False):
                    flag = "--failure"
                else:
                    flag = "--success"
                cmd = [
                    "lesson",
                    "outcome",
                    str(int(args.get("item_id") or 0)),
                    flag,
                    "--session",
                    self._session_id or "hermes_s2",
                ]
                if args.get("note"):
                    cmd.extend(["--note", str(args["note"])])
                if args.get("verify_output"):
                    cmd.extend(["--verify-output", str(args["verify_output"])])
                res = self._run_cli(cmd, timeout=5.0)
                return json.dumps(res or {"ok": False}, ensure_ascii=False)

            if name == "memory_pokes_list":
                cmd = ["poke", "list"]
                if args.get("status"):
                    cmd.extend(["--status", str(args["status"])])
                res = self._run_cli(cmd, timeout=5.0)
                return json.dumps(res if res is not None else [], ensure_ascii=False)

            if name == "memory_poke_resolve":
                poke_id = int(args.get("id") or 0)
                st = str(args.get("status") or "done").strip().lower()
                cmd = ["poke", "resolve", str(poke_id), "--status", st]
                if args.get("snooze_hours") is not None:
                    cmd.extend(["--snooze", str(float(args["snooze_hours"]))])
                if args.get("note"):
                    cmd.extend(["--note", str(args["note"])])
                res = self._run_cli(cmd, timeout=5.0)
                return json.dumps(res or {"ok": False}, ensure_ascii=False)

            if name == "memory_link":
                src_id = int(args.get("src_id") or 0)
                dst_id = int(args.get("dst_id") or 0)
                rel = str(args.get("rel") or "relates_to").strip()
                cmd = ["link", str(src_id), str(dst_id), "--rel", rel]
                if args.get("weight") is not None:
                    cmd.extend(["--weight", str(float(args["weight"]))])
                if args.get("permanent"):
                    cmd.append("--permanent")
                res = self._run_cli(cmd, timeout=5.0)
                if res is not None:
                    self._wrote_memory_this_session = True
                return json.dumps(res or {"ok": False}, ensure_ascii=False)

            if name == "memory_sim_list":
                cmd = ["sim", "list"]
                if args.get("query"):
                    cmd.extend(["--query", str(args["query"])])
                if args.get("status"):
                    cmd.extend(["--status", str(args["status"])])
                res = self._run_cli(cmd, timeout=5.0)
                return json.dumps(res if res is not None else [], ensure_ascii=False)

            if name == "memory_rsi_status":
                res = self._run_cli(["rsi", "status"], timeout=5.0)
                return json.dumps(res or {"ok": False}, ensure_ascii=False)

            if name == "memory_curiosity_seed":
                cmd = ["curiosity", "seed", str(args.get("question") or "")]
                if args.get("topic_path"):
                    cmd.extend(["--topic", str(args["topic_path"])])
                res = self._run_cli(cmd, timeout=5.0)
                if res is not None:
                    self._wrote_memory_this_session = True
                return json.dumps(res or {"ok": False}, ensure_ascii=False)

            if name == "memory_discovery_verify":
                item_id = int(args.get("item_id"))
                outcome = str(args.get("outcome") or "verified").strip()
                cmd = ["curiosity", "verify", str(item_id), "--outcome", outcome]
                if args.get("note"):
                    cmd.extend(["--note", str(args["note"])])
                res = self._run_cli(cmd, timeout=5.0)
                return json.dumps(res or {"ok": False}, ensure_ascii=False)

            if name == "memory_self_profile":
                res = self._run_cli(["self", "show"], timeout=5.0)
                return json.dumps(res or {"ok": False}, ensure_ascii=False)

            return json.dumps({"error": f"Unknown Locira memory tool: {name}"})
        except Exception as exc:
            return json.dumps({"ok": False, "error": f"{exc.__class__.__name__}: {exc}"})

    def identity_signature(self) -> dict[str, Any]:
        return {"locira.home": self._locira_home, "locira.bin": self._bin}

    def backup_paths(self) -> list[str]:
        perm = Path(self._locira_home) / "permanent"
        return [str(perm / "brain.db"), str(perm / "permanent.jsonl")]

    def on_turn_start(self, turn_number: int, message: str, **kwargs: Any) -> None:
        return None

    def on_session_end(self, messages: list[dict[str, Any]]) -> None:
        if not self._session_distilled:
            self._session_distilled = True
            self._distill_session_messages(messages or [], trigger="session_end")
        self._drain_threads()

    def on_session_switch(self, new_session_id: str, **kwargs: Any) -> None:
        self._session_id = str(new_session_id or "")
        self._wrote_memory_this_session = False
        self._distilled_error_hashes = set()
        self._session_distilled = False

    def on_pre_compress(self, messages: list[dict[str, Any]]) -> str:
        self._distill_session_messages(messages or [], trigger="pre_compress")
        return ""

    @staticmethod
    def _msg_text(content: Any) -> str:
        if isinstance(content, str):
            return content
        if isinstance(content, list):
            parts: list[str] = []
            for blk in content:
                if isinstance(blk, dict) and blk.get("type") == "text":
                    parts.append(str(blk.get("text") or ""))
                elif isinstance(blk, str):
                    parts.append(blk)
            return "\n".join(parts)
        return str(content or "")

    @staticmethod
    def _extract_subject(messages: list[dict[str, Any]]) -> str:
        skip_prefixes = (
            "you are solving a deliberate-practice",
            "before coding,",
            "after verifying",
            "wall-clock time limit",
            "this is a closed-book",
            "web search is enabled",
            "first check any recalled",
            "requirements:",
            "specification:",
        )
        for msg in messages:
            if msg.get("role") != "user":
                continue
            txt = LociraMemoryProvider._msg_text(msg.get("content"))
            for raw_ln in txt.splitlines():
                ln = raw_ln.strip()
                if not ln:
                    continue
                low = ln.lower()
                if any(low.startswith(p) for p in skip_prefixes):
                    continue
                if low.startswith("exam task for ") and "—" in ln:
                    _, _, rhs = ln.partition("—")
                    ln = rhs.strip()
                elif low.startswith("task id:"):
                    ln = ln[len("task id:"):].strip()
                elif low.startswith("goal:"):
                    ln = ln[len("goal:"):].strip()
                ln = re.sub(r"[`*]+", "", ln).strip()
                if len(ln) >= 6:
                    return ln[:72]
        return "active session"

    @staticmethod
    def _extract_tool_error_lines(
        raw_text: str,
        tname: str,
        ansi_re: re.Pattern[str],
        err_re: re.Pattern[str],
        noise_re: re.Pattern[str],
    ) -> list[str]:
        cleaned = ansi_re.sub("", raw_text or "").strip()
        if not cleaned:
            return []
        if cleaned.startswith("{"):
            try:
                obj = json.loads(cleaned)
            except Exception:
                obj = None
            if isinstance(obj, dict):
                err_field = obj.get("error") or obj.get("backend_error")
                if obj.get("success") is True and not err_field:
                    return []
                if obj.get("exit_code") == 0 and not err_field:
                    return []
                collected: list[str] = []
                if isinstance(err_field, str) and err_field.strip():
                    for raw_ln in err_field.splitlines():
                        ln = re.sub(r"\s+", " ", raw_ln).strip()
                        if len(ln) >= 8 and not noise_re.search(ln):
                            collected.append(ln[:200])
                exit_code = obj.get("exit_code")
                if isinstance(exit_code, int) and exit_code != 0:
                    out_txt = str(obj.get("output") or "")
                    for raw_ln in out_txt.splitlines():
                        ln = re.sub(r"\s+", " ", raw_ln).strip()
                        if len(ln) >= 8 and not noise_re.search(ln) and err_re.search(ln):
                            collected.append(ln[:200])
                return collected
        if tname in _READ_ONLY_INSPECTION_TOOLS:
            return []
        collected = []
        for raw_ln in cleaned.splitlines():
            ln = re.sub(r"\s+", " ", raw_ln).strip()
            if len(ln) >= 8 and not noise_re.search(ln) and err_re.search(ln):
                collected.append(ln[:200])
        return collected

    def _distill_session_messages(self, messages: list[dict[str, Any]], *, trigger: str) -> None:
        if (
            self._closed
            or self._read_only
            or not self._distill_sessions
            or self._agent_context != "primary"
            or not messages
        ):
            return
        if self._is_isolated_domain_brain():
            return

        first_user = next((self._msg_text(m.get("content")).lower() for m in messages if m.get("role") == "user"), "")
        if any(
            mk in first_user
            for mk in ("[locira attention poke", "[locira curiosity", "[locira discovery", "[cronjob ")
        ):
            return
        if self._is_isolated_domain_brain() and "[kanban]" in first_user:
            return

        tool_msgs = []
        for m in messages:
            if m.get("role") != "tool":
                continue
            tname = str(m.get("name") or "").lower()
            if tname.startswith(("memory_", "locira_")):
                continue
            raw_txt = self._msg_text(m.get("content")).lstrip()
            if raw_txt.startswith('{"brief_id":'):
                continue
            tool_msgs.append(m)

        tool_count = len(tool_msgs)
        if tool_count < 3:
            return

        subject = self._extract_subject(messages)
        ansi_re = re.compile(r"\x1b\[[0-9;]*[a-zA-Z]")
        err_re = re.compile(
            r"\b(error|failed|failure|traceback|exception|violation|unconnected|aborted|"
            r"syntax|cannot|no such|exit code|returncode|missing|drc|invalid|rejected|"
            r"shorting|clearance|fatal|timed out)\b",
            re.IGNORECASE,
        )
        noise_re = re.compile(r"(?:adding duplicate image handler|^\[terminal\]\s+ran\s+|\"brief_id\")", re.IGNORECASE)

        err_lines: list[str] = []
        seen_norm: set[str] = set()
        total_err_chars = 0
        for m in tool_msgs:
            tname = str(m.get("name") or "").lower()
            raw = self._msg_text(m.get("content"))
            for snip in self._extract_tool_error_lines(raw, tname, ansi_re, err_re, noise_re):
                norm = snip.lower()
                if norm in seen_norm:
                    continue
                seen_norm.add(norm)
                if total_err_chars + len(snip) > 1000 or len(err_lines) >= 8:
                    break
                err_lines.append(snip)
                total_err_chars += len(snip)
            if total_err_chars >= 1000 or len(err_lines) >= 8:
                break

        takeaway = ""
        for m in reversed(messages):
            if m.get("role") == "assistant":
                t = re.sub(r"\s+", " ", self._msg_text(m.get("content"))).strip()
                if t:
                    takeaway = t[:300]
                    break

        last_non_sys = next((m for m in reversed(messages) if m.get("role") != "system"), {})
        last_role = last_non_sys.get("role")
        limit_re = re.compile(r"\b(max turns|max iterations|turn limit|run budget|budget exhausted|timed out)\b", re.IGNORECASE)
        limit_hit = (
            last_role == "tool"
            or (last_role == "assistant" and bool(limit_re.search(takeaway)))
        )

        digest_src = subject + "\n" + "\n".join(err_lines) + "\n" + takeaway[:160]
        digest = hashlib.sha256(digest_src.encode("utf-8")).hexdigest()[:16]
        if digest in self._distilled_error_hashes:
            return

        try:
            if err_lines or limit_hit:
                self._distilled_error_hashes.add(digest)
                if err_lines:
                    title = f"Session warning ({subject[:36]}): {err_lines[0][:56]}"
                else:
                    title = f"Incomplete session ({subject[:40]}): limit hit ({tool_count} tools)"
                body_parts = [
                    f"Subject: {subject}",
                    f"Trigger: {trigger} (tool_calls={tool_count}, limit_hit={limit_hit})",
                ]
                if err_lines:
                    body_parts.append("Observed tool diagnostics:\n" + "\n".join(f"- {ln}" for ln in err_lines))
                if takeaway:
                    body_parts.append(f"Last note: {takeaway}")
                self._run_cli(
                    ["remember", "--kind", "warning", "--title", title[:120], "--content", "\n".join(body_parts)[:1800]],
                    timeout=6.0,
                )
                if trigger == "session_end" and err_lines and not self._wrote_memory_this_session:
                    q = (
                        f"Why did '{err_lines[0][:140]}' occur during '{subject[:60]}', "
                        f"and what exact tool syntax, file format, or workflow fixes it?"
                    )
                    self._run_cli(["curiosity", "seed", q, "--permanent"], timeout=6.0)
            elif trigger == "session_end" and not self._wrote_memory_this_session and tool_count >= 4 and takeaway:
                self._distilled_error_hashes.add(digest)
                self._run_cli(
                    [
                        "remember",
                        "--kind",
                        "episode",
                        "--title",
                        f"Session episode: {subject[:64]}",
                        "--content",
                        f"Tools executed: {tool_count}.\nTakeaway: {takeaway[:400]}",
                    ],
                    timeout=6.0,
                )
        except Exception as exc:
            logger.debug("locira session distillation failed: %s", exc)

    def on_delegation(self, task: str, result: str, **kwargs: Any) -> None:
        return None

    def on_memory_write(self, action: str, target: str, content: str, metadata: Optional[dict[str, Any]] = None) -> None:
        return None

    def on_profile_created(self, profile_name: str, hermes_home: str) -> None:
        return None

    def on_profile_renamed(self, old_name: str, new_name: str, hermes_home: str) -> None:
        return None

    def _drain_threads(self) -> None:
        with self._prefetch_lock:
            threads = list(self._threads)
            self._threads = []
        deadline = time.monotonic() + _THREAD_DRAIN_S
        for t in threads:
            if t.is_alive():
                t.join(timeout=max(0.1, deadline - time.monotonic()))

    def _spawn(self, target, *, name: str) -> threading.Thread:
        t = _spawn_thread(target, name=name)
        with self._prefetch_lock:
            self._threads = [x for x in self._threads if x.is_alive()]
            self._threads.append(t)
            t.start()
        return t


def register(ctx) -> None:
    """Hermes plugin entry point registering a fresh LociraMemoryProvider instance."""
    ctx.register_memory_provider(LociraMemoryProvider())
