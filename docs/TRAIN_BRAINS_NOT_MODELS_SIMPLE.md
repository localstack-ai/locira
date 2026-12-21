# Train Brains, Not Models (Plain English)

**One-sentence idea:** Don't rebuild the car engine every time the driver learns a new route — keep the AI model fast and frozen, and grow its memory in a portable **Locira brain**.

## Why This Matters
- **Faster learning:** A fast model (`115–145 tok/s`) tries, fails, learns, and sleeps **4–8× faster** than a slow giant model.
- **Never lose what it learned:** Upgrade models or switch apps anytime — plug in your brain and keep 100% of its knowledge.
- **No accidental damage:** Updating notes never breaks the model's general intelligence.

## 5 Habits That Make It a Real Brain
1. **3-Win Rule:** A trick must work **3+ times across 2+ sessions** before becoming permanent.
2. **Safety Bin (`Amygdala`):** Past bugs stay quarantined as warnings, never suggested as good fixes.
3. **Time Machine:** Outdated rules (`v1 → v2 → v3`) stay separated from today's truth.
4. **Overnight Sleep & Conflict Check:** Distills notes and flags contradicting ideas before your AI mixes them up.
5. **Safe Sandbox Testing:** Tests risky changes in a temporary copy with 1-click undo.

## Real Results (No Cloud APIs)
- **Tiny `3B` matches `35B`:** On changing Python APIs, plain search scored `25%` (`3B`) and `50%` (`35B`). With Locira, **all models hit `100%` (`12/12`)**.
- **Sleep helps:** Multi-session memory jumped from `16.7%` (plain search) → `36.7%` (before sleep) → **`46.7%`** after sleep (**`40%` faster** too).
- **Less work in Lean 4 proofs:** Kept **`96.7%` (`58/60`)** pass rate while cutting turns **`−19.6%`**, tool calls **`−22.5%`**, and tokens **`−12.8%`**.
- **Fresh study works:** An auto-trained Stochastic Calculus brain boosted a `35B` model from `68.3%` → **`78.3%`**.
- **Brain transplant:** A `425`-item circuit/PCB brain trained in **Hermes** transferred straight into **Pi** with zero retraining.

<p align="center"><img src="./assets/locira-memory-firing.gif" alt="Locira 3D Memory Firing" width="80%" /></p>

## Honest Limits
- Tiny `< 1B` models need `--small-model` so warnings don't confuse them.
- Brand-new unsolved problems still benefit from big reasoning models on try #1.
- Good brains need real feedback (tests, simulators, papers, or user corrections).

Read more: [Full Paper](./TRAIN_BRAINS_NOT_MODELS.md) · [Technical Paper](./TECHNICAL_PAPER.md) · [README](../README.md)
