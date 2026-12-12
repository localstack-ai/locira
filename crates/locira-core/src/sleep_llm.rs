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
- fact, decision, playbook, lesson, rule, preference, comet, episode, warning, project_ref

Valid `brain_region` values:
- pfc (executive rules, preferences, goals, upcoming deadlines/comets)
- hippocampus (active working notes, project episodes, candidate/probationary lessons)
- neocortex (permanent semantic facts, architectural knowledge, project_ref portals)
- basal_ganglia (proven how-to workflows & graduated procedures)
- occipital (visual media, diagrams, screenshots)
- temporal (audio memos, transcripts, ingested prose documents)
- amygdala (warnings, failure alerts, anti-patterns, pitfalls)

Valid `rel` values for `edges`:
- supports, relates_to, caused_by, fixes, contradicts, similar_to, supersedes, part_of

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
Keep `lessons` empty unless a clear repeatable procedural pattern appears. Extract concise atomic `facts` only when memories contain concrete personal facts, purchases, activities, counts, preferences, or status updates."#;

fn build_client(timeout_secs: u64) -> Result<Client> {
    Client::builder()
        .timeout(Duration::from_secs(timeout_secs.clamp(5, 300)))
        .build()
        .map_err(Into::into)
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

async fn send_chat_prompt(
    cfg: &SleepSection,
    system_prompt: &str,
    user_prompt: &str,
    max_tokens: u32,
    json_mode: bool,
) -> Result<String> {
    if cfg.provider == "cpu_default" {
        return Err(anyhow!("sleep provider is set to cpu_default"));
    }
    if cfg.model.trim().is_empty() {
        return Err(anyhow!("sleep.model is empty"));
    }

    let client = build_client(cfg.timeout_secs)?;
    let base = cfg.effective_api_base();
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
            } else if matches!(cfg.provider.as_str(), "switchgear" | "switchyard" | "openai_compatible") {
                body["chat_template_kwargs"] = json!({ "enable_thinking": false });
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
    let raw = send_chat_prompt(cfg, &sys_prompt, &user_prompt, 4096, true).await?;
    let json_slice = extract_json_object(&raw)
        .ok_or_else(|| anyhow!("Sleep model output did not contain a JSON object"))?;
    let parsed: SleepLlmBatchOutput = serde_json::from_str(json_slice)
        .with_context(|| format!("Failed to parse sleep JSON payload: {json_slice}"))?;
    Ok(parsed)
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
    let raw = send_chat_prompt(cfg, CURIOSITY_RESEARCH_SYSTEM_PROMPT, &user_prompt, 900, true).await?;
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
        24,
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

    let client = match build_client(cfg.timeout_secs.min(15)) {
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
    let base = cfg.effective_api_base();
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
        _ => {
            let url = openai_endpoint(&base, "/models");
            let mut req = client.get(&url);
            if let Some(key) = api_key {
                req = req.bearer_auth(key);
            }
            match req.send().await {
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
}
