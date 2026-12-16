# Train Brains, Not Models (Plain-English Edition)

**The big idea in one sentence:** Instead of spending millions retraining AI models every time you want them to learn something new, keep the AI model **fast and competent**—and build its **brain** in portable, organized files it can carry forever.

> Want the full academic paper with equations and all benchmark tables? Read **[Train Brains, Not Models (Full Research Paper)](./TRAIN_BRAINS_NOT_MODELS.md)** or the **[Locira Technical Paper](./TECHNICAL_PAPER.md)**.

---

## The 30-Second Picture: Engine vs. Notebook

Right now, almost everyone tries to make AI smarter in the same expensive way: retraining the model's weights (fine-tuning / LoRA / RL).

That is like rebuilding a car's engine every time the driver needs to learn a new delivery route.

Humans don't work like that:
- Your **raw thinking ability** (reasoning, reading, putting clues together) is like a fast, general-purpose **CPU**.
- Your **lived experience** (your job rules, past mistakes, habits, shortcuts, and notes) is stored in a structured **brain**—and updated every single day without growing a brand-new skull.

Once an AI model clears a basic bar—it can follow instructions, use tools cleanly, and read error messages—it doesn't need weight retraining to become an expert. **You only need to train its brain.**

---

## Why Fast + Competent Beats Slow + Giant

If an AI keeps its experience outside its weights in a structured brain, three good things happen immediately:

1. **Speed turns into faster learning:** A fast local model (`115–145` words/tokens per second) can try an approach, hit a real error, learn the fix, and move on **4–8× faster** per hour than a slow giant model. Every lesson stays in the brain permanently.
2. **You never lose what you taught it:** When a better, cheaper AI model comes out next month—or even if you switch to a different AI app—you unplug your brain from the old model and plug it into the new one. **Zero retraining. 100% of what it learned survives.**
3. **Zero "new learning breaking old skills":** Retraining model weights can accidentally make a model worse at other things. Updating a structured brain leaves the base model's general intelligence untouched.

---

## Why Normal "AI Memory" Isn't Enough

Many AI apps already have a simple search box (RAG) that dumps old chat notes back into the prompt. Usually, that makes things messy because plain search has no filter:
- It forgets **when** something was true (mixing up *last year's* rule with *today's* rule).
- It saves one lucky fluke as a "proven skill."
- Worse: it retrieves *past failed tries* right next to good ones, accidentally suggesting the exact bug you are trying to avoid!

A real trainable brain (like **Locira**) avoids those traps with five simple habits:

1. **The "3-Win Rule" (No Fake Lessons):** A new trick starts as a draft. It only graduates into permanent muscle memory after it proves it works **at least 3 times across 2+ separate sessions**.
2. **"Don't Touch the Stove" Warnings (Amygdala):** Mistakes get locked in a separate warning bin (`DO NOT DO`) so the AI sees the warning before repeating an old bug—never mixed in as good advice.
3. **A Time Machine for Changing Facts:** When a rule or software version changes (`v1 → v2 → v3`), old facts are cleanly marked outdated instead of colliding with the current rule.
4. **Overnight Sleep Cleanup & Conflict Checking:** While idle, the brain reviews recent sessions, distills clean facts, and checks related memories against each other for **Contradictions**, **Edge-Case Clashes**, **Apples vs Oranges** mismatches, and **Important Catches**—automatically attaching those warnings underneath recalled notes so smaller local models never mix incompatible rules.
5. **Sandboxed Testing Before Locking In:** During Dreaming, the brain tests code and open hypotheses inside a safe copy (`/tmp` sandbox) instead of editing your live project, staging sensitive changes for your approval with one-click undo.

---

## Real Proof Points (Zero Cloud API Calls)

Everything below comes directly from measured tests inside Locira's benchmark suites ([full details & raw tables](./TRAIN_BRAINS_NOT_MODELS.md#4-empirical-evidence-across-five-axes)):

- **A tiny `3B` model matches a `35B` model (`10×` bigger):** On changing Python coding APIs (`v1 -> v2 -> v3`), regular AI search failed badly (`25.0%` on `Granite-4.2-3B`, `50.0%` on `Qwen4-35B`). With a trained Locira brain, **all tested models hit `100.0%` (`12/12`)**—the small local model performed just as well as the giant one.
- **Overnight sleep beats raw search by `+30` points:** On hard multi-session memory questions (`LongMemEval-S`), plain search scored `16.7%`. Locira before sleep scored `36.7%`. After running offline `locira sleep`, score jumped to **`46.7%`**—and memory lookups got **`40%` faster**.
- **Fewer wasted turns, tools, and tokens (`Lean 4` math proofs):** Even when a model already knew the basics (`Inkling-2-Mini-IQ4R`), training its brain across study sessions kept accuracy at **`96.7%` (`58/60`)** across 5 exams while cutting average turns by **`-19.6%`**, tool calls by **`-22.5%`**, wall-clock time by **`-11.7%`**, and tokens by **`-12.8%`** (up to `-21.7%` token savings in its best run).
- **Turning fresh study into `+10` points (`Stochastic Calculus A/B`):** Starting from an empty brain, Locira's autonomous Brain Trainer + automatic sleep conflict checking built a `755`-item brain (`1,886` conflict/limit links and `660` parameter cards) that lifted a local `35B` model from `68.3%` baseline to **`78.3%`**—without touching a single model weight.
- **A real cross-app "brain transplant":** In a tough circuit-board & SPICE simulation lab (`pcb-spice`), a `425`-item, `1,490`-link brain grown by one AI app (**Hermes Agent**) was copied straight into a completely different coding app (**Pi Coding Agent `1.10.0`**) running the same fast local model (`reasoning=low`, `116.8–144.6` tok/s)—instantly transferring its hard-won KiCad 9 and ngspice discoveries without touching a single model weight.

---

## Why This Works for Everyday Life, Science & Any Subject

This idea isn't just for programmers. A trained brain works in **almost any field**, because **the model brings the thinking speed, while the brain brings the memory and feedback loop**.

### 1. Everyday Useful AI (Work & Life)
Most daily tasks are roughly **80% your personal context** and **20% raw IQ**:
- Your writing style, your coworkers, your favorite tools, your invoices, how *you* like summaries formatted, and mistakes you already corrected last Tuesday will **never** be in a foundation model's weights.
- In everyday life, **you** are the teacher. Every time you say *"don't format it like that"* or *"yes, always do it that way from now on,"* the brain remembers what worked and locks pitfalls into warnings. A fast local model with *your* personal brain quickly beats a slow genius model that wakes up with amnesia every day.

### 2. Science & Evolving Theories
Science itself works like a giant Mastery-Gated brain:
- **Reading papers like a timeline:** As an AI reads studies, it doesn't throw every claim into one big soup. It tracks **who found what, under what conditions, and which newer study refined or disproved an older one**.
- **Sleep & Curiosity connect the dots:** During quiet reflection, cross-topic links highlight contradictions between two separate subfields and turn them into **provisional hypotheses**—not fake facts.
- **Testing & updating theories honestly:**
  - In **math, physics simulations, circuit design, or data analysis**, the AI can test ideas directly against real simulators, datasets, and math checkers—promoting theories that hold up and quarantining ideas that fail.
  - In **lab sciences** (biology, chemistry, medicine), the brain can synthesize competing papers, point out contradictions, and design experiments to test between them—keeping ideas marked *"unverified hypothesis"* until real lab measurements confirm them.

### 3. What Keeps a Brain Honest in *Any* Field

A brain only gets genuinely smarter—instead of hallucinating confidence—when something outside the AI checks its work:

| Subject / Domain | What Checks Whether It's Right? | What the Brain Learns Over Time |
| :--- | :--- | :--- |
| **Coding, Math & Engineering** | Compilers, unit tests, circuit simulators, math provers | Working recipes, exact syntax rules, bug warnings |
| **Computational Science** | Simulators, numerical checks, held-out datasets | Models that predict real data, dead ends to avoid |
| **Experimental & Paper Science** | Replication studies, newer papers, real lab measurements | Competing theories, open gaps, experiment plans |
| **Everyday Personal & Work AI** | Your corrections, approvals, real-world results | Your habits, style, workflows, recurring tools |

---

## Watch Your AI Brain Think in 3D

Instead of guessing what your AI remembered, you can open the built-in **3D Living Brain Viewer** (`./scripts/open-viewer.sh`):

<p align="center">
  <img src="./assets/locira-memory-firing.gif" alt="Locira 3D Memory Firing — 2s bolt, 2s fade, 5s auto-reset" width="88%" />
</p>
<p align="center"><em>Live recall firing: 2s electric bolt, 2s fade, automatic calm idle reset at 5s (<a href="./assets/locira-memory-firing.mp4">watch MP4</a>).</em></p>

- **See exactly what went to your AI:** Every time a memory fires, a clean card slides down from the top bar for `10s` showing the exact **Returned to LLM** brief.
- **Plain-English Connection Strings:** Hover or pin the left legend to turn brain areas, the shell, or individual connection strings (**Contradicts**, **Edge-Case Clash**, **Apples vs Oranges**, **Important Catch**, **Backs It Up**, **Cause & Updates**, **Related Ideas**) on and off.
- **Switch, rename, and keep training:** Use the bottom icon dock to switch between brains, rename projects, review proposed edits in **Dream Lab**, or continue training an existing brain right in place.

---

## Honest Limits (No Hype)

- **Tiny sub-1B models can get tripped up by warnings:** Very small models (`<1B`) sometimes get confused when shown *"DON'T do this broken code"* examples unless `--small-model` strips those snippets out.
- **Brand-new breakthroughs still love big thinkers on try #1:** If nobody has ever solved a problem and there are zero clues in the brain, a strong reasoning model still helps figure out the very first solution—and then the brain passes that lesson down to fast, cheaper models forever after.
- **No reality check = keep it provisional:** If a topic has zero tests, zero data, and zero human feedback, an AI shouldn't pretend its guesses are proven rules.

---

## Bottom Line

**Models give AI the ability to think. Brains give AI the ability to grow.**

Keep the model fast, clean, and competent—and put your effort into training a structured, honest brain you actually own.

---

### Read Next
- **[Train Brains, Not Models — Full Research Paper](./TRAIN_BRAINS_NOT_MODELS.md)**
- **[Locira Technical Paper (`v2.0.0`)](./TECHNICAL_PAPER.md)**
- **[Back to README](../README.md)**
