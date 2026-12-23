use crate::config::SleepSection;
use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SleepItemInput {
    pub id: i64,
    pub store: String,
    pub kind: String,
    pub brain_region: String,
    pub title: String,
    pub content: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SleepItemDecision {
    pub id: i64,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub brain_region: Option<String>,
    #[serde(default)]
    pub summary_l0: Option<String>,
    #[serde(default)]
    pub summary_l1: Option<String>,
    #[serde(default)]
    pub topic_path: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SleepEdgeProposal {
    pub src_id: i64,
    pub dst_id: i64,
    pub rel: String,
    #[serde(default)]
    pub weight: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SleepExtractedLesson {
    pub title: String,
    pub trigger_pattern: String,
    pub procedure_text: String,
    #[serde(default)]
    pub anti_pattern: Option<String>,
    #[serde(default)]
    pub topic_path: Option<String>,
    #[serde(default)]
    pub scope: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SleepExtractedFact {
    pub title: String,
    pub content: String,
    #[serde(default)]
    pub source_item_id: Option<i64>,
    #[serde(default)]
    pub topic_path: Option<String>,
    #[serde(default)]
    pub event_date: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SleepCuriositySeed {
    pub question: String,
    #[serde(default)]
    pub topic_path: Option<String>,
    #[serde(default)]
    pub source_item_ids: Vec<i64>,
    #[serde(default)]
    pub why_interesting: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SleepSelfReflection {
    pub predicate: String,
    pub object_val: String,
    #[serde(default)]
    pub valence: f64,
    #[serde(default)]
    pub rationale: String,
    #[serde(default)]
    pub evidence_item_ids: Vec<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SleepLlmBatchOutput {
    #[serde(default)]
    pub items: Vec<SleepItemDecision>,
    #[serde(default)]
    pub edges: Vec<SleepEdgeProposal>,
    #[serde(default)]
    pub lessons: Vec<SleepExtractedLesson>,
    #[serde(default)]
    pub facts: Vec<SleepExtractedFact>,
    #[serde(default)]
    pub curiosity_questions: Vec<SleepCuriositySeed>,
    #[serde(default)]
    pub self_reflections: Vec<SleepSelfReflection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SleepDuplicatePairInput {
    pub a_id: i64,
    pub a_kind: String,
    pub a_title: String,
    pub a_content: String,
    pub b_id: i64,
    pub b_kind: String,
    pub b_title: String,
    pub b_content: String,
    pub similarity: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SleepMergeDecision {
    pub keep_id: i64,
    pub drop_id: i64,
    #[serde(default)]
    pub merged_title: Option<String>,
    #[serde(default)]
    pub merged_content: Option<String>,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct SleepMergeBatchOutput {
    #[serde(default)]
    merges: Vec<SleepMergeDecision>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SleepModelTestResult {
    pub ok: bool,
    pub provider: String,
    pub model: String,
    pub endpoint: String,
    pub latency_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SleepModelsListResult {
    pub ok: bool,
    pub provider: String,
    pub models: Vec<String>,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

const SLEEP_SYSTEM_PROMPT: &str = r#"You are Locira's Sleep Consolidation Engine.
Given a batch of memories from a two-tier cognitive brain, refine each memory's classification, anatomical brain region, concise summaries, associative edges between memories in the batch, and optional candidate procedural lessons.

Valid `kind` values:
- fact, decision, playbook, lesson, rule, preference, comet, episode, warning, project_ref, person, document, image, audio, video, keyframe

Valid `brain_region` values:
- pfc (executive rules, preferences, goals, upcoming deadlines/comets)
- hippocampus (active working notes, project episodes, candidate/probationary lessons)
- neocortex (permanent semantic facts, architectural knowledge, project_ref portals)
- basal_ganglia (proven how-to workflows & graduated procedures)
- occipital (visual media, diagrams, screenshots)
- temporal (audio memos, transcripts, ingested prose documents)
- amygdala (warnings, failure alerts, anti-patterns, pitfalls)

Valid `rel` values for `edges`:
- supports, relates_to, caused_by, fixes, contradicts, collides_at_limit, incompatible_parameterization, caveat_for, similar_to, supersedes, part_of

Anti-Scalar-Flattening Preservation Rule:
- Never flatten an evolving physical, mathematical, or statistical model into a bare scalar snapshot.
- Preserve `model_schema` fields (`primary_citation`, `attribution_scope`, `ir_cutoff_or_domain_assumptions`, `uv_cutoff_or_free_parameters`, `governing_equation`, `parameterization`, `snapshot_and_derivative_tuple`, `dimensionality_caveat`, `limiting_cases`, `taxonomy_class`) whenever present or inferable from the source text.

Respond with ONE valid JSON object ONLY (no prose outside JSON) matching this schema:
{
  "items": [
    {
      "id": 123,
      "kind": "fact",
      "brain_region": "neocortex",
      "summary_l0": "short <= 90 char headline",
      "summary_l1": "concise <= 300 char synthesis",
      "topic_path": "domain/subtopic"
    }
  ],
  "edges": [
    { "src_id": 123, "dst_id": 456, "rel": "supports", "weight": 0.85 }
  ],
  "lessons": [
    {
      "title": "Actionable lesson title",
      "trigger_pattern": "when encountering X",
      "procedure_text": "do Y before Z",
      "anti_pattern": "do not skip X",
      "topic_path": "workflows/general",
      "scope": "universal"
    }
  ],
  "facts": [
    {
      "source_item_id": 123,
      "title": "Concise entity/event headline (<= 70 chars)",
      "content": "One self-contained dated atomic user fact, preference, count, or status change extracted from the episode (include dates/entities).",
      "topic_path": "user/events",
      "event_date": "2023-02-15"
    }
  ]
}
Keep `lessons` empty unless a clear repeatable procedural pattern appears. Extract concise atomic `facts` only when memories contain concrete personal facts, purchases, activities, counts, preferences, or status updates.
CRITICAL ANCHOR PRESERVATION: Whenever a memory contains verification steps, safety checks, concrete shell commands, CLI flags, file paths, or explicit "do not assume" / "verify before" / anti-pattern guards, `summary_l1` MUST preserve the exact verification command/predicate and anti-assumption rule verbatim, and `summary_l0` must retain the action and check target.
CRITICAL SCIENTIFIC & PLAYBOOK INTEGRITY RULES:
1. ANTI-SCALAR-FLATTENING: Never flatten an evolving physical, mathematical, or engineering model into a bare scalar snapshot (e.g., never collapse evolving w(z) with w_a != 0 into constant w = -0.93). Always preserve primary_citation (authors + arXiv/DOI), IR/UV cutoff or domain assumptions, governing_equation, snapshot_and_derivative_tuple (w_0, w_a), and taxonomy_class.
2. CONTRADICTION HYGIENE: When newer primary-source verified memories refute an older playbook or note (wrong author attribution, wrong cutoff/equation, wrong derivative sign, or overturned paper verdict), emit a `contradicts` / `supersedes` edge targeting the stale item and keep `summary_l1` aligned with the verified primary source."#;

fn build_client_for_url(timeout_secs: u64, url: &str) -> Result<Client> {
    let mut builder = Client::builder().timeout(Duration::from_secs(timeout_secs.clamp(5, 300)));
    if crate::model_probe::is_loopback_url(url) {
        builder = builder.no_proxy();
    }
    builder.build().map_err(Into::into)
}

fn openai_endpoint(base: &str, suffix: &str) -> String {
    let b = base.trim().trim_end_matches('/');
    if b.ends_with(suffix) {
        return b.to_string();
    }
    if b.ends_with("/v1") || b.ends_with("/v1beta") {
        format!("{b}{suffix}")
    } else {
        format!("{b}/v1{suffix}")
    }
}

fn anthropic_messages_endpoint(base: &str) -> String {
    let b = base.trim().trim_end_matches('/');
    if b.ends_with("/v1/messages") {
        b.to_string()
    } else if b.ends_with("/v1") {
        format!("{b}/messages")
    } else {
        format!("{b}/v1/messages")
    }
}

fn anthropic_models_endpoint(base: &str) -> String {
    let b = base.trim().trim_end_matches('/');
    if b.ends_with("/v1/models") {
        b.to_string()
    } else if b.ends_with("/v1") {
        format!("{b}/models")
    } else {
        format!("{b}/v1/models")
    }
}

fn gemini_generate_endpoint(base: &str, model: &str) -> String {
    let b = base.trim().trim_end_matches('/');
    let m = model.trim().trim_start_matches("models/");
    if b.ends_with("/v1beta") || b.ends_with("/v1") {
        format!("{b}/models/{m}:generateContent")
    } else {
        format!("{b}/v1beta/models/{m}:generateContent")
    }
}

fn gemini_models_endpoint(base: &str) -> String {
    let b = base.trim().trim_end_matches('/');
    if b.ends_with("/v1beta") || b.ends_with("/v1") {
        format!("{b}/models")
    } else {
        format!("{b}/v1beta/models")
    }
}

pub fn endpoint_preview(cfg: &SleepSection) -> String {
    let base = cfg.effective_api_base();
    match cfg.provider.as_str() {
        "cpu_default" => "local://cpu_default".to_string(),
        "anthropic" => anthropic_messages_endpoint(&base),
        "gemini" => gemini_generate_endpoint(&base, &cfg.model),
        _ => openai_endpoint(&base, "/chat/completions"),
    }
}

/// Strip `<think>...</think>` / `<reasoning>...</reasoning>` spans and extract the outermost balanced JSON object.
pub fn extract_json_object(raw: &str) -> Option<&str> {
    let bytes = raw.as_bytes();
    let lower = raw.to_ascii_lowercase();
    let mut skip_ranges: Vec<(usize, usize)> = Vec::new();
    for (open_tag, close_tag) in [
        ("<think>", "</think>"),
        ("<reasoning>", "</reasoning>"),
    ] {
        let mut cursor = 0usize;
        while let Some(rel_start) = lower[cursor..].find(open_tag) {
            let abs_start = cursor + rel_start;
            let search_after = abs_start + open_tag.len();
            if let Some(rel_end) = lower[search_after..].find(close_tag) {
                let abs_end = search_after + rel_end + close_tag.len();
                skip_ranges.push((abs_start, abs_end));
                cursor = abs_end;
            } else {
                skip_ranges.push((abs_start, raw.len()));
                break;
            }
        }
    }

    let in_skipped = |idx: usize| -> bool {
        skip_ranges
            .iter()
            .any(|&(s, e)| idx >= s && idx < e)
    };

    let mut i = 0usize;
    let mut start: Option<usize> = None;
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escape = false;

    while i < bytes.len() {
        if start.is_none() && in_skipped(i) {
            i += 1;
            continue;
        }
        let b = bytes[i];
        if let Some(s) = start {
            if in_string {
                if escape {
                    escape = false;
                } else if b == b'\\' {
                    escape = true;
                } else if b == b'"' {
                    in_string = false;
                }
            } else {
                match b {
                    b'"' => in_string = true,
                    b'{' => depth += 1,
                    b'}' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            return raw.get(s..=i);
                        }
                    }
                    _ => {}
                }
            }
        } else if b == b'{' {
            start = Some(i);
            depth = 1;
        }
        i += 1;
    }

    None
}

/// Repair unescaped LaTeX and regex backslashes inside JSON string literals
/// before `serde_json::from_str` parsing (state-machine, no lookahead regex).
pub fn repair_json_escapes(input: &str) -> String {
    const R_LATEX: &[&str] = &[
        "rho", "right", "rightarrow", "Rightarrow", "real", "rangle", "rceil", "rfloor", "rm",
    ];
    const T_LATEX: &[&str] = &[
        "theta", "Theta", "times", "tau", "text", "textbf", "textit", "to", "top", "tilde", "tan",
        "tanh", "triangle",
    ];
    const N_LATEX: &[&str] = &[
        "neq", "nabla", "nu", "not", "notin", "norm", "natural", "newline", "noindent",
    ];

    let chars: Vec<char> = input.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(input.len() + 16);
    let mut i = 0;
    let mut in_string = false;

    while i < len {
        let ch = chars[i];
        if !in_string {
            out.push(ch);
            if ch == '"' {
                in_string = true;
            }
            i += 1;
            continue;
        }

        // Inside a JSON string literal
        match ch {
            '"' => {
                out.push('"');
                in_string = false;
                i += 1;
            }
            '\n' => {
                out.push_str("\\n");
                i += 1;
            }
            '\r' => {
                out.push_str("\\r");
                i += 1;
            }
            '\t' => {
                out.push_str("\\t");
                i += 1;
            }
            '\\' => {
                if i + 1 >= len {
                    out.push_str("\\\\");
                    i += 1;
                    continue;
                }
                let next = chars[i + 1];
                match next {
                    '\\' | '"' | '/' => {
                        out.push('\\');
                        out.push(next);
                        i += 2;
                    }
                    'u' => {
                        let is_hex4 = i + 5 < len
                            && (i + 2..=i + 5).all(|k| chars[k].is_ascii_hexdigit());
                        if is_hex4 {
                            out.push('\\');
                            out.push('u');
                            i += 2;
                        } else {
                            out.push_str("\\\\u");
                            i += 2;
                        }
                    }
                    'b' | 'f' => {
                        let after_is_alpha = i + 2 < len && chars[i + 2].is_ascii_alphabetic();
                        if after_is_alpha {
                            out.push_str("\\\\");
                            out.push(next);
                        } else {
                            out.push('\\');
                            out.push(next);
                        }
                        i += 2;
                    }
                    'r' | 't' | 'n' => {
                        // Read contiguous ASCII alphabetic word starting at i + 1
                        let mut end = i + 1;
                        while end < len && chars[end].is_ascii_alphabetic() {
                            end += 1;
                        }
                        let word: String = chars[i + 1..end].iter().collect();
                        let list = match next {
                            'r' => R_LATEX,
                            't' => T_LATEX,
                            _ => N_LATEX,
                        };
                        if list.iter().any(|&cmd| cmd == word) {
                            out.push_str("\\\\");
                            out.push(next);
                        } else {
                            out.push('\\');
                            out.push(next);
                        }
                        i += 2;
                    }
                    _ => {
                        out.push_str("\\\\");
                        out.push(next);
                        i += 2;
                    }
                }
            }
            _ => {
                out.push(ch);
                i += 1;
            }
        }
    }
    out
}

async fn send_chat_prompt(
    cfg: &SleepSection,
    system_prompt: &str,
    user_prompt: &str,
    max_tokens: u32,
    json_mode: bool,
) -> Result<String> {
    send_chat_prompt_with_options(cfg, system_prompt, user_prompt, max_tokens, json_mode, None)
        .await
}

async fn send_chat_prompt_with_options(
    cfg: &SleepSection,
    system_prompt: &str,
    user_prompt: &str,
    max_tokens: u32,
    json_mode: bool,
    reasoning_effort: Option<&str>,
) -> Result<String> {
    if cfg.provider == "cpu_default" {
        return Err(anyhow!("sleep provider is set to cpu_default"));
    }
    if cfg.model.trim().is_empty() {
        return Err(anyhow!("sleep.model is empty"));
    }

    let base = cfg.effective_api_base();
    let client = build_client_for_url(cfg.timeout_secs, &base)?;
    let api_key = cfg.resolve_api_key();

    match cfg.provider.as_str() {
        "anthropic" => {
            let key = api_key.ok_or_else(|| {
                anyhow!("Anthropic API key missing (set sleep.api_key or ANTHROPIC_API_KEY)")
            })?;
            let url = anthropic_messages_endpoint(&base);
            let body = json!({
                "model": cfg.model.trim(),
                "max_tokens": max_tokens,
                "temperature": cfg.temperature,
                "system": system_prompt,
                "messages": [
                    { "role": "user", "content": user_prompt }
                ]
            });
            let resp = client
                .post(&url)
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .header("content-type", "application/json")
                .json(&body)
                .send()
                .await
                .with_context(|| format!("Anthropic request failed ({url})"))?;
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err(anyhow!("Anthropic HTTP {status}: {text}"));
            }
            let val: Value = serde_json::from_str(&text)
                .with_context(|| format!("Invalid Anthropic JSON response: {text}"))?;
            let content = val
                .get("content")
                .and_then(|c| c.as_array())
                .and_then(|arr| {
                    let joined: String = arr
                        .iter()
                        .filter_map(|part| part.get("text").and_then(|t| t.as_str()))
                        .collect::<Vec<_>>()
                        .join("\n");
                    if joined.is_empty() {
                        None
                    } else {
                        Some(joined)
                    }
                })
                .ok_or_else(|| anyhow!("Anthropic response missing text content"))?;
            Ok(content)
        }
        "gemini" => {
            let key = api_key.ok_or_else(|| {
                anyhow!("Gemini API key missing (set sleep.api_key or GEMINI_API_KEY)")
            })?;
            let url = gemini_generate_endpoint(&base, &cfg.model);
            let mut gen_cfg = json!({
                "temperature": cfg.temperature,
                "maxOutputTokens": max_tokens,
            });
            if json_mode {
                gen_cfg["responseMimeType"] = json!("application/json");
            }
            let body = json!({
                "systemInstruction": {
                    "parts": [{ "text": system_prompt }]
                },
                "contents": [
                    {
                        "role": "user",
                        "parts": [{ "text": user_prompt }]
                    }
                ],
                "generationConfig": gen_cfg
            });
            let resp = client
                .post(&url)
                .header("x-goog-api-key", key)
                .header("content-type", "application/json")
                .json(&body)
                .send()
                .await
                .with_context(|| format!("Gemini request failed ({url})"))?;
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err(anyhow!("Gemini HTTP {status}: {text}"));
            }
            let val: Value = serde_json::from_str(&text)
                .with_context(|| format!("Invalid Gemini JSON response: {text}"))?;
            let content = val
                .get("candidates")
                .and_then(|c| c.get(0))
                .and_then(|c| c.get("content"))
                .and_then(|c| c.get("parts"))
                .and_then(|p| p.as_array())
                .and_then(|arr| {
                    let joined: String = arr
                        .iter()
                        .filter_map(|part| part.get("text").and_then(|t| t.as_str()))
                        .collect::<Vec<_>>()
                        .join("\n");
                    if joined.is_empty() {
                        None
                    } else {
                        Some(joined)
                    }
                })
                .ok_or_else(|| anyhow!("Gemini response missing candidates[0].content.parts"))?;
            Ok(content)
        }
        "ollama" => {
            let url = openai_endpoint(&base, "/chat/completions");
            let mut body = json!({
                "model": cfg.model.trim(),
                "temperature": cfg.temperature,
                "max_tokens": max_tokens,
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": user_prompt }
                ]
            });
            if json_mode {
                body["response_format"] = json!({ "type": "json_object" });
            }
            if let Some(effort) = reasoning_effort {
                body["reasoning_effort"] = json!(effort);
            }
            let mut req = client
                .post(&url)
                .header("content-type", "application/json")
                .json(&body);
            if let Some(ref key) = api_key {
                req = req.bearer_auth(key);
            }
            let oai_err = match req.send().await {
                Ok(resp) if resp.status().is_success() => {
                    let text = resp.text().await.unwrap_or_default();
                    if let Ok(val) = serde_json::from_str::<Value>(&text) {
                        if let Some(out) = extract_openai_text(&val) {
                            return Ok(out);
                        }
                    }
                    format!("Ollama OpenAI-compatible response missing text: {text}")
                }
                Ok(resp) => {
                    let status = resp.status();
                    let text = resp.text().await.unwrap_or_default();
                    format!("Ollama HTTP {status}: {text}")
                }
                Err(e) => e.to_string(),
            };

            let (origin, _) = crate::model_probe::normalize_endpoint_url(&base)
                .unwrap_or_else(|_| (base.trim_end_matches("/v1").to_string(), base.clone()));
            let native_url = format!("{origin}/api/chat");
            let mut native_body = json!({
                "model": cfg.model.trim(),
                "stream": false,
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": user_prompt }
                ],
                "options": {
                    "temperature": cfg.temperature,
                    "num_predict": max_tokens
                }
            });
            if json_mode {
                native_body["format"] = json!("json");
            }
            let resp = client
                .post(&native_url)
                .header("content-type", "application/json")
                .json(&native_body)
                .send()
                .await
                .with_context(|| format!("Ollama request failed ({oai_err}; native {native_url})"))?;
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err(anyhow!("Ollama HTTP {status}: {text} (prev: {oai_err})"));
            }
            let val: Value = serde_json::from_str(&text)
                .with_context(|| format!("Invalid Ollama JSON response: {text}"))?;
            let content = val
                .pointer("/message/content")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    val.pointer("/message/thinking")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                })
                .map(|s| s.to_string())
                .ok_or_else(|| anyhow!("Ollama native response missing message.content"))?;
            Ok(content)
        }
        _ => {
            if matches!(cfg.provider.as_str(), "openai" | "openrouter") && api_key.is_none() {
                return Err(anyhow!(
                    "{} API key missing (set sleep.api_key or env var)",
                    cfg.provider
                ));
            }
            let url = openai_endpoint(&base, "/chat/completions");
            let mut body = json!({
                "model": cfg.model.trim(),
                "temperature": cfg.temperature,
                "max_tokens": max_tokens,
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": user_prompt }
                ]
            });
            if json_mode && cfg.provider == "openai" {
                body["response_format"] = json!({ "type": "json_object" });
            } else if matches!(cfg.provider.as_str(), "switchgear" | "switchyard" | "vllm")
                || (cfg.provider == "openai_compatible"
                    && (cfg.api_base.contains("127.0.0.1") || cfg.api_base.contains("localhost")))
            {
                body["chat_template_kwargs"] = json!({ "enable_thinking": false });
            }
            if let Some(effort) = reasoning_effort {
                body["reasoning_effort"] = json!(effort);
            }
            let mut req = client
                .post(&url)
                .header("content-type", "application/json")
                .json(&body);
            if let Some(key) = api_key {
                req = req.bearer_auth(key);
            }
            if cfg.provider == "openrouter" {
                req = req
                    .header("HTTP-Referer", "https://locira.local")
                    .header("X-Title", "Locira Sleep Consolidation");
            }
            let resp = req
                .send()
                .await
                .with_context(|| format!("{} request failed ({url})", cfg.provider))?;
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err(anyhow!("{} HTTP {status}: {text}", cfg.provider));
            }
            let val: Value = serde_json::from_str(&text)
                .with_context(|| format!("Invalid OpenAI-compatible JSON response: {text}"))?;
            extract_openai_text(&val)
                .ok_or_else(|| anyhow!("Response missing choices[0].message.content"))
        }
    }
}

fn extract_openai_text(val: &Value) -> Option<String> {
    let msg = val.get("choices")?.get(0)?.get("message")?;
    if let Some(s) = msg.get("content").and_then(|c| c.as_str()) {
        if !s.trim().is_empty() {
            return Some(s.to_string());
        }
    }
    if let Some(arr) = msg.get("content").and_then(|c| c.as_array()) {
        let joined: String = arr
            .iter()
            .filter_map(|p| p.get("text").and_then(|t| t.as_str()))
            .collect::<Vec<_>>()
            .join("\n");
        if !joined.trim().is_empty() {
            return Some(joined);
        }
    }
    if let Some(r) = msg.get("reasoning_content").and_then(|c| c.as_str()) {
        if !r.trim().is_empty() {
            return Some(r.to_string());
        }
    }
    if let Some(r) = msg.get("reasoning").and_then(|c| c.as_str()) {
        if !r.trim().is_empty() {
            return Some(r.to_string());
        }
    }
    None
}

pub async fn consolidate_batch(
    cfg: &SleepSection,
    items: &[SleepItemInput],
) -> Result<SleepLlmBatchOutput> {
    consolidate_batch_with_options(cfg, items, false, false).await
}

pub async fn consolidate_batch_with_options(
    cfg: &SleepSection,
    items: &[SleepItemInput],
    dream_curiosity: bool,
    reflect_self: bool,
) -> Result<SleepLlmBatchOutput> {
    if items.is_empty() {
        return Ok(SleepLlmBatchOutput::default());
    }
    let mut sys_prompt = SLEEP_SYSTEM_PROMPT.to_string();
    if dream_curiosity || reflect_self {
        sys_prompt.push_str("\n\nOptional Dream & Self-Reflection Extensions:");
        if dream_curiosity {
            sys_prompt.push_str(
                "\n- Include up to 2 `curiosity_questions`: [{\"question\":\"...\",\"topic_path\":\"domain/sub\",\"source_item_ids\":[123],\"why_interesting\":\"...\"}] probing underlying mechanisms or surprising cross-topic bridges.",
            );
        }
        if reflect_self {
            sys_prompt.push_str(
                "\n- Include up to 2 `self_reflections`: [{\"predicate\":\"likes\"|\"dislikes\"|\"curious_about\",\"object_val\":\"...\",\"valence\":0.8,\"rationale\":\"...\",\"evidence_item_ids\":[123]}] grounded strictly in observed outcomes or recurring themes in this batch.",
            );
        }
    }
    let user_prompt = format!(
        "Consolidate these {} memories:\n{}",
        items.len(),
        serde_json::to_string_pretty(items)?
    );
    let raw = send_chat_prompt(cfg, &sys_prompt, &user_prompt, 12288, true).await?;
    let json_slice = extract_json_object(&raw)
        .ok_or_else(|| anyhow!("Sleep model output did not contain a JSON object"))?;
    let parsed: SleepLlmBatchOutput = serde_json::from_str(json_slice)
        .or_else(|_| serde_json::from_str(&repair_json_escapes(json_slice)))
        .with_context(|| format!("Failed to parse sleep JSON payload: {json_slice}"))?;
    Ok(parsed)
}

const SLEEP_MERGE_SYSTEM_PROMPT: &str = r#"You are Locira's Semantic Memory Consolidation Engine.
Given pairs of memories that have high vector similarity, decide ONLY which pairs are true paraphrased duplicates expressing the same underlying fact, rule, or procedure.

STRICT RULES:
1. ONLY merge a pair when both items state the same core rule, fact, or workflow.
2. NEVER merge contradictions (e.g., conflicting values, dates, ports, or thresholds), distinct conditions/cuts/temperatures/methods, or merely related subtopics.
3. Keep the richer/clearer item as `keep_id` and the redundant item as `drop_id` (`keep_id` and `drop_id` MUST be `a_id` and `b_id` from the same input pair).
4. When merging, synthesize `merged_title` and `merged_content` preserving EVERY concrete number, ratio, unit, command, threshold, anti-pattern, and source attribution from both items without dropping details.

Respond with ONE valid JSON object ONLY:
{
  "merges": [
    {
      "keep_id": 123,
      "drop_id": 456,
      "merged_title": "optional cleaner title",
      "merged_content": "optional consolidated content preserving all numbers/ratios/attributions",
      "reason": "short explanation"
    }
  ]
}
If no pair is a true duplicate, return {"merges": []}."#;

pub async fn consolidate_duplicate_pairs(
    cfg: &SleepSection,
    pairs: &[SleepDuplicatePairInput],
) -> Result<Vec<SleepMergeDecision>> {
    if pairs.is_empty() || !cfg.is_llm_enabled() {
        return Ok(Vec::new());
    }
    let user_prompt = format!(
        "Evaluate these {} candidate duplicate memory pairs:\n{}",
        pairs.len(),
        serde_json::to_string_pretty(pairs)?
    );
    let raw = send_chat_prompt(cfg, SLEEP_MERGE_SYSTEM_PROMPT, &user_prompt, 8192, true).await?;
    let json_slice = extract_json_object(&raw)
        .ok_or_else(|| anyhow!("Sleep merge output did not contain a JSON object"))?;
    let parsed: SleepMergeBatchOutput = serde_json::from_str(json_slice)
        .or_else(|_| serde_json::from_str(&repair_json_escapes(json_slice)))
        .with_context(|| format!("Failed to parse sleep merge JSON payload: {json_slice}"))?;

    let valid = parsed
        .merges
        .into_iter()
        .filter(|m| {
            m.keep_id != m.drop_id
                && pairs.iter().any(|p| {
                    (p.a_id == m.keep_id && p.b_id == m.drop_id)
                        || (p.b_id == m.keep_id && p.a_id == m.drop_id)
                })
        })
        .map(|mut m| {
            m.merged_title = m
                .merged_title
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            m.merged_content = m
                .merged_content
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            m
        })
        .collect();
    Ok(valid)
}

fn default_curiosity_novelty() -> f64 {
    0.72
}

fn default_curiosity_relevance() -> f64 {
    0.74
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CuriosityResearchOutput {
    pub title: String,
    pub content: String,
    #[serde(default)]
    pub topic_path: Option<String>,
    #[serde(default = "default_curiosity_novelty")]
    pub novelty_score: f64,
    #[serde(default = "default_curiosity_relevance")]
    pub relevance_score: f64,
    #[serde(default)]
    pub cross_topic_bridge: bool,
    #[serde(default)]
    pub follow_up_question: Option<String>,
}

const CURIOSITY_RESEARCH_SYSTEM_PROMPT: &str = r#"You are Locira's Curiosity Synthesizer.
Given a knowledge gap or curiosity question and supporting memory snippets, synthesize a concise, grounded, provisional discovery insight.
Return ONLY a single valid JSON object matching this schema:
{
  "title": "Short descriptive discovery title",
  "content": "Concise synthesis answering the gap based on the provided context. Clearly mark hypotheses vs established facts; never invent private data.",
  "topic_path": "optional/domain/subtopic",
  "novelty_score": 0.0,
  "relevance_score": 0.0,
  "cross_topic_bridge": true,
  "follow_up_question": "optional crisp next question or null"
}"#;

pub fn parse_curiosity_research_json(raw: &str) -> Result<CuriosityResearchOutput> {
    let json_slice = extract_json_object(raw)
        .ok_or_else(|| anyhow!("Curiosity LLM output did not contain a JSON object"))?;
    let mut parsed: CuriosityResearchOutput = serde_json::from_str(json_slice)
        .or_else(|_| serde_json::from_str(&repair_json_escapes(json_slice)))
        .with_context(|| format!("Failed to parse curiosity JSON payload: {json_slice}"))?;
    parsed.title = parsed.title.trim().to_string();
    parsed.content = parsed.content.trim().to_string();
    if parsed.title.is_empty() || parsed.content.is_empty() {
        return Err(anyhow!("Curiosity LLM returned empty title or content"));
    }
    parsed.novelty_score = parsed.novelty_score.clamp(0.0, 1.0);
    parsed.relevance_score = parsed.relevance_score.clamp(0.0, 1.0);
    parsed.topic_path = parsed
        .topic_path
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    parsed.follow_up_question = parsed
        .follow_up_question
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    Ok(parsed)
}

pub async fn research_curiosity_gap(
    cfg: &SleepSection,
    gap_title: &str,
    gap_body: &str,
    context_snippets: &[(i64, String, String)],
) -> Result<CuriosityResearchOutput> {
    let mut user_prompt = format!("Curiosity Gap: {gap_title}\nPrompt: {gap_body}\n");
    if !context_snippets.is_empty() {
        user_prompt.push_str("\nRelated Memory Snippets:\n");
        for (id, title, excerpt) in context_snippets {
            user_prompt.push_str(&format!("- [#{id}] {title}: {excerpt}\n"));
        }
    }
    let raw = send_chat_prompt(cfg, CURIOSITY_RESEARCH_SYSTEM_PROMPT, &user_prompt, 8192, true).await?;
    parse_curiosity_research_json(&raw)
}

pub async fn test_sleep_model(cfg: &SleepSection) -> SleepModelTestResult {
    let t0 = Instant::now();
    let endpoint = endpoint_preview(cfg);
    if cfg.provider == "cpu_default" {
        return SleepModelTestResult {
            ok: true,
            provider: cfg.provider.clone(),
            model: cfg.model.clone(),
            endpoint,
            latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
            sample: Some("CPU deterministic heuristic active (no network required).".into()),
            error: None,
        };
    }

    match send_chat_prompt(
        cfg,
        "You are a concise health-check responder.",
        "Reply with OK and nothing else.",
        48,
        false,
    )
    .await
    {
        Ok(reply) => {
            let trimmed: String = reply.trim().chars().take(120).collect();
            SleepModelTestResult {
                ok: true,
                provider: cfg.provider.clone(),
                model: cfg.model.clone(),
                endpoint,
                latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
                sample: Some(trimmed),
                error: None,
            }
        }
        Err(e) => SleepModelTestResult {
            ok: false,
            provider: cfg.provider.clone(),
            model: cfg.model.clone(),
            endpoint,
            latency_ms: t0.elapsed().as_secs_f64() * 1000.0,
            sample: None,
            error: Some(e.to_string()),
        },
    }
}

pub fn curated_models_for(provider: &str) -> Vec<String> {
    match provider {
        "cpu_default" => vec!["cpu_default".into()],
        "switchgear" | "switchyard" => vec![
            "qwen4".into(),
            "inkling2-mini".into(),
            "qwen3.8-iqr4".into(),
            "qwen3-coder-next".into(),
            "gpt-oss-20b".into(),
        ],
        "ollama" => vec![
            "qwen2.5:7b".into(),
            "llama3.2:3b".into(),
            "qwen3:8b".into(),
        ],
        "openai_compatible" => vec![
            "qwen4".into(),
            "qwen2.5:7b".into(),
            "llama3.2:3b".into(),
        ],
        "openai" => vec![
            "gpt-4o-mini".into(),
            "gpt-4.1-mini".into(),
            "gpt-4.1-nano".into(),
        ],
        "anthropic" => vec![
            "claude-3-5-haiku-latest".into(),
            "claude-sonnet-4-20250514".into(),
            "claude-3-7-sonnet-latest".into(),
        ],
        "gemini" => vec![
            "gemini-2.5-flash".into(),
            "gemini-2.5-pro".into(),
            "gemini-2.0-flash".into(),
        ],
        "openrouter" => vec![
            "qwen/qwen-2.5-72b-instruct".into(),
            "openai/gpt-4o-mini".into(),
            "anthropic/claude-3.5-haiku".into(),
        ],
        _ => vec![],
    }
}

pub async fn fetch_provider_models(cfg: &SleepSection) -> SleepModelsListResult {
    if cfg.provider == "cpu_default" {
        return SleepModelsListResult {
            ok: true,
            provider: cfg.provider.clone(),
            models: curated_models_for("cpu_default"),
            source: "builtin".into(),
            error: None,
        };
    }

    let base = cfg.effective_api_base();
    let client = match build_client_for_url(cfg.timeout_secs.min(15), &base) {
        Ok(c) => c,
        Err(e) => {
            return SleepModelsListResult {
                ok: false,
                provider: cfg.provider.clone(),
                models: curated_models_for(&cfg.provider),
                source: "curated_fallback".into(),
                error: Some(e.to_string()),
            };
        }
    };
    let api_key = cfg.resolve_api_key();

    let fetched: Result<Vec<String>> = match cfg.provider.as_str() {
        "anthropic" => {
            if let Some(key) = api_key {
                let url = anthropic_models_endpoint(&base);
                let resp = client
                    .get(&url)
                    .header("x-api-key", key)
                    .header("anthropic-version", "2023-06-01")
                    .send()
                    .await;
                match resp {
                    Ok(r) if r.status().is_success() => {
                        let val: Value = r.json().await.unwrap_or_default();
                        let mut ids: Vec<String> = val
                            .get("data")
                            .and_then(|d| d.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|x| x.get("id").and_then(|s| s.as_str()))
                                    .map(|s| s.to_string())
                                    .collect()
                            })
                            .unwrap_or_default();
                        if ids.is_empty() {
                            ids = curated_models_for("anthropic");
                        }
                        Ok(ids)
                    }
                    Ok(r) => Err(anyhow!("Anthropic HTTP {}", r.status())),
                    Err(e) => Err(e.into()),
                }
            } else {
                Err(anyhow!("No API key set; showing curated Anthropic models"))
            }
        }
        "gemini" => {
            if let Some(key) = api_key {
                let url = gemini_models_endpoint(&base);
                let resp = client.get(&url).header("x-goog-api-key", key).send().await;
                match resp {
                    Ok(r) if r.status().is_success() => {
                        let val: Value = r.json().await.unwrap_or_default();
                        let mut ids: Vec<String> = val
                            .get("models")
                            .and_then(|d| d.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|x| x.get("name").and_then(|s| s.as_str()))
                                    .map(|s| s.trim_start_matches("models/").to_string())
                                    .filter(|s| s.contains("gemini"))
                                    .collect()
                            })
                            .unwrap_or_default();
                        if ids.is_empty() {
                            ids = curated_models_for("gemini");
                        }
                        Ok(ids)
                    }
                    Ok(r) => Err(anyhow!("Gemini HTTP {}", r.status())),
                    Err(e) => Err(e.into()),
                }
            } else {
                Err(anyhow!("No API key set; showing curated Gemini models"))
            }
        }
        "ollama" => {
            let probed = crate::model_probe::probe_endpoint(&base, api_key.as_deref(), 4000).await;
            if !probed.models.is_empty() {
                Ok(probed.models.into_iter().map(|m| m.id).collect())
            } else if let Some(err) = probed.error {
                Err(anyhow!(err))
            } else {
                Err(anyhow!("Ollama endpoint returned empty model list"))
            }
        }
        _ => {
            let url = openai_endpoint(&base, "/models");
            let mut req = client.get(&url);
            if let Some(ref key) = api_key {
                req = req.bearer_auth(key);
            }
            let direct = match req.send().await {
                Ok(r) if r.status().is_success() => {
                    let val: Value = r.json().await.unwrap_or_default();
                    let ids: Vec<String> = val
                        .get("data")
                        .and_then(|d| d.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.get("id").and_then(|s| s.as_str()))
                                .map(|s| s.to_string())
                                .collect()
                        })
                        .unwrap_or_default();
                    if ids.is_empty() {
                        Err(anyhow!("Endpoint returned empty model list"))
                    } else {
                        Ok(ids)
                    }
                }
                Ok(r) => Err(anyhow!("HTTP {} from {url}", r.status())),
                Err(e) => Err(e.into()),
            };
            if direct.is_ok() {
                direct
            } else if matches!(cfg.provider.as_str(), "openai_compatible" | "switchgear" | "switchyard") {
                let probed = crate::model_probe::probe_endpoint(&base, api_key.as_deref(), 4000).await;
                if !probed.models.is_empty() {
                    Ok(probed.models.into_iter().map(|m| m.id).collect())
                } else {
                    direct
                }
            } else {
                direct
            }
        }
    };

    match fetched {
        Ok(models) => SleepModelsListResult {
            ok: true,
            provider: cfg.provider.clone(),
            models,
            source: "live_api".into(),
            error: None,
        },
        Err(e) => SleepModelsListResult {
            ok: false,
            provider: cfg.provider.clone(),
            models: curated_models_for(&cfg.provider),
            source: "curated_fallback".into(),
            error: Some(e.to_string()),
        },
    }
}

pub const AUDIT_COLLISIONS_SYSTEM_PROMPT: &str = r#"You are Locira's Adversarial Cross-Chunk Collision Auditor.
Given a topic cluster of up to 10 memories from the same store, find pairwise collisions across 4 axes:
1. `collides_at_limit`: boundary limits (e.g., setting a bare parameter like Omega_Lambda -> 0 triggers a no-go theorem in another item) or observable-scope mismatches (combined effective observable vs. isolated component).
2. `incompatible_parameterization`: distinct coordinate bases/parameterizations (e.g., linear-z vs. CPL w_a) that cannot share a comparison column without flagging the transformation.
3. `caveat_for`: correlated multi-parameter posteriors (>=2D ellipses/covariances) where 1D marginal error bars are misleading.
4. `contradicts`: factual, sign, author-attribution (primary vs. review authors), or duplicate taxonomy conflicts; emit `playbook_challenges` when newer verified evidence contradicts an older playbook.

Rules:
- Emit `playbook_challenges` **ONLY** when another memory provides verified evidence that a playbook is **factually wrong, contains an incorrect formula/sign/API/citation, or gives actively harmful/contradicted instructions**.
- **NEVER** emit `playbook_challenges` (or `contradicts`) merely because Playbook A addresses one failure mode/scope and does not mention an orthogonal edge case covered by Playbook B. If Playbook B adds a secondary condition or nuance to Playbook A without invalidating Playbook A, emit at most a single `caveat_for` edge (or nothing) and leave `playbook_challenges` empty (`[]`).
- Prefer high precision over recall: returning empty arrays `{"edges": [], "schema_patches": [], "playbook_challenges": []}` is the expected default when items in a cluster are complementary rather than conflicting.
- `reason` MUST be concise (1-2 sentences), self-contained, and MUST NEVER contain raw `#ID`s (like `#123` or `Playbook #45`).
- Respond with ONE valid JSON object ONLY:
{
  "edges": [
    { "src_id": 123, "dst_id": 456, "rel": "collides_at_limit", "reason": "..." }
  ],
  "schema_patches": [
    {
      "item_id": 123,
      "parameterization": "...",
      "dimensionality_caveat": "...",
      "attribution_scope": "...",
      "limiting_cases": ["..."]
    }
  ],
  "playbook_challenges": [
    {
      "stale_playbook_id": 456,
      "contradicting_item_id": 123,
      "recommended_action": "demote_playbook",
      "reason": "..."
    }
  ]
}"#;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CollisionAuditEdge {
    pub src_id: i64,
    pub dst_id: i64,
    pub rel: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CollisionSchemaPatch {
    pub item_id: i64,
    #[serde(default)]
    pub parameterization: Option<String>,
    #[serde(default)]
    pub dimensionality_caveat: Option<String>,
    #[serde(default)]
    pub attribution_scope: Option<String>,
    #[serde(default)]
    pub limiting_cases: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PlaybookChallenge {
    pub stale_playbook_id: i64,
    pub contradicting_item_id: i64,
    #[serde(default)]
    pub recommended_action: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CollisionAuditOutput {
    #[serde(default)]
    pub edges: Vec<CollisionAuditEdge>,
    #[serde(default)]
    pub schema_patches: Vec<CollisionSchemaPatch>,
    #[serde(default)]
    pub playbook_challenges: Vec<PlaybookChallenge>,
}

pub fn strip_raw_internal_ids(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'#' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            continue;
        }
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub async fn audit_topic_cluster_collisions(
    cfg: &SleepSection,
    items: &[SleepItemInput],
) -> anyhow::Result<CollisionAuditOutput> {
    if items.len() < 2 {
        return Ok(CollisionAuditOutput::default());
    }
    let user_prompt = format!(
        "Audit this topic cluster of {} memories for cross-chunk collisions:\n{}",
        items.len(),
        serde_json::to_string_pretty(items)?
    );
    let raw = send_chat_prompt(cfg, AUDIT_COLLISIONS_SYSTEM_PROMPT, &user_prompt, 8192, true).await?;
    let cleaned = extract_json_object(&raw)
        .ok_or_else(|| anyhow::anyhow!("collision audit output did not contain a JSON object"))?;
    let mut parsed: CollisionAuditOutput = serde_json::from_str(cleaned)
        .or_else(|_| serde_json::from_str(&repair_json_escapes(cleaned)))
        .map_err(|e| anyhow::anyhow!("collision audit JSON parse failed: {} | raw={}", e, cleaned))?;

    let valid_ids: std::collections::HashSet<i64> = items.iter().map(|it| it.id).collect();
    parsed.edges.retain(|e| {
        e.src_id != e.dst_id
            && valid_ids.contains(&e.src_id)
            && valid_ids.contains(&e.dst_id)
            && crate::types::COLLISION_RELS.contains(&e.rel.as_str())
    });
    for e in &mut parsed.edges {
        e.reason = strip_raw_internal_ids(&e.reason);
    }
    parsed.schema_patches.retain(|p| valid_ids.contains(&p.item_id));
    parsed.playbook_challenges.retain(|c| {
        valid_ids.contains(&c.stale_playbook_id) && valid_ids.contains(&c.contradicting_item_id)
    });
    for c in &mut parsed.playbook_challenges {
        c.reason = strip_raw_internal_ids(&c.reason);
    }
    Ok(parsed)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AmbientDistillCard {
    pub title: String,
    pub content: String,
    #[serde(default)]
    pub brain_region: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub topic_path: Option<String>,
    #[serde(default)]
    pub signal_type: Option<String>,
    #[serde(default)]
    pub salience: Option<f64>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct AmbientDistillBatchOutput {
    #[serde(default)]
    cards: Vec<AmbientDistillCard>,
}

pub const AMBIENT_DISTILL_SYSTEM_PROMPT: &str = r#"You are Locira's Everyday Knowledge Distiller.
Extract compact, standalone, offline-ready knowledge cards ONLY from genuinely reusable high-signal turns:
1. Mistake or correction: a user corrected an assumption, or a command/test failed and was then fixed with a verified root cause.
2. External lookup or discovery: web research, docs, code, or config inspection revealed concrete facts, flags, formulas, or behavior.
3. Explicit architectural rule or decision.

Return {"cards": []} for small talk, greetings, acknowledgements, routine status chatter, or raw unedited log dumps.

STRICT RULES:
- Reject Hollow Knowledge Pointers: never replace actual technical knowledge with lazy stubs like "check the docs at https://...", "refer to the FCC chart", "consult the manual", "see the wiki page", or citation brackets like [1]. Always embed the actual commands, flags, formulas, numbers, thresholds, file paths, or rules directly so technical knowledge works offline.
- Preserve Actionable Operational Links & Local Endpoints: DO keep real URLs, IPs, and ports when the address itself is operational or requested data — including local/LAN IPs and ports (127.0.0.1, localhost, 192.168.x.x, 10.x.x.x, 172.16-31.x.x, .local, .lan, NAS/Proxmox/Home Assistant), API endpoints, online tools, dashboards, status/news feeds, repo/issue links, or curated lists — alongside a crisp description of what the link/service does. Never include credentials in URLs.
- Format: write one compact, dense, standalone paragraph of natural prose per card. Never use boilerplate section prefixes or raw internal numeric IDs.
- Anchors first: use a crisp single-topic canonical title packed with exact technical anchors, and state the exact rule, command, formula, endpoint, or threshold in the first sentence.
- Smart brain_region routing:
  - "pfc" (kind "rule") for exact rules, commands, flags, formulas, thresholds, configs, and verified fixes.
  - "neocortex" (kind "fact") for concepts, mechanisms, and architecture explanations.
  - "amygdala" (kind "warning") ONLY for genuine high-severity footguns, data-loss risks, or silent traps — never in bulk.

Respond with ONE valid JSON object ONLY matching:
{
  "cards": [
    {
      "title": "concise anchor-rich single-topic title",
      "content": "one compact, dense, standalone paragraph of offline-ready prose",
      "brain_region": "pfc",
      "kind": "rule",
      "topic_path": "domain/subtopic",
      "signal_type": "correction",
      "salience": 0.85,
      "tags": ["domain", "subtopic"]
    }
  ]
}"#;

const AMBIENT_REWRITE_OFFLINE_PROMPT: &str = r#"Rewrite the memory note into one compact, dense, standalone paragraph of natural prose.
Remove citation brackets like [1] and hollow knowledge pointers such as "check the docs at https://...", "refer to the manual", "consult the chart", or "see the wiki page", embedding the actual commands, flags, numbers, formulas, and rules directly.
Preserve actionable operational links and local/LAN endpoints (127.0.0.1, localhost, 192.168.x.x, 10.x.x.x, .local, .lan, API endpoints, dashboards, online tools, status/news feeds) when described alongside what they do, with zero embedded credentials.
Output ONLY the rewritten plain-text note with no JSON wrapper or boilerplate labels."#;

pub fn parse_ambient_distill_json(raw: &str) -> Result<Vec<AmbientDistillCard>> {
    let json_slice = extract_json_object(raw)
        .ok_or_else(|| anyhow!("Ambient distill output did not contain a JSON object"))?;
    let repaired = repair_json_escapes(json_slice);
    let parsed: AmbientDistillBatchOutput = serde_json::from_str(&repaired)
        .or_else(|_| serde_json::from_str(json_slice))
        .with_context(|| format!("Failed to parse ambient distill JSON payload: {json_slice}"))?;
    let cards = parsed
        .cards
        .into_iter()
        .map(|mut c| {
            c.title = c.title.trim().to_string();
            c.content = c.content.trim().to_string();
            c.brain_region = c
                .brain_region
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty());
            c.kind = c
                .kind
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty());
            c.topic_path = c
                .topic_path
                .map(|s| s.trim().trim_matches('/').to_string())
                .filter(|s| !s.is_empty());
            c.signal_type = c
                .signal_type
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty());
            c
        })
        .filter(|c| !c.title.is_empty() && !c.content.is_empty())
        .collect();
    Ok(cards)
}

pub async fn distill_ambient_window(
    cfg: &SleepSection,
    agent: &str,
    scrubbed_window: &str,
    signal_hint: &str,
) -> Result<Vec<AmbientDistillCard>> {
    // Defense-in-depth: scrub secrets strictly before any bytes leave memory.
    let safe_window = crate::scrubber::scrub_secrets(scrubbed_window);
    if safe_window.trim().is_empty() {
        return Ok(Vec::new());
    }
    let user_prompt = format!(
        "Agent: {agent}\nDetected signal: {signal_hint}\n\nTranscript window:\n{safe_window}"
    );
    let raw = send_chat_prompt_with_options(
        cfg,
        AMBIENT_DISTILL_SYSTEM_PROMPT,
        &user_prompt,
        2048,
        true,
        Some("low"),
    )
    .await?;
    parse_ambient_distill_json(&raw)
}

pub async fn rewrite_ambient_card_offline(
    cfg: &SleepSection,
    title: &str,
    content: &str,
) -> Result<String> {
    let safe_title = crate::scrubber::scrub_secrets(title);
    let safe_content = crate::scrubber::scrub_secrets(content);
    let user_prompt = format!("Title: {safe_title}\nContent: {safe_content}");
    let raw = send_chat_prompt_with_options(
        cfg,
        AMBIENT_REWRITE_OFFLINE_PROMPT,
        &user_prompt,
        512,
        false,
        Some("low"),
    )
    .await?;
    Ok(raw.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::LociraConfig;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_mock_json_server(
        expected_path: &'static str,
        expected_header: Option<(&'static str, &'static str)>,
        response_json: String,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");
        let handle = tokio::spawn(async move {
            if let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = vec![0u8; 16384];
                let n = stream.read(&mut buf).await.unwrap_or(0);
                let req_str = String::from_utf8_lossy(&buf[..n]).to_string();
                let first_line = req_str.lines().next().unwrap_or("");
                assert!(
                    first_line.contains(expected_path),
                    "expected path {expected_path} in request line: {first_line}"
                );
                if let Some((hk, hv)) = expected_header {
                    let needle = format!("{}: {}", hk.to_ascii_lowercase(), hv);
                    assert!(
                        req_str.to_ascii_lowercase().contains(&needle.to_ascii_lowercase()),
                        "expected header {needle} in:\n{req_str}"
                    );
                }
                let http_resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    response_json.len(),
                    response_json
                );
                let _ = stream.write_all(http_resp.as_bytes()).await;
            }
        });
        (base, handle)
    }

    #[test]
    fn extract_json_handles_qwen_think_blocks_and_fences() {
        let raw = r#"<think>
Let me reason about JSON: {"fake": true}
</think>
```json
{
  "items": [{"id": 7, "brain_region": "pfc", "summary_l0": "Use \"{braces}\" safely"}],
  "edges": [],
  "lessons": []
}
```"#;
        let slice = extract_json_object(raw).expect("should find JSON");
        let parsed: SleepLlmBatchOutput = serde_json::from_str(slice).unwrap();
        assert_eq!(parsed.items.len(), 1);
        assert_eq!(parsed.items[0].id, 7);
        assert_eq!(parsed.items[0].brain_region.as_deref(), Some("pfc"));
    }

    #[test]
    fn sleep_config_masks_keys_and_resolves_env() {
        let mut cfg = LociraConfig::default();
        cfg.sleep.provider = "openai".into();
        cfg.sleep.model = "gpt-4o-mini".into();
        cfg.sleep.api_key = "sk-secret-value-9988".into();

        let map = cfg.to_settings_map();
        assert!(!map.contains_key("sleep.api_key"));
        assert_eq!(map["sleep.api_key_set"], json!(true));
        let hint = map["sleep.api_key_hint"].as_str().unwrap();
        assert!(!hint.contains("secret"));
        assert!(hint.starts_with("sk-s") && hint.ends_with("9988"));
        assert_eq!(cfg.sleep.resolve_api_key().as_deref(), Some("sk-secret-value-9988"));

        // env: reference resolution
        let var_name = "LOCIRA_TEST_SLEEP_KEY";
        unsafe {
            std::env::set_var(var_name, "env-resolved-token-42");
        }
        cfg.sleep.api_key = format!("env:{var_name}");
        assert_eq!(
            cfg.sleep.resolve_api_key().as_deref(),
            Some("env-resolved-token-42")
        );
        assert_eq!(cfg.sleep.api_key_hint(), format!("env:{var_name}"));
        unsafe {
            std::env::remove_var(var_name);
        }
    }

    #[tokio::test]
    async fn openai_switchgear_adapter_parses_batch() {
        let inner = json!({
            "items": [{
                "id": 10,
                "kind": "decision",
                "brain_region": "neocortex",
                "summary_l0": "Architecture decision",
                "summary_l1": "Use WAL mode for concurrent reads.",
                "topic_path": "architecture/sqlite"
            }],
            "edges": [{"src_id": 10, "dst_id": 11, "rel": "supports", "weight": 0.9}],
            "lessons": [{
                "title": "Enable SQLite WAL mode",
                "trigger_pattern": "configuring embedded sqlite",
                "procedure_text": "Set journal_mode=WAL on connection open",
                "anti_pattern": "DELETE mode under concurrent readers",
                "scope": "universal"
            }]
        });
        let resp = json!({
            "choices": [{
                "message": {
                    "content": format!("<think>analyzing</think>\n{}", inner.to_string())
                }
            }]
        })
        .to_string();

        let (base, handle) = spawn_mock_json_server("/v1/chat/completions", None, resp).await;
        let cfg = SleepSection {
            provider: "switchgear".into(),
            model: "qwen4".into(),
            api_base: format!("{base}/v1"),
            ..Default::default()
        };
        let out = consolidate_batch(
            &cfg,
            &[SleepItemInput {
                id: 10,
                store: "project".into(),
                kind: "fact".into(),
                brain_region: "hippocampus".into(),
                title: "SQLite choice".into(),
                content: "We chose WAL mode.".into(),
            }],
        )
        .await
        .unwrap();

        handle.await.unwrap();
        assert_eq!(out.items[0].brain_region.as_deref(), Some("neocortex"));
        assert_eq!(out.edges.len(), 1);
        assert_eq!(out.lessons.len(), 1);
        assert_eq!(out.lessons[0].title, "Enable SQLite WAL mode");
    }

    #[tokio::test]
    async fn anthropic_adapter_parses_messages_api() {
        let resp = json!({
            "content": [{
                "type": "text",
                "text": r#"{"items":[{"id":1,"kind":"rule","brain_region":"pfc"}],"edges":[],"lessons":[]}"#
            }]
        })
        .to_string();

        let (base, handle) =
            spawn_mock_json_server("/v1/messages", Some(("x-api-key", "ant-test-key")), resp).await;
        let cfg = SleepSection {
            provider: "anthropic".into(),
            model: "claude-3-5-haiku-latest".into(),
            api_base: base,
            api_key: "ant-test-key".into(),
            ..Default::default()
        };
        let out = consolidate_batch(
            &cfg,
            &[SleepItemInput {
                id: 1,
                store: "permanent".into(),
                kind: "fact".into(),
                brain_region: "hippocampus".into(),
                title: "Rule".into(),
                content: "Always benchmark.".into(),
            }],
        )
        .await
        .unwrap();

        handle.await.unwrap();
        assert_eq!(out.items[0].kind.as_deref(), Some("rule"));
        assert_eq!(out.items[0].brain_region.as_deref(), Some("pfc"));
    }

    #[tokio::test]
    async fn gemini_adapter_parses_generate_content_api() {
        let resp = json!({
            "candidates": [{
                "content": {
                    "parts": [{
                        "text": r#"{"items":[{"id":2,"kind":"warning","brain_region":"amygdala"}],"edges":[],"lessons":[]}"#
                    }]
                }
            }]
        })
        .to_string();

        let (base, handle) = spawn_mock_json_server(
            "/v1beta/models/gemini-2.5-flash:generateContent",
            Some(("x-goog-api-key", "gem-test-key")),
            resp,
        )
        .await;
        let cfg = SleepSection {
            provider: "gemini".into(),
            model: "gemini-2.5-flash".into(),
            api_base: base,
            api_key: "gem-test-key".into(),
            ..Default::default()
        };
        let out = consolidate_batch(
            &cfg,
            &[SleepItemInput {
                id: 2,
                store: "project".into(),
                kind: "fact".into(),
                brain_region: "hippocampus".into(),
                title: "Pitfall".into(),
                content: "Do not skip checks.".into(),
            }],
        )
        .await
        .unwrap();

        handle.await.unwrap();
        assert_eq!(out.items[0].kind.as_deref(), Some("warning"));
        assert_eq!(out.items[0].brain_region.as_deref(), Some("amygdala"));
    }

    #[tokio::test]
    async fn sleep_llm_parses_extracted_atomic_facts() {
        let resp = json!({
            "choices": [{
                "message": {
                    "content": r#"{"items":[],"edges":[],"lessons":[],"facts":[{"source_item_id":7,"title":"Zara boots exchange pending pickup","content":"Exchanged replacement boots at Zara; waiting for pickup.","topic_path":"shopping/clothing","event_date":"2023-02-15"}]}"#
                }
            }]
        })
        .to_string();

        let (base, handle) = spawn_mock_json_server("/v1/chat/completions", None, resp).await;
        let cfg = SleepSection {
            provider: "openai_compatible".into(),
            model: "Qwen4-35B-A3B-Unbound".into(),
            api_base: base,
            ..Default::default()
        };
        let out = consolidate_batch(
            &cfg,
            &[SleepItemInput {
                id: 7,
                store: "project".into(),
                kind: "episode".into(),
                brain_region: "hippocampus".into(),
                title: "Session 31".into(),
                content: "Still need to pick up my replacement Zara boots from 2/15.".into(),
            }],
        )
        .await
        .unwrap();

        handle.await.unwrap();
        assert_eq!(out.facts.len(), 1);
        assert_eq!(out.facts[0].source_item_id, Some(7));
        assert_eq!(out.facts[0].event_date.as_deref(), Some("2023-02-15"));
    }

    #[test]
    fn sleep_llm_parses_optional_dream_curiosity_and_self_reflections() {
        let raw = r#"{
            "items": [],
            "edges": [],
            "lessons": [],
            "curiosity_questions": [{
                "question": "Why does white miso amplify brown butter in pan sauces?",
                "topic_path": "cooking/flavor",
                "source_item_ids": [12],
                "why_interesting": "Fermented glutamates + Maillard lactones"
            }],
            "self_reflections": [{
                "predicate": "likes",
                "object_val": "acid + fermented umami balance",
                "valence": 0.9,
                "rationale": "Repeated kitchen wins",
                "evidence_item_ids": [12]
            }]
        }"#;
        let parsed: SleepLlmBatchOutput = serde_json::from_str(raw).unwrap();
        assert_eq!(parsed.curiosity_questions.len(), 1);
        assert_eq!(parsed.self_reflections.len(), 1);
        assert_eq!(parsed.self_reflections[0].predicate, "likes");
    }

    #[test]
    fn curiosity_research_parser_extracts_valid_output() {
        let raw = "<think>reasoning</think>\n```json\n{\"title\":\"Miso-Lemon Umami Synergy\",\"content\":\"Glutamates amplify volatile citrus esters while acid cuts lipid saturation.\",\"topic_path\":\"cooking/sauces\",\"novelty_score\":1.4,\"relevance_score\":0.88,\"cross_topic_bridge\":true,\"follow_up_question\":\"What ratio balances unsalted butter?\"}\n```";
        let out = parse_curiosity_research_json(raw).unwrap();
        assert_eq!(out.title, "Miso-Lemon Umami Synergy");
        assert!((out.novelty_score - 1.0).abs() < 1e-9);
        assert!((out.relevance_score - 0.88).abs() < 1e-9);
        assert!(out.cross_topic_bridge);
        assert_eq!(out.topic_path.as_deref(), Some("cooking/sauces"));
        assert_eq!(
            out.follow_up_question.as_deref(),
            Some("What ratio balances unsalted butter?")
        );
    }

    #[tokio::test]
    async fn consolidate_duplicate_pairs_validates_pairs_and_rejects_out_of_pair_ids() {
        let resp = json!({
            "choices": [{
                "message": {
                    "content": serde_json::to_string(&json!({
                        "merges": [
                            {
                                "keep_id": 340,
                                "drop_id": 149,
                                "merged_title": "Dry-brine poultry with baking powder + salt at 3-4:1 ratio",
                                "merged_content": "Kosher salt + baking powder at 3-4:1 (1 Tbsp salt + 1 tsp BP per bird). Serious Eats found baking soda adds metallic bitterness.",
                                "reason": "Paraphrased duplicate of same poultry dry-brine formula"
                            },
                            {
                                "keep_id": 999,
                                "drop_id": 149,
                                "reason": "Hallucinated ID should be filtered out"
                            },
                            {
                                "keep_id": 149,
                                "drop_id": 149,
                                "reason": "Self-merge should be filtered out"
                            }
                        ]
                    })).unwrap()
                }
            }]
        })
        .to_string();

        let (base, handle) = spawn_mock_json_server("/v1/chat/completions", None, resp).await;
        let cfg = SleepSection {
            provider: "openai_compatible".into(),
            model: "Qwen4-35B-A3B-Unbound".into(),
            api_base: base,
            ..Default::default()
        };
        let merges = consolidate_duplicate_pairs(
            &cfg,
            &[SleepDuplicatePairInput {
                a_id: 149,
                a_kind: "fact".into(),
                a_title: "BP ratio".into(),
                a_content: "3-4:1 salt to BP".into(),
                b_id: 340,
                b_kind: "fact".into(),
                b_title: "Poultry dry brine".into(),
                b_content: "Kosher salt + BP 3-4:1".into(),
                similarity: 0.90,
            }],
        )
        .await
        .unwrap();

        handle.await.unwrap();
        assert_eq!(merges.len(), 1);
        assert_eq!(merges[0].keep_id, 340);
        assert_eq!(merges[0].drop_id, 149);
        assert!(merges[0]
            .merged_content
            .as_deref()
            .unwrap()
            .contains("Serious Eats"));
    }

    #[test]
    fn repair_json_escapes_handles_latex_and_regex_while_preserving_valid_escapes() {
        let raw = r#"{"cards":[{"title":"Formula & Regex","content":"Use \frac{a}{b}, \theta \neq 0, \beta = 2, \rho \approx 1.0, \sqrt{x}, \d+, \s+, \u03a9, and \\frac{1}{2}\nNext line"}]}"#;
        let repaired = repair_json_escapes(raw);
        let cards = parse_ambient_distill_json(raw).expect("should parse repaired LaTeX/regex JSON");
        assert_eq!(cards.len(), 1);
        let c = &cards[0].content;
        assert!(c.contains(r"\frac{a}{b}"), "lost \\frac: {c} (repaired={repaired})");
        assert!(c.contains(r"\theta"), "lost \\theta: {c}");
        assert!(c.contains(r"\neq"), "lost \\neq: {c}");
        assert!(c.contains(r"\beta"), "lost \\beta: {c}");
        assert!(c.contains(r"\rho"), "lost \\rho: {c}");
        assert!(c.contains(r"\sqrt{x}"), "lost \\sqrt: {c}");
        assert!(c.contains(r"\d+"), "lost \\d+: {c}");
        assert!(c.contains(r"\s+"), "lost \\s+: {c}");
        assert!(c.contains('Ω'), "lost \\u03a9 decoding: {c}");
        assert!(c.contains(r"\frac{1}{2}"), "already-escaped \\\\frac altered: {c}");
        assert!(c.contains('\n'), "legitimate \\nNext line should stay newline: {c}");
    }

    #[test]
    fn ambient_distill_prompt_has_no_word_ranges_or_boilerplate_labels() {
        let range_re = regex::Regex::new(r"\d+\s*[-–]\s*\d+\s*words?").unwrap();
        assert!(
            !range_re.is_match(AMBIENT_DISTILL_SYSTEM_PROMPT),
            "prompt must not specify word-count ranges"
        );
        for banned in ["TRIGGER:", "FAILURE:", "FIX:", "VERIFY:"] {
            assert!(
                !AMBIENT_DISTILL_SYSTEM_PROMPT.contains(banned),
                "prompt must not contain boilerplate label {banned}"
            );
        }
    }

    #[tokio::test]
    async fn distill_ambient_window_sends_low_reasoning_scrubs_and_repairs_json() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");
        let raw_secret = "sk-supersecretkey1234567890abcdefghij";
        let handle = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 32768];
            let n = stream.read(&mut buf).await.unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let body = req.split("\r\n\r\n").nth(1).unwrap_or("");
            assert!(
                body.contains("\"reasoning_effort\":\"low\"")
                    || body.contains("\"reasoning_effort\": \"low\""),
                "missing reasoning_effort=low in body: {body}"
            );
            assert!(
                !body.contains("sk-supersecretkey1234567890"),
                "raw secret leaked to LLM request body: {body}"
            );
            assert!(
                body.contains("[REDACTED_SECRET:API_TOKEN]"),
                "expected redacted marker in LLM request body: {body}"
            );
            let inner = "{\"cards\":[{\"title\":\"Euler Totient Power\",\"content\":\"For gcd(a,n)=1, use \\frac{1}{p} and \\theta \\neq 0 with \\d+ digits.\",\"brain_region\":\"pfc\",\"kind\":\"rule\",\"signal_type\":\"tool_lookup\"}]}";
            let resp = json!({
                "choices": [{
                    "message": { "content": inner }
                }]
            })
            .to_string();
            let http = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp.len(),
                resp
            );
            let _ = stream.write_all(http.as_bytes()).await;
        });

        let cfg = SleepSection {
            provider: "switchgear".into(),
            model: "mistral-nano".into(),
            api_base: format!("{base}/v1"),
            ..Default::default()
        };
        let cards = distill_ambient_window(
            &cfg,
            "claude-code",
            &format!("User: inspect formula with token {raw_secret}"),
            "tool_lookup",
        )
        .await
        .unwrap();
        handle.await.unwrap();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].brain_region.as_deref(), Some("pfc"));
        assert!(cards[0].content.contains(r"\frac{1}{p}"));
        assert!(cards[0].content.contains(r"\theta"));
        assert!(cards[0].content.contains(r"\neq"));
        assert!(cards[0].content.contains(r"\d+"));
    }
}
