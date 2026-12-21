# Brain Trainer Guide

Train standalone, portable **sub-brain packs (`.ctxpack`)** without touching your live Main Brain (`~/.locira`), or retrain any existing brain in place.

## Quick Start (UI)

1. Open `http://127.0.0.1:8777` → bottom dock **`Trainer`** (or **`Brains` → `Retrain`** to train an existing brain in place).
2. Pick a topic, preset (`food`, `world`), or **`Ask a Research Question`** (auto-builds a curriculum from web search).
3. Pick a **Research Style** (`exact`, `balanced`, `creative`, `frontier`, or `auto`) and **Model**.
4. Keep **`Auto-Plug`** unchecked to stay isolated, then click **`▶ Start Trainer`**.
5. Click **`👁 View Live in 3D`** to watch, or **`⚡ Add Pack to Main Brain`** (`Sub-Brain Plugin` or `Merge`) when ready.

## Quick Start (CLI)

```bash
./trainer/train.sh food --daemon
./trainer/status.sh food
./trainer/plug.sh food              # add as sub-brain plugin (or append: merge)
./trainer/stop.sh food              # safe pause; restarts resume where you left off

# Freeform research question
./trainer/train.sh --question "Formal verification for distributed consensus" --research-profile exact --daemon
# Nightly schedule only
./trainer/train.sh food --schedule 22:00-07:00 --daemon
```

## Research Styles & Depth

| Style | Temp | Sleep Temp | Default Depth | Best For |
| :--- | :---: | :---: | :--- | :--- |
| `exact` | `0.15` | `0.10` | `practical` | Math, proofs, code specs |
| `balanced` | `0.35` | `0.15` | `practical` | Applied skills, engineering |
| `creative` | `0.70` | `0.25` | `deep` | Cross-domain synthesis |
| `frontier` | `0.90` | `0.35` | `unlimited` | Theory & open research |

- **Curiosity depth:** `practical` (stays broad, `1`-hop cap), `deep` (focused follow-ups), `unlimited` (recursive deep dives).
- **Retrain in place:** pass `--target-locira-home <dir>`.
- **Common flags:** `--question`, `--research-profile`, `--model`, `--endpoint`, `--study-minutes 10`, `--max-turns 40`, `--max-cycles 0`, `--schedule HH:MM-HH:MM`, `--plan-only`, `--daemon`.

## Key Files & Reset

- `trainer/brains/<topic>/` — isolated workspace & `state.json` (survives stop/restart)
- `trainer/packs/<topic>.ctxpack` — portable pack archive
- `trainer/arxiv_reader.py` — verifies arXiv papers & equations directly
- **Clean reset:** `./trainer/stop.sh <topic> && rm -rf trainer/brains/<topic> trainer/packs/<topic>.*` (restart `locira-ui` if it was viewing that brain).
- **Defaults:** save preferred settings in the UI (`★ Save Default` → `~/.locira/defaults/trainer.json`).
