# Locira Brain Trainer

Build **100% offline, self-contained Locira `.ctxpack` domain brains** from any topic, local notes, or training-time web research — with a **Simple 3-Step Mode** for quick builds and an **Advanced Mode** for power users (Docker + Pi Agent sandbox, custom websearch providers, `M1`–`M10` cognitive memory recipes, anti-pointer rewriting, and live console logs).

See **[../docs/BRAIN_TRAINER_GUIDE.md](../docs/BRAIN_TRAINER_GUIDE.md)** for the full walkthrough.

## Quick Start

- **Inside Locira UI (recommended):** Open `http://127.0.0.1:8777` → bottom dock **`Trainer`** (or open the full-screen view at `http://127.0.0.1:8777/trainer/`). Locira automatically starts the trainer sidecar on demand.
- **Standalone server:**
  ```bash
  ./trainer/run.sh
  ```
  Then open http://127.0.0.1:8796/.

## Modes & Storage

- **Simple Mode (default):** Enter a topic (or drag `.txt`/`.md` notes), confirm your auto-discovered LLM model, pick a style (`Fast`, `Offline Mastery`, or `Deep Research`), and click **Train Brain**.
- **Advanced Mode:** Configure **Sandbox Engine** (`Local Isolated Sandbox` or `Docker + Pi Agent`), **Websearch Provider** (`Auto Free`, `SearXNG`, `Brave`, `Tavily`, or `Exa`), and **Memory Architecture** (`M1`–`M10`, target count, temperature, strict anti-pointer rewriting, Hook → DeepRef links, optional Sleep).
- **Packs Library:** Saved under `trainer/packs/<slug>/` (`<slug>.ctxpack` + `genesis.json` or legacy `<slug>.meta.json`). Sandbox temp runs live in `trainer/runs/`.

## Optional: Build the Docker + Pi Agent Sandbox Image

```bash
docker build -t locira-brain-trainer:latest trainer/sandbox/
```
*(Or click **Build Docker Image** inside Advanced Mode. If `callosa-brain-trainer:latest` is already built on the host, it is reused automatically.)*
