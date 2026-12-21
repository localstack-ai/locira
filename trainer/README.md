# Standalone Brain Trainer (`trainer/`)

Trains portable **`.ctxpack` sub-brain packs** separately from `~/.locira` using your local LLM + web search. Full guide: [docs/BRAIN_TRAINER_GUIDE.md](../docs/BRAIN_TRAINER_GUIDE.md).

## Quick Start

```bash
./trainer/train.sh food --daemon     # train standalone
./trainer/status.sh food             # check progress & logs
./trainer/eval.sh food --mode mock   # offline eval (or --mode live)
./trainer/plug.sh food               # add to Main Brain (or: plug.sh food merge)
./trainer/stop.sh food               # pause cleanly (resumes on restart)
```

## Common Commands

```bash
# Auto-build curriculum from a research question
./trainer/train.sh --question "Formal verification for distributed consensus" --research-profile exact --daemon
# Preview plan only
./trainer/train.sh --question "Why do urban scaling laws differ?" --plan-only
# Nightly schedule
./trainer/train.sh food --schedule 22:00-07:00 --daemon
# Inspect or retag pack
locira pack inspect trainer/packs/food.ctxpack
locira projects tag food food cooking nutrition protein
# Verify an arXiv paper directly
python3 trainer/arxiv_reader.py hep-th/0701199
```

Default mode keeps `~/.locira` untouched (`auto_plug = false`). Use **`Brain Trainer`** in `http://127.0.0.1:8777` for the GUI.
