<p align="center"><strong>THE FRONTIER OF AI REASONING &amp; MEMORY</strong></p>
<p align="center"><img src="./docs/assets/locira-logo.png" alt="Locira" width="420" /></p>
<p align="center">
  Local, CPU-only cognitive memory engine with a 3D brain viewer for any AI agent.<br />
  Pairs with <a href="https://github.com/localstack-ai/callosa">Callosa</a> for live mid-thought recall.
</p>

## What It Does

- **Persistent local brain (100% CPU):** Remembers your projects, rules, files, and images across chats — offline by default, zero cloud keys needed.
- **7 brain regions & conflict checks:** Organizes notes by role (rules, episodes, visuals, warnings) and flags contradicting memories before your AI mixes them up.
- **Learns only from proven wins:** Requires 3 wins across separate sessions before promoting a lesson into permanent memory, and quarantines repeated failures as warnings.
- **3D brain viewer & overnight cleanup:** Watch memories fire in 3D (desktop + Quest 3 VR/MR) and review overnight Sleep / Dream Lab tidy-ups with instant rollback.

## Screenshots

<p align="center">
  <img src="./docs/assets/locira-brain-viewer-v1.1.png" alt="Locira 3D Living Brain Viewer" width="100%" />
</p>

<table>
  <tr>
    <td width="50%" align="center">
      <img src="./docs/assets/locira-memory-firing.gif" alt="Live 3D Memory Firing" width="100%" /><br />
      <sub>Live 3D Memory Firing</sub>
    </td>
    <td width="50%" align="center">
      <img src="./docs/assets/locira-node-inspector-schema.png" alt="Returned Brief & Node Inspector" width="100%" /><br />
      <sub>Returned LLM Brief &amp; Node Inspector</sub>
    </td>
  </tr>
</table>

## Test Results

All benchmarks ran 100% locally with zero cloud API calls ([full benchmarks](./benchmarks/PUBLIC_BENCHMARK_RESULTS.md)):

| Benchmark | Without Locira | With Locira |
| :--- | :---: | :---: |
| **`LoCoMo` multi-week memory** (`1,986` Qs, `Qwen4-35B`) | `60.7%` | **`71.5%`** (`+10.8 pp`) |
| **`LongMemEval-S` timeline** (`500` Qs, `Qwen4-35B`) | `66.0%` | **`76.4%`** (`+10.4 pp`) |
| **Changing APIs (`v1 → v2 → v3`)** (`36` Python tests) | `30.6%` (`11/36`) | **`100%` (`36/36`)** |
| **Multi-turn context & CPU recall speed** | `2,240` tokens | **`−75%+` fewer tokens** · **`1.2–11 ms`** CPU |

## Quick Start

```bash
./scripts/install.sh
locira init --name my-project
./scripts/open-viewer.sh
```

Auto-connect AI coding agents (Claude Code, Codex, Hermes, OpenCode, Cursor, etc.):

```bash
./scripts/setup-locira.sh
```

## Links

- **Walkthrough:** [Watch on YouTube](https://youtu.be/6xDp_DPC6fs)
- **Companion App:** [Callosa](https://github.com/localstack-ai/callosa)
- **Docs & Releases:** [Help Guide](./docs/HELP_GUIDE.md) · [Technical Paper](./docs/TECHNICAL_PAPER.md) · [v2.0.0 Downloads](https://github.com/localstack-ai/locira/releases/tag/v2.0.0)

## License

[Apache-2.0](./LICENSE)
