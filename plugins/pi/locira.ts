import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import type { ExtensionAPI } from "@earendil-works/pi-coding-agent";
import { Type } from "typebox";

function resolveLociraBin(): string {
  if (process.env.LOCIRA_BIN) return process.env.LOCIRA_BIN;
  const candidates = [
    path.join(os.homedir(), ".local", "bin", "locira"),
    path.join(os.homedir(), ".cargo", "bin", "locira"),
    "/usr/local/bin/locira",
  ];
  for (const c of candidates) {
    if (fs.existsSync(c)) return c;
  }
  return "locira";
}

const LOCIRA_BIN = resolveLociraBin();
const LOCIRA_HOME = process.env.LOCIRA_HOME || path.join(os.homedir(), ".locira");
const LOCIRA_MODELS_DIR = process.env.LOCIRA_MODELS_DIR || "/opt/locira-models";
const READ_ONLY = /^(1|true|yes|on)$/i.test(process.env.LOCIRA_READ_ONLY || "");
const MAX_TURNS = Math.max(0, Number.parseInt(process.env.PI_MAX_TURNS || "0", 10) || 0);
const MAX_ITEM_CHARS = 1800;
const MAX_PLAYBOOK_CHARS = 2400;
const READ_ONLY_TOOLS = new Set([
  "read",
  "read_file",
  "grep",
  "find",
  "ls",
  "list_files",
  "search_files",
  "web_search",
]);

interface ToolObservation {
  toolName: string;
  isError: boolean;
  text: string;
}

function getProjectRoot(cwd?: string): string {
  return process.env.LOCIRA_PROJECT_ROOT || cwd || process.cwd();
}

function runLocira(args: string[], cwd?: string, timeoutMs = 15000): any {
  const projectRoot = getProjectRoot(cwd);
  const cmdArgs = ["--project", projectRoot, "--json", ...args];
  const env: Record<string, string | undefined> = {
    ...process.env,
    LOCIRA_HOME,
  };
  if (LOCIRA_MODELS_DIR) {
    env.LOCIRA_MODELS_DIR = LOCIRA_MODELS_DIR;
  }
  try {
    const stdout = execFileSync(LOCIRA_BIN, cmdArgs, {
      cwd: projectRoot,
      env: env as NodeJS.ProcessEnv,
      encoding: "utf8",
      timeout: timeoutMs,
      maxBuffer: 4 * 1024 * 1024,
    });
    const trimmed = (stdout || "").trim();
    if (!trimmed) return {};
    try {
      return JSON.parse(trimmed);
    } catch {
      return { raw: trimmed };
    }
  } catch (err: any) {
    return {
      ok: false,
      error: String(err?.stderr || err?.message || err || "locira command failed").slice(0, 400),
    };
  }
}

function extractContentText(content: any): string {
  if (typeof content === "string") return content;
  if (Array.isArray(content)) {
    const parts: string[] = [];
    for (const blk of content) {
      if (blk && typeof blk === "object") {
        if (blk.type === "text" && typeof blk.text === "string") {
          parts.push(blk.text);
        } else if (typeof blk.thinking === "string") {
          // ignore internal thinking for error extraction
        } else if (typeof blk.content === "string") {
          parts.push(blk.content);
        }
      } else if (typeof blk === "string") {
        parts.push(blk);
      }
    }
    return parts.join("\n");
  }
  return content ? String(content) : "";
}

function extractSubject(promptText: string): string {
  const skipPrefixes = [
    "you are solving a deliberate-practice",
    "before coding,",
    "after verifying",
    "wall-clock time limit",
    "this is a closed-book",
    "web search is enabled",
    "first check any recalled",
    "requirements:",
    "specification:",
  ];
  for (const rawLn of (promptText || "").split(/\r?\n/)) {
    let ln = rawLn.trim();
    if (!ln) continue;
    const low = ln.toLowerCase();
    if (skipPrefixes.some((p) => low.startsWith(p))) continue;
    if (low.startsWith("exam task for ") && ln.includes("—")) {
      ln = ln.split("—").slice(1).join("—").trim();
    } else if (low.startsWith("task id:")) {
      ln = ln.slice("task id:".length).trim();
    } else if (low.startsWith("goal:")) {
      ln = ln.slice("goal:".length).trim();
    }
    ln = ln.replace(/[`*]+/g, "").trim();
    if (ln.length >= 6) return ln.slice(0, 72);
  }
  return "active session";
}

function formatBrief(brief: any): { text: string; count: number } {
  if (!brief || typeof brief !== "object") return { text: "", count: 0 };
  const lines: string[] = [];
  let count = 0;

  for (const pb of brief.playbooks_and_rules || []) {
    count += 1;
    const title = pb.title || "Playbook";
    const proc = String(pb.procedure_text || "").slice(0, MAX_PLAYBOOK_CHARS);
    const anti = pb.anti_pattern ? ` | Avoid: ${pb.anti_pattern}` : "";
    const verify = pb.verification_check ? ` | Verify: ${pb.verification_check}` : "";
    lines.push(`- [PLAYBOOK ${pb.stage || ""}] ${title}: ${proc}${anti}${verify}`);
  }

  for (const w of brief.warnings || []) {
    count += 1;
    lines.push(`- [WARNING] ${w.title || ""}: ${String(w.content || "").slice(0, MAX_ITEM_CHARS)}`);
  }

  for (const m of brief.memories || []) {
    count += 1;
    lines.push(
      `- [${m.brain_region || "memory"}] ${m.title || ""}: ${String(m.content || "").slice(0, MAX_ITEM_CHARS)}`
    );
  }

  for (const p of brief.attention_pokes || []) {
    lines.push(`- [POKE #${p.id} ${p.kind}] ${p.title || ""}: ${p.body || ""}`);
  }

  for (const sim of (brief.sim_context || []).slice(0, 2)) {
    const prob = sim?.problem || {};
    lines.push(`- [SIM ${prob.code || ""} ${prob.status || ""}] ${prob.root_cause || ""}`);
  }

  for (const tr of (brief.self_context || []).slice(0, 3)) {
    lines.push(`- [SELF ${tr.predicate || "taste"}] ${tr.object_val || ""}: ${String(tr.rationale || "").slice(0, 180)}`);
  }

  return { text: lines.join("\n").trim(), count };
}

function textResult(data: any) {
  return {
    content: [{ type: "text" as const, text: JSON.stringify(data) }],
    details: data,
  };
}

export default function lociraExtension(pi: ExtensionAPI) {
  const sessionId = `pi_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 7)}`;
  let isPokeSession = false;
  let initialPrompt = "";
  let subject = "active session";
  let turnCount = 0;
  let hitTurnLimit = false;
  let wroteMemoryThisSession = false;
  let seededCuriosity = false;
  let activeCwd = getProjectRoot();
  const observedTools: ToolObservation[] = [];
  let lastAssistantText = "";
  const distilledHashes = new Set<string>();

  function recordToolResult(toolName: string, isError: boolean, content: any) {
    const name = String(toolName || "").toLowerCase();
    if (!name || name.startsWith("memory_") || name.startsWith("locira_")) return;
    const rawTxt = extractContentText(content).trimStart();
    if (rawTxt.startsWith('{"brief_id":')) return;
    observedTools.push({ toolName: name, isError, text: rawTxt });
  }

  function distillSession(trigger: string) {
    if (READ_ONLY || isPokeSession) return;
    if (observedTools.length < 3 && !(hitTurnLimit && observedTools.length >= 1)) return;

    const ansiRe = /\x1b\[[0-9;]*[a-zA-Z]/g;
    const errRe =
      /\b(error|failed|failure|traceback|exception|violation|unconnected|aborted|syntax|cannot|no such|exit code|returncode|missing|drc|invalid|rejected|shorting|clearance|fatal|timed out)\b/i;
    const noiseRe = /(?:adding duplicate image handler|^\[terminal\]\s+ran\s+|"brief_id")/i;

    const errLines: string[] = [];
    const seenNorm = new Set<string>();
    let totalErrChars = 0;

    for (const obs of observedTools) {
      const cleaned = (obs.text || "").replace(ansiRe, "").trim();
      if (!cleaned) continue;
      if (cleaned.startsWith("{")) {
        try {
          const obj: any = JSON.parse(cleaned);
          if (obj && typeof obj === "object" && !Array.isArray(obj)) {
            if (obj.success === true && !obj.error && !obj.backend_error) continue;
            if (obj.exit_code === 0 && !obj.error) continue;
            const errField = obj.error || obj.backend_error;
            if (typeof errField === "string" && errField.trim()) {
              for (const rawLn of errField.split(/\r?\n/)) {
                const ln = rawLn.replace(/\s+/g, " ").trim();
                if (ln.length < 8 || noiseRe.test(ln)) continue;
                const snip = ln.slice(0, 200);
                const norm = snip.toLowerCase();
                if (seenNorm.has(norm)) continue;
                seenNorm.add(norm);
                if (totalErrChars + snip.length > 1000 || errLines.length >= 8) break;
                errLines.push(snip);
                totalErrChars += snip.length;
              }
              continue;
            }
            if (typeof obj.exit_code === "number" && obj.exit_code !== 0) {
              const outStr = String(obj.output || "");
              for (const rawLn of outStr.split(/\r?\n/)) {
                const ln = rawLn.replace(/\s+/g, " ").trim();
                if (ln.length < 8 || noiseRe.test(ln) || !errRe.test(ln)) continue;
                const snip = ln.slice(0, 200);
                const norm = snip.toLowerCase();
                if (seenNorm.has(norm)) continue;
                seenNorm.add(norm);
                if (totalErrChars + snip.length > 1000 || errLines.length >= 8) break;
                errLines.push(snip);
                totalErrChars += snip.length;
              }
              continue;
            }
            if (!obs.isError) continue;
          }
        } catch {
          // Fall through to line scanning on non-JSON output
        }
      }
      if (!obs.isError && READ_ONLY_TOOLS.has((obs.toolName || "").toLowerCase())) {
        continue;
      }
      for (const rawLn of cleaned.split(/\r?\n/)) {
        const ln = rawLn.replace(/\s+/g, " ").trim();
        if (ln.length < 8 || noiseRe.test(ln)) continue;
        if (!obs.isError && !errRe.test(ln)) continue;
        const snip = ln.slice(0, 200);
        const norm = snip.toLowerCase();
        if (seenNorm.has(norm)) continue;
        seenNorm.add(norm);
        if (totalErrChars + snip.length > 1000 || errLines.length >= 8) break;
        errLines.push(snip);
        totalErrChars += snip.length;
      }
      if (errLines.length >= 8) break;
    }

    const takeaway = (lastAssistantText || "").replace(/\s+/g, " ").trim().slice(0, 300);
    const limitRe = /\b(max turns|max iterations|turn limit|run budget|budget exhausted|timed out)\b/i;
    const limitHit = hitTurnLimit || limitRe.test(takeaway);

    const digest = createHash("sha256")
      .update(`${subject}\n${errLines.join("\n")}\n${takeaway.slice(0, 160)}`)
      .digest("hex")
      .slice(0, 16);

    if (distilledHashes.has(digest)) return;

    if (errLines.length > 0 || limitHit) {
      distilledHashes.add(digest);
      const title = errLines.length
        ? `Session warning (${subject.slice(0, 36)}): ${errLines[0].slice(0, 56)}`
        : `Incomplete session (${subject.slice(0, 40)}): limit hit (${observedTools.length} tools)`;
      const bodyParts = [
        `Subject: ${subject}`,
        `Trigger: ${trigger} (tool_calls=${observedTools.length}, turns=${turnCount}, limit_hit=${limitHit})`,
      ];
      if (errLines.length) {
        bodyParts.push("Observed tool diagnostics:\n" + errLines.map((l) => `- ${l}`).join("\n"));
      }
      if (takeaway) {
        bodyParts.push(`Last note: ${takeaway}`);
      }
      runLocira(
        [
          "remember",
          "--kind",
          "warning",
          "--title",
          title.slice(0, 120),
          "--content",
          bodyParts.join("\n").slice(0, 1800),
        ],
        activeCwd,
        8000
      );
      if (
        (trigger === "agent_end" || trigger === "session_shutdown") &&
        errLines.length > 0 &&
        !wroteMemoryThisSession &&
        !seededCuriosity
      ) {
        seededCuriosity = true;
        const q = `Why did '${errLines[0].slice(0, 140)}' occur during '${subject.slice(0, 60)}', and what exact tool syntax, file format, or workflow fixes it?`;
        runLocira(["curiosity", "seed", q, "--permanent"], activeCwd, 8000);
      }
    } else if (
      (trigger === "agent_end" || trigger === "session_shutdown") &&
      !wroteMemoryThisSession &&
      observedTools.length >= 4 &&
      takeaway
    ) {
      distilledHashes.add(digest);
      runLocira(
        [
          "remember",
          "--kind",
          "episode",
          "--title",
          `Session episode: ${subject.slice(0, 64)}`,
          "--content",
          `Tools executed: ${observedTools.length}.\nTakeaway: ${takeaway.slice(0, 400)}`,
        ],
        activeCwd,
        8000
      );
    }
  }

  // Register native Locira memory tools
  pi.registerTool({
    name: "memory_recall",
    label: "Recall Memory",
    description:
      "Search Locira dual-brain long-term memory (playbooks, rules, Amygdala warnings, verified syntax, and episodes).",
    parameters: Type.Object({
      query: Type.String({ description: "Search query describing the domain concept, error, or API rule." }),
      budget: Type.Optional(Type.Integer({ description: "Token budget for recalled brief (defaults to Locira config)." })),
      scope: Type.Optional(Type.String({ description: "Optional scope/depth (e.g. 'deep')." })),
    }),
    async execute(_toolCallId, params, _signal, _onUpdate, ctx) {
      activeCwd = ctx.cwd || activeCwd;
      const cmd = ["recall", params.query];
      if (params.budget) cmd.push("--budget", String(params.budget));
      if (params.scope === "deep") cmd.push("--depth", "deep");
      return textResult(runLocira(cmd, activeCwd, 10000));
    },
  });

  pi.registerTool({
    name: "memory_remember",
    label: "Save Memory",
    description:
      "Save a reusable technical rule, compiler pitfall, warning, or insight to Locira memory (never copy-paste task solutions).",
    parameters: Type.Object({
      kind: Type.String({
        description: "Memory type: 'rule', 'warning', 'fact', 'decision', 'episode', or 'preference'.",
      }),
      title: Type.String({ description: "Concise descriptive title." }),
      content: Type.String({ description: "Verified reusable rule, syntax constraint, or pitfall explanation." }),
      topic: Type.Optional(Type.String({ description: "Optional topic slug." })),
      permanent: Type.Optional(Type.Boolean({ description: "Set true to promote directly to permanent brain." })),
    }),
    async execute(_toolCallId, params, _signal, _onUpdate, ctx) {
      activeCwd = ctx.cwd || activeCwd;
      if (READ_ONLY) return textResult({ ok: false, error: "Locira memory is read-only" });
      const cmd = ["remember", "--kind", params.kind || "fact", "--title", params.title, "--content", params.content];
      if (params.topic) cmd.push("--topic", params.topic);
      if (params.permanent) cmd.push("--permanent");
      const res = runLocira(cmd, activeCwd, 10000);
      if (res && !res.error) wroteMemoryThisSession = true;
      return textResult(res);
    },
  });

  pi.registerTool({
    name: "memory_lesson_add",
    label: "Add Lesson",
    description: "Add a reusable engineering playbook/procedure into Locira Mastery Gate.",
    parameters: Type.Object({
      title: Type.String({ description: "Lesson title." }),
      trigger: Type.String({ description: "When to apply this procedure (trigger pattern/keywords)." }),
      procedure: Type.String({ description: "Step-by-step verified methodology." }),
      verify: Type.Optional(Type.String({ description: "How to verify the procedure worked." })),
      anti_pattern: Type.Optional(Type.String({ description: "Common mistake to avoid." })),
      scope: Type.Optional(Type.String({ description: "'universal' or 'project' (default 'universal')." })),
    }),
    async execute(_toolCallId, params, _signal, _onUpdate, ctx) {
      activeCwd = ctx.cwd || activeCwd;
      if (READ_ONLY) return textResult({ ok: false, error: "Locira memory is read-only" });
      const cmd = [
        "lesson",
        "add",
        "--title",
        params.title,
        "--trigger",
        params.trigger,
        "--procedure",
        params.procedure,
        "--scope",
        params.scope || "universal",
        "--session",
        sessionId,
      ];
      if (params.verify) cmd.push("--verify", params.verify);
      if (params.anti_pattern) cmd.push("--anti", params.anti_pattern);
      const res = runLocira(cmd, activeCwd, 10000);
      if (res && !res.error) wroteMemoryThisSession = true;
      return textResult(res);
    },
  });

  pi.registerTool({
    name: "memory_lesson_outcome",
    label: "Report Lesson Outcome",
    description: "Report success, partial (near-miss), or failure for an applied Locira lesson.",
    parameters: Type.Object({
      id: Type.Integer({ description: "Lesson item ID." }),
      outcome: Type.Optional(Type.Union([Type.Literal("success"), Type.Literal("partial"), Type.Literal("failure")])),
      success: Type.Optional(Type.Boolean({ description: "Legacy boolean flag (true=success, false=failure)." })),
      note: Type.Optional(Type.String({ description: "Short observation note." })),
      verify_output: Type.Optional(Type.String({ description: "Optional output to evaluate against verification_check." })),
    }),
    async execute(_toolCallId, params, _signal, _onUpdate, ctx) {
      activeCwd = ctx.cwd || activeCwd;
      if (READ_ONLY) return textResult({ ok: false, error: "Locira memory is read-only" });
      const resolvedOutcome = params.outcome ?? (params.success === false ? "failure" : "success");
      const flag = resolvedOutcome === "failure" ? "--failure" : resolvedOutcome === "partial" ? "--partial" : "--success";
      const cmd = [
        "lesson",
        "outcome",
        String(params.id),
        flag,
        "--session",
        sessionId,
      ];
      if (params.note) cmd.push("--note", params.note);
      if (params.verify_output) cmd.push("--verify-output", params.verify_output);
      return textResult(runLocira(cmd, activeCwd, 10000));
    },
  });

  pi.registerTool({
    name: "memory_curiosity_seed",
    label: "Seed Curiosity Question",
    description: "Queue a technical question or knowledge gap for Locira's autonomous curiosity research loop.",
    parameters: Type.Object({
      question: Type.String({ description: "Specific technical question to research." }),
      topic: Type.Optional(Type.String({ description: "Topic slug." })),
      permanent: Type.Optional(Type.Boolean({ description: "Store as permanent curiosity seed." })),
    }),
    async execute(_toolCallId, params, _signal, _onUpdate, ctx) {
      activeCwd = ctx.cwd || activeCwd;
      if (READ_ONLY) return textResult({ ok: false, error: "Locira memory is read-only" });
      const cmd = ["curiosity", "seed", params.question];
      if (params.topic) cmd.push("--topic", params.topic);
      if (params.permanent) cmd.push("--permanent");
      const res = runLocira(cmd, activeCwd, 10000);
      if (res && !res.error) wroteMemoryThisSession = true;
      return textResult(res);
    },
  });

  pi.registerTool({
    name: "memory_pokes_list",
    label: "List Attention Pokes",
    description: "List Locira Attention Layer pokes (curiosity gaps, unresolved diagnostics, mastery checks).",
    parameters: Type.Object({
      status: Type.Optional(Type.String({ description: "'open', 'done', 'snoozed', or 'all'." })),
    }),
    async execute(_toolCallId, params, _signal, _onUpdate, ctx) {
      activeCwd = ctx.cwd || activeCwd;
      const cmd = ["poke", "list"];
      if (params.status) cmd.push("--status", params.status);
      return textResult(runLocira(cmd, activeCwd, 10000));
    },
  });

  pi.registerTool({
    name: "memory_discovery_verify",
    label: "Verify Discovery",
    description: "Record empirical verification or refutation for a Locira discovery ID.",
    parameters: Type.Object({
      id: Type.Integer({ description: "Discovery item ID." }),
      verdict: Type.String({ description: "'verified' or 'debunked'." }),
      note: Type.Optional(Type.String({ description: "Empirical observation." })),
    }),
    async execute(_toolCallId, params, _signal, _onUpdate, ctx) {
      activeCwd = ctx.cwd || activeCwd;
      if (READ_ONLY) return textResult({ ok: false, error: "Locira memory is read-only" });
      const cmd = ["curiosity", "verify", String(params.id), "--outcome", params.verdict || "verified"];
      if (params.note) cmd.push("--note", params.note);
      return textResult(runLocira(cmd, activeCwd, 10000));
    },
  });

  pi.registerTool({
    name: "memory_self_profile",
    label: "Self Profile",
    description: "Inspect Locira's emergent self-model profile.",
    parameters: Type.Object({}),
    async execute(_toolCallId, _params, _signal, _onUpdate, ctx) {
      activeCwd = ctx.cwd || activeCwd;
      return textResult(runLocira(["self", "show"], activeCwd, 10000));
    },
  });

  // Prefetch Locira dual-brain context on task start
  pi.on("before_agent_start", async (event, ctx) => {
    activeCwd = ctx.cwd || activeCwd;
    if (event.messageType !== "user") return;
    initialPrompt = event.prompt || "";
    const low = initialPrompt.trimStart().toLowerCase();
    if (
      low.startsWith("[locira attention poke") ||
      low.startsWith("[locira curiosity") ||
      low.startsWith("[locira discovery") ||
      low.startsWith("[cronjob ")
    ) {
      isPokeSession = true;
      return;
    }
    subject = extractSubject(initialPrompt);
    const brief = runLocira(["recall", initialPrompt.slice(0, 600), "--budget", "3200", "--session", sessionId, "--delta"], activeCwd, 12000);
    const { text, count } = formatBrief(brief);
    const body = count > 0
      ? `<locira_memory items="${count}">\n${text}\n</locira_memory>\nUse these recalled Locira playbooks, syntax rules, and Amygdala warnings immediately. When you discover a reusable tool rule or pitfall, save ONLY the reusable methodology with \`memory_remember\` or \`memory_lesson_add\`.`
      : `<locira_memory items="0">\nNo prior Locira memories matched closely. Use \`memory_recall\` with targeted queries as needed, and save any verified reusable rules or pitfalls via \`memory_remember\` or \`memory_lesson_add\`.\n</locira_memory>`;
    return {
      message: {
        customType: "locira-memory",
        content: body,
        display: false,
      },
    };
  });

  pi.on("turn_end", async (event, ctx) => {
    activeCwd = ctx.cwd || activeCwd;
    turnCount += 1;
    const msg: any = event.message;
    if (msg && msg.role === "assistant") {
      const t = extractContentText(msg.content).trim();
      if (t) lastAssistantText = t;
    }
    for (const tr of event.toolResults || []) {
      const anyTr: any = tr;
      recordToolResult(anyTr.toolName || "", Boolean(anyTr.isError), anyTr.content);
    }
    if (MAX_TURNS > 0 && turnCount >= MAX_TURNS && !hitTurnLimit) {
      hitTurnLimit = true;
      ctx.abort();
    }
  });

  pi.on("session_before_compact", async (_event, ctx) => {
    activeCwd = ctx.cwd || activeCwd;
    distillSession("pre_compress");
  });

  pi.on("agent_end", async (event, ctx) => {
    activeCwd = ctx.cwd || activeCwd;
    if (observedTools.length === 0 && Array.isArray(event.messages)) {
      for (const m of event.messages as any[]) {
        if (m?.role === "toolResult") {
          recordToolResult(m.toolName || "", Boolean(m.isError), m.content);
        } else if (m?.role === "assistant") {
          const t = extractContentText(m.content).trim();
          if (t) lastAssistantText = t;
        }
      }
    }
    distillSession("agent_end");
  });

  pi.on("session_shutdown", async (_event, ctx) => {
    activeCwd = ctx.cwd || activeCwd;
    distillSession("session_shutdown");
  });
}
