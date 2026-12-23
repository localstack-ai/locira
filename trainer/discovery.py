"""Auto-discover local OpenAI-compatible LLM endpoints, Locira, Docker, and Pi CLI."""
from __future__ import annotations

import json
import os
import pathlib
import shutil
import subprocess
import time
import urllib.request
from typing import Any

HERE = pathlib.Path(__file__).resolve().parent
REPO_ROOT = pathlib.Path(os.environ.get("LOCIRA_TRAINER_ROOT") or HERE.parent).resolve()

SCAN_PORTS = [8000, 8899, 11434, 1234, 8080, 5000, 8081]
PRIMARY_DOCKER_IMAGE = "locira-brain-trainer:latest"
FALLBACK_DOCKER_IMAGE = "callosa-brain-trainer:latest"


def _locira_urls() -> list[str]:
    urls: list[str] = []
    env_url = (os.environ.get("LOCIRA_URL") or "").strip().rstrip("/")
    if env_url:
        urls.append(env_url)
    for u in ("http://127.0.0.1:8777", "http://127.0.0.1:8779"):
        if u not in urls:
            urls.append(u)
    return urls


def resolve_locira_bin() -> str | None:
    env_bin = (os.environ.get("LOCIRA_BIN") or "").strip()
    if env_bin and pathlib.Path(env_bin).is_file():
        return env_bin
    repo_bin = REPO_ROOT / "target" / "release" / "locira"
    if repo_bin.is_file():
        return str(repo_bin)
    which_bin = shutil.which("locira")
    if which_bin:
        return which_bin
    home_bin = pathlib.Path.home() / ".local" / "bin" / "locira"
    if home_bin.is_file():
        return str(home_bin)
    return None


def _get_json(url: str, timeout: float = 1.2) -> dict | list | None:
    try:
        req = urllib.request.Request(url, headers={"User-Agent": "locira-brain-trainer/1.0"})
        with urllib.request.urlopen(req, timeout=timeout) as r:
            return json.loads(r.read().decode("utf-8"))
    except Exception:
        return None


def discover_llm_servers(extra_urls: list[str] | None = None) -> list[dict[str, Any]]:
    seen_urls: set[str] = set()
    candidates: list[str] = [f"http://127.0.0.1:{p}/v1" for p in SCAN_PORTS]
    for u in extra_urls or []:
        u = u.strip().rstrip("/")
        if u:
            candidates.append(u if u.endswith("/v1") else f"{u}/v1")

    servers: list[dict[str, Any]] = []
    for base_url in candidates:
        if base_url in seen_urls:
            continue
        seen_urls.add(base_url)
        t0 = time.time()
        data = _get_json(f"{base_url}/models", timeout=0.9)
        if not isinstance(data, dict) or not isinstance(data.get("data"), list):
            continue
        ms = round((time.time() - t0) * 1000, 1)
        models = [str(m.get("id")) for m in data["data"] if isinstance(m, dict) and m.get("id")]
        if not models:
            continue
        if ":11434" in base_url:
            engine = "Ollama"
        elif ":1234" in base_url:
            engine = "LM Studio"
        elif any((m.get("owned_by") == "switchgear") for m in data["data"] if isinstance(m, dict)):
            engine = "Switchgear / Radiance"
        else:
            engine = "OpenAI-Compatible Server"
        servers.append({
            "base_url": base_url,
            "engine": engine,
            "latency_ms": ms,
            "models": models,
        })
    return servers


def discover_locira() -> dict[str, Any]:
    urls = _locira_urls()
    for url in urls:
        data = _get_json(f"{url}/v1/brains", timeout=1.0)
        if isinstance(data, dict) and isinstance(data.get("brains"), list):
            brains = data["brains"]
            return {
                "online": True,
                "url": url,
                "brain_count": len(brains),
                "total_items": sum((b.get("stats") or {}).get("items", 0) for b in brains if isinstance(b, dict)),
                "brains": [
                    {
                        "id": b.get("id"),
                        "name": b.get("name"),
                        "items": (b.get("stats") or {}).get("items", 0),
                        "links": (b.get("stats") or {}).get("links", 0),
                    }
                    for b in brains if isinstance(b, dict)
                ],
            }
    return {"online": False, "url": urls[0], "brain_count": 0, "total_items": 0, "brains": []}


def find_ready_docker_image(docker_bin: str) -> str | None:
    for img in (PRIMARY_DOCKER_IMAGE, FALLBACK_DOCKER_IMAGE):
        try:
            ri = subprocess.run([docker_bin, "image", "inspect", img], capture_output=True, text=True, timeout=4)
            if ri.returncode == 0:
                return img
        except Exception:
            pass
    return None


def discover_sandbox_tools() -> dict[str, Any]:
    docker_bin = shutil.which("docker")
    docker_ok = False
    docker_image_ready = False
    docker_image = PRIMARY_DOCKER_IMAGE
    docker_version = ""
    if docker_bin:
        try:
            r = subprocess.run([docker_bin, "version", "--format", "{{.Server.Version}}"], capture_output=True, text=True, timeout=4)
            if r.returncode == 0 and r.stdout.strip():
                docker_ok = True
                docker_version = r.stdout.strip()
                found_img = find_ready_docker_image(docker_bin)
                if found_img:
                    docker_image_ready = True
                    docker_image = found_img
        except Exception:
            pass

    pi_bin = shutil.which("pi")
    locira_bin = resolve_locira_bin()
    return {
        "docker_installed": bool(docker_bin),
        "docker_running": docker_ok,
        "docker_version": docker_version,
        "docker_image_ready": docker_image_ready,
        "docker_image": docker_image,
        "pi_cli_path": pi_bin,
        "locira_cli_path": locira_bin,
        "recommended_engine": "docker_pi" if (docker_ok and docker_image_ready) else "local_isolated",
    }
