# Locira 3D Viewer — Visual Help Guide

Quick plain-English tour of the **3D Living Brain Viewer** (`./scripts/open-viewer.sh` or `locira ui`).

## 1. Overview & Legend Rail

<table>
  <tr>
    <td width="50%" align="center"><img src="./assets/help/help-01-overview.png" alt="3D Living Brain Overview" width="100%" /><br /><sub>Top status bar, 3D brain &amp; 12-icon dock</sub></td>
    <td width="50%" align="center"><img src="./assets/help/help-02-legend.png" alt="Left Legend Rail" width="100%" /><br /><sub>Left Legend rail (regions &amp; edge types)</sub></td>
  </tr>
</table>

- **Controls:** Left-drag = orbit · Right-drag = pan · Scroll = zoom · Click neuron = inspect + 2s electric bolt (resets after 5s).
- **Top bar:** Shows live status, active brain, and a `10s` brief card whenever an AI queries Locira.
- **Left Legend:** Hover or `Pin` to toggle Brain Shell, 7 Interns, 7 Regions, `Collisions`, or edge types (`Contradicts`, `Edge-Case Clash`, `Apples vs Oranges`, `Important Catch`, `Backs It Up`, `Cause & Updates`, `Related Ideas`).

## 2. Bottom Dock (12 Buttons)

| Group | Buttons |
| :--- | :--- |
| **Brains & Data** | **Brains** (switch/activate/merge/delete) · **Backup** (`.tar.gz`, `.ctxpack`, defaults) |
| **Explore & View** | **Recall** (live search & fire) · **Retrace** (3D flight replay) · **Filter** (time travel & collisions) · **View** (layout, Quest 3 VR/MR) |
| **Sleep & Learning** | **Sleep** (current brain) · **Dream** (Active Brains pipeline) · **Curiosity** (research gaps) · **Trainer** (build offline `.ctxpack` brains) |
| **System** | **Settings** (`Simple`/`Advanced`, `⚡ Detect Local`) · **Panel** (right slide-out drawer) |

<table>
  <tr>
    <td width="50%" align="center"><img src="./assets/help/help-03-dock-brains.png" alt="Brains Popover" width="100%" /><br /><sub>Brains &amp; Active Layers</sub></td>
    <td width="50%" align="center"><img src="./assets/help/help-04-dock-recall.png" alt="Recall Popover" width="100%" /><br /><sub>Recall Search</sub></td>
  </tr>
</table>

## 3. Sleep vs. Dream Lab & Review

<table>
  <tr>
    <td width="50%" align="center"><img src="./assets/help/help-05-dock-sleep-dream.png" alt="Dream Popover" width="100%" /><br /><sub>Dream Dock Popover</sub></td>
    <td width="50%" align="center"><img src="./assets/help/help-07-dreamlab.png" alt="Dream Lab Drawer" width="100%" /><br /><sub>Dream Lab Drawer</sub></td>
  </tr>
</table>

- **Sleep:** Cleans and links **only the brain you are viewing**.
- **Dream Lab:** Runs **1. Sleep → 2. Conflict Check → 3. Review & Rollback** on **Active Brains** only. Protected items go to **Review → Proposals**, and every run has 1-click **Rollback**.

<p align="center"><img src="./assets/help/help-08-review.png" alt="Review Tab" width="90%" /></p>

## 4. Model Auto-Detection, Defaults & Inspector

<table>
  <tr>
    <td width="50%" align="center"><img src="./assets/help/help-06-dock-settings.png" alt="Quick Settings" width="100%" /><br /><sub>Quick Settings &amp; Detect Local</sub></td>
    <td width="50%" align="center"><img src="./assets/help/help-09-settings-sleep.png" alt="Sleep LLM Settings" width="100%" /><br /><sub>Sleep LLM Settings</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center"><img src="./assets/help/help-12-inspector.png" alt="Node Inspector" width="100%" /><br /><sub>Node Inspector &amp; Delete/Restore</sub></td>
    <td width="50%" align="center"><img src="./assets/help/help-10-trainer.png" alt="Brain Trainer Tab" width="100%" /><br /><sub>Brain Trainer (Simple &amp; Advanced)</sub></td>
  </tr>
</table>

- **⚡ Detect Local:** Scans local model servers (`Switchgear`, `Ollama`, `llama.cpp`, `vLLM`, `LM Studio`, `SGLang`, etc.), checks API type, and tests connectivity.
- **✓ Save as Default:** Stores your setup in `~/.locira/defaults/` (`secrets.toml` is `0600`) so it survives factory resets and seeds new brains.
- **Delete:** Undoable soft-delete (trash icon) or confirmed **Erase Permanently** inside the expanded Node Inspector.

<p align="center"><img src="./assets/help/help-11-manage-brains.png" alt="Manage Brains Tab" width="90%" /></p>

- **Manage (Advanced):** Switch, activate/deactivate, merge, clean noise, import/export `.ctxpack`, or create isolated brains.
