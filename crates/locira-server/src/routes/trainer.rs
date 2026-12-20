use crate::*;

pub(crate) fn resolve_trainer_dir(locira_home: &FsPath) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(env_dir) = std::env::var_os("LOCIRA_TRAINER_DIR") {
        let p = PathBuf::from(env_dir);
        if !p.as_os_str().is_empty() {
            candidates.push(p);
        }
    }
    candidates.push(locira_home.join("trainer"));
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("trainer"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p1) = exe.parent() {
            candidates.push(p1.join("trainer"));
            if let Some(p2) = p1.parent() {
                candidates.push(p2.join("trainer"));
                if let Some(p3) = p2.parent() {
                    candidates.push(p3.join("trainer"));
                }
            }
        }
    }
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("trainer"),
    );

    candidates
        .into_iter()
        .find(|d| d.join("brain_trainer.py").is_file())
}

pub(crate) fn pid_is_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(unix)]
    {
        if FsPath::new(&format!("/proc/{pid}")).exists() {
            return true;
        }
        std::process::Command::new("kill")
            .arg("-0")
            .arg(pid.to_string())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(not(unix))]
    {
        false
    }
}

pub(crate) fn read_trainer_pid(brain_dir: &FsPath) -> (bool, Option<u32>) {
    let pid_path = brain_dir.join("trainer.pid");
    let Ok(raw) = std::fs::read_to_string(&pid_path) else {
        return (false, None);
    };
    let Some(pid) = raw
        .lines()
        .next()
        .and_then(|l| l.trim().parse::<u32>().ok())
    else {
        return (false, None);
    };
    if pid_is_alive(pid) {
        (true, Some(pid))
    } else {
        (false, Some(pid))
    }
}

pub(crate) fn discover_trainer_brains(primary_home: &FsPath) -> Vec<(String, String, PathBuf, PathBuf, bool)> {
    let Some(trainer_dir) = resolve_trainer_dir(primary_home) else {
        return Vec::new();
    };
    let brains_dir = trainer_dir.join("brains");
    let Ok(entries) = std::fs::read_dir(&brains_dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    let mut out = Vec::new();
    for bdir in dirs {
        let Some(slug) = bdir.file_name().and_then(|s| s.to_str()).map(str::to_string) else {
            continue;
        };
        let lhome = bdir.join("locira_home");
        let ws = bdir.join("workspace");
        if lhome.is_dir() && ws.join(".locira").join("memory.db").is_file() {
            let (running, _) = read_trainer_pid(&bdir);
            out.push((format!("trainer:{slug}"), slug, lhome, ws, running));
        }
    }
    out
}

pub(crate) fn slugify_question(raw: &str) -> anyhow::Result<String> {
    const STOP: &[&str] = &[
        "what", "why", "how", "when", "where", "who", "which", "does", "do", "did", "is", "are",
        "was", "were", "be", "been", "being", "can", "could", "should", "would", "will", "may",
        "might", "the", "a", "an", "of", "in", "on", "at", "to", "for", "from", "by", "with",
        "about", "into", "through", "over", "between", "and", "or", "but", "if", "as", "that",
        "this", "these", "those", "it", "its", "we", "our", "us", "you", "your", "they", "their",
        "work", "works", "really", "actually",
    ];
    let mut raw_tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in raw.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            cur.push(ch);
        } else if !cur.is_empty() {
            raw_tokens.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        raw_tokens.push(cur);
    }
    if raw_tokens.is_empty() {
        anyhow::bail!("Research question cannot be empty");
    }
    let meaningful: Vec<String> = raw_tokens
        .iter()
        .filter(|t| t.len() >= 2 && !STOP.contains(&t.as_str()))
        .cloned()
        .collect();
    let chosen: Vec<String> = if meaningful.is_empty() {
        raw_tokens.into_iter().take(5).collect()
    } else {
        meaningful.into_iter().take(5).collect()
    };
    let mut trimmed = String::new();
    for tok in chosen {
        let next = if trimmed.is_empty() {
            tok.clone()
        } else {
            format!("{trimmed}-{tok}")
        };
        if next.len() <= 36 {
            trimmed = next;
        } else {
            break;
        }
    }
    if trimmed.is_empty() {
        trimmed = raw.trim().chars().take(36).collect();
    }
    let slug = slugify_brain_id(&trimmed)?;
    Ok(slug.chars().take(36).collect::<String>().trim_matches(|c| c == '-' || c == '_').to_string())
}

pub(crate) fn trainer_defaults_path(primary_home: &FsPath) -> PathBuf {
    primary_home.join("defaults").join("trainer.json")
}

pub(crate) fn trainer_defaults_json() -> Value {
    json!({
        "topic": "food",
        "question": "",
        "model": "Qwen4-35B-A3B-Unbound",
        "endpoint": "http://127.0.0.1:8000/v1",
        "reasoning": "max",
        "research_profile": "auto",
        "curiosity_depth": "auto",
        "temperature": null,
        "top_p": null,
        "top_k": null,
        "sleep_temperature": null,
        "study_minutes": 10,
        "max_turns": 40,
        "cooldown_secs": 15,
        "max_cycles": 0,
        "schedule": "",
        "plug_mode": "sub-brain",
        "auto_plug": false,
    })
}

fn sanitize_trainer_defaults(raw: &Value, base: Value) -> Value {
    let mut out = base.as_object().cloned().unwrap_or_default();
    let Some(src) = raw.as_object() else {
        return Value::Object(out);
    };
    for key in ["topic", "question", "model", "endpoint", "schedule"] {
        if let Some(s) = src.get(key).and_then(|v| v.as_str()) {
            out.insert(key.into(), Value::String(s.trim().to_string()));
        }
    }
    if let Some(r) = src.get("reasoning").and_then(|v| v.as_str()) {
        let low = r.trim().to_ascii_lowercase();
        let norm = match low.as_str() {
            "max" | "xhigh" | "high" | "medium" | "low" | "minimal" | "none" => low,
            _ => "max".to_string(),
        };
        out.insert("reasoning".into(), Value::String(norm));
    }
    if let Some(p) = src.get("research_profile").and_then(|v| v.as_str()) {
        let norm = match p.trim().to_ascii_lowercase().as_str() {
            "exact" => "exact",
            "balanced" => "balanced",
            "creative" => "creative",
            "frontier" => "frontier",
            _ => "auto",
        };
        out.insert("research_profile".into(), json!(norm));
    }
    if let Some(d) = src.get("curiosity_depth").and_then(|v| v.as_str()) {
        let norm = match d.trim().to_ascii_lowercase().as_str() {
            "practical" => "practical",
            "deep" => "deep",
            "unlimited" => "unlimited",
            _ => "auto",
        };
        out.insert("curiosity_depth".into(), json!(norm));
    }
    if let Some(pm) = src.get("plug_mode").and_then(|v| v.as_str()) {
        let norm = if pm.trim().eq_ignore_ascii_case("merge") {
            "merge"
        } else {
            "sub-brain"
        };
        out.insert("plug_mode".into(), json!(norm));
    }
    if let Some(ap) = src.get("auto_plug").and_then(|v| v.as_bool()) {
        out.insert("auto_plug".into(), json!(ap));
    }
    if let Some(v) = src.get("temperature") {
        if v.is_null() {
            out.insert("temperature".into(), Value::Null);
        } else if let Some(n) = v.as_f64().filter(|x| x.is_finite()) {
            out.insert("temperature".into(), json!(n.clamp(0.0, 2.0)));
        }
    }
    if let Some(v) = src.get("top_p") {
        if v.is_null() {
            out.insert("top_p".into(), Value::Null);
        } else if let Some(n) = v.as_f64().filter(|x| x.is_finite()) {
            out.insert("top_p".into(), json!(n.clamp(0.05, 1.0)));
        }
    }
    if let Some(v) = src.get("top_k") {
        if v.is_null() {
            out.insert("top_k".into(), Value::Null);
        } else if let Some(n) = v.as_u64() {
            out.insert("top_k".into(), json!(n.min(500)));
        }
    }
    if let Some(v) = src.get("sleep_temperature") {
        if v.is_null() {
            out.insert("sleep_temperature".into(), Value::Null);
        } else if let Some(n) = v.as_f64().filter(|x| x.is_finite()) {
            out.insert("sleep_temperature".into(), json!(n.clamp(0.0, 1.5)));
        }
    }
    if let Some(n) = src.get("study_minutes").and_then(|v| v.as_f64()).filter(|x| x.is_finite()) {
        out.insert("study_minutes".into(), json!(n.clamp(0.5, 240.0)));
    }
    if let Some(n) = src.get("max_turns").and_then(|v| v.as_u64()) {
        out.insert("max_turns".into(), json!(n.clamp(1, 200)));
    }
    if let Some(n) = src.get("cooldown_secs").and_then(|v| v.as_u64()) {
        out.insert("cooldown_secs".into(), json!(n.min(3600)));
    }
    if let Some(n) = src.get("max_cycles").and_then(|v| v.as_u64()) {
        out.insert("max_cycles".into(), json!(n.min(100_000)));
    }
    Value::Object(out)
}

pub(crate) fn load_trainer_defaults(primary_home: &FsPath) -> (Value, bool) {
    let base = trainer_defaults_json();
    let path = trainer_defaults_path(primary_home);
    if path.is_file() {
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                if val.is_object() {
                    return (sanitize_trainer_defaults(&val, base), true);
                }
            }
        }
    }
    let mut pre = base;
    if let Ok(cfg) = LociraConfig::load_effective_default(primary_home) {
        if cfg.sleep.is_llm_enabled() {
            let api_base = cfg.sleep.effective_api_base();
            if locira_core::model_probe::is_loopback_url(&api_base) {
                if let Some(obj) = pre.as_object_mut() {
                    obj.insert("endpoint".into(), Value::String(api_base));
                    obj.insert("model".into(), Value::String(cfg.sleep.model.trim().to_string()));
                }
            }
        }
    }
    (pre, false)
}

pub(crate) fn save_trainer_defaults(primary_home: &FsPath, raw: &Value) -> anyhow::Result<Value> {
    let (current, _) = load_trainer_defaults(primary_home);
    let sanitized = sanitize_trainer_defaults(raw, current);
    let path = trainer_defaults_path(primary_home);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    std::fs::write(&tmp, serde_json::to_string_pretty(&sanitized)?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(sanitized)
}

pub(crate) async fn get_trainer_defaults(State(st): State<ServerState>) -> impl IntoResponse {
    let (defaults, has_saved_defaults) = load_trainer_defaults(&st.primary_home);
    Json(json!({
        "ok": true,
        "has_saved_defaults": has_saved_defaults,
        "defaults": defaults,
        "path": trainer_defaults_path(&st.primary_home).display().to_string(),
    }))
    .into_response()
}

pub(crate) async fn post_trainer_defaults(
    State(st): State<ServerState>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    if !body.is_object() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "Request body must be a JSON object" })),
        )
            .into_response();
    }
    match save_trainer_defaults(&st.primary_home, &body) {
        Ok(defaults) => Json(json!({
            "ok": true,
            "saved": true,
            "has_saved_defaults": true,
            "defaults": defaults,
            "path": trainer_defaults_path(&st.primary_home).display().to_string(),
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub(crate) async fn delete_trainer_defaults(State(st): State<ServerState>) -> impl IntoResponse {
    let path = trainer_defaults_path(&st.primary_home);
    if path.exists() {
        if let Err(e) = std::fs::remove_file(&path) {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": e.to_string() })),
            )
                .into_response();
        }
    }
    let (defaults, _) = load_trainer_defaults(&st.primary_home);
    Json(json!({
        "ok": true,
        "reset": true,
        "has_saved_defaults": false,
        "defaults": defaults,
    }))
    .into_response()
}

pub(crate) async fn get_trainer_status(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (_, base_store, _) = match st.resolve_base(&headers, bq.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    let (defaults_val, has_saved_defaults) = load_trainer_defaults(&st.primary_home);
    let Some(trainer_dir) = resolve_trainer_dir(&base_store.locira_home) else {
        return Json(json!({
            "ok": true,
            "available": false,
            "trainer_dir": null,
            "topics": [],
            "trainers": [],
            "defaults": defaults_val,
            "has_saved_defaults": has_saved_defaults,
        }))
        .into_response();
    };

    let tdir_clone = trainer_dir.clone();
    let st_for_block = st.clone();
    let defaults_for_block = defaults_val.clone();
    let payload = tokio::task::spawn_blocking(move || {
        let mut topics: Vec<Value> = Vec::new();
        let topics_dir = tdir_clone.join("topics");
        if let Ok(entries) = std::fs::read_dir(&topics_dir) {
            let mut paths: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().and_then(|s| s.to_str()) == Some("json")
                        && !p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .ends_with(".eval.json")
                })
                .collect();
            paths.sort();
            for p in paths {
                if let Ok(raw) = std::fs::read_to_string(&p) {
                    if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                        let slug = v
                            .get("slug")
                            .and_then(|s| s.as_str())
                            .map(str::to_string)
                            .unwrap_or_else(|| {
                                p.file_stem()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("topic")
                                    .to_string()
                            });
                        let name = v
                            .get("name")
                            .and_then(|s| s.as_str())
                            .unwrap_or(&slug)
                            .to_string();
                        let summary = v
                            .get("summary")
                            .and_then(|s| s.as_str())
                            .unwrap_or("")
                            .to_string();
                        let module_count = v
                            .get("modules")
                            .and_then(|m| m.as_array())
                            .map(|a| a.len())
                            .unwrap_or(0);
                        let tags = v.get("tags").cloned().unwrap_or_else(|| json!([]));
                        let question = v
                            .get("question")
                            .and_then(|s| s.as_str())
                            .unwrap_or("")
                            .to_string();
                        let research_profile = v
                            .get("research_profile")
                            .and_then(|s| s.as_str())
                            .map(str::to_string);
                        let curiosity_depth = v
                            .get("curiosity_depth")
                            .and_then(|s| s.as_str())
                            .map(str::to_string);
                        let temperature = v.get("temperature").and_then(|x| x.as_f64());
                        let top_p = v.get("top_p").and_then(|x| x.as_f64());
                        let top_k = v.get("top_k").and_then(|x| x.as_u64());
                        let sleep_temperature = v.get("sleep_temperature").and_then(|x| x.as_f64());
                        let initial_seeds_count = v
                            .get("initial_seeds")
                            .and_then(|a| a.as_array())
                            .map(|a| a.len())
                            .unwrap_or(0);
                        let in_place = v
                            .get("in_place")
                            .and_then(|x| x.as_bool())
                            .unwrap_or(false);
                        let target_locira_home = v
                            .get("target_locira_home")
                            .and_then(|s| s.as_str())
                            .map(str::to_string);
                        let target_workspace = v
                            .get("target_workspace")
                            .and_then(|s| s.as_str())
                            .map(str::to_string);
                        topics.push(json!({
                            "slug": slug,
                            "name": name,
                            "summary": summary,
                            "question": question,
                            "research_profile": research_profile,
                            "curiosity_depth": curiosity_depth,
                            "temperature": temperature,
                            "top_p": top_p,
                            "top_k": top_k,
                            "sleep_temperature": sleep_temperature,
                            "initial_seeds_count": initial_seeds_count,
                            "module_count": module_count,
                            "tags": tags,
                            "in_place": in_place,
                            "target_locira_home": target_locira_home,
                            "target_workspace": target_workspace,
                        }));
                    }
                }
            }
        }

        let mut trainers: Vec<Value> = Vec::new();
        let brains_dir = tdir_clone.join("brains");
        let packs_dir = tdir_clone.join("packs");
        if let Ok(entries) = std::fs::read_dir(&brains_dir) {
            let mut dirs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();
            for bdir in dirs {
                let slug = bdir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("unknown")
                    .to_string();
                let topic_match = topics
                    .iter()
                    .find(|t| t.get("slug").and_then(|v| v.as_str()) == Some(slug.as_str()));
                let is_in_place = topic_match
                    .and_then(|t| t.get("in_place").and_then(|b| b.as_bool()))
                    .unwrap_or(false);
                let t_home_str = topic_match
                    .and_then(|t| t.get("target_locira_home").and_then(|s| s.as_str()))
                    .map(str::to_string);
                let t_ws_str = topic_match
                    .and_then(|t| t.get("target_workspace").and_then(|s| s.as_str()))
                    .map(str::to_string);
                let ws_dir = bdir.join("workspace");
                let has_ws_db = ws_dir.join(".locira").join("memory.db").is_file();
                let has_any_artifact = is_in_place
                    || has_ws_db
                    || bdir.join("state.json").is_file()
                    || bdir.join("trainer.log").is_file()
                    || bdir.join("trainer.pid").is_file();
                if !has_any_artifact {
                    continue;
                }
                let (running, pid) = read_trainer_pid(&bdir);
                let state_val: Value = std::fs::read_to_string(bdir.join("state.json"))
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_else(|| json!({}));
                let mut last_stats = state_val
                    .get("last_stats")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let recorded_items = last_stats
                    .get("items")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                if is_in_place {
                    if let Some(ref th) = t_home_str {
                        let ws_opt = t_ws_str.as_deref().map(FsPath::new);
                        if let Ok(tstore) = DualBrainStore::open(FsPath::new(th), ws_opt) {
                            let (live_items, live_links) = if ws_opt.is_some() {
                                tstore.project_store_counts()
                            } else if let Ok(st_v) = tstore.viewer_stats() {
                                (st_v.items, st_v.links)
                            } else {
                                (0, 0)
                            };
                            if !last_stats.is_object() {
                                last_stats = json!({});
                            }
                            if let Some(obj) = last_stats.as_object_mut() {
                                obj.insert("items".to_string(), json!(live_items));
                                obj.insert("links".to_string(), json!(live_links));
                            }
                        }
                    }
                } else if (running || recorded_items == 0) && has_ws_db {
                    let lhome = bdir.join("locira_home");
                    if let Ok((tstore, _)) =
                        st_for_block.open_trainer_store(&format!("trainer:{slug}"), &lhome, &ws_dir)
                    {
                        let (live_items, live_links) = tstore.project_store_counts();
                        if live_items > 0 || recorded_items == 0 {
                            if !last_stats.is_object() {
                                last_stats = json!({});
                            }
                            if let Some(obj) = last_stats.as_object_mut() {
                                obj.insert("items".to_string(), json!(live_items));
                                obj.insert("links".to_string(), json!(live_links));
                            }
                        }
                    }
                }
                let meta_val: Value =
                    std::fs::read_to_string(packs_dir.join(format!("{slug}.meta.json")))
                        .ok()
                        .and_then(|s| serde_json::from_str(&s).ok())
                        .unwrap_or_else(|| json!({}));
                let pack_path = packs_dir.join(format!("{slug}.ctxpack"));
                let pack_bytes = std::fs::metadata(&pack_path).map(|m| m.len()).unwrap_or(0);
                let covered_count = state_val
                    .get("covered_modules")
                    .and_then(|a| a.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                let last_eval: Value = std::fs::read_to_string(bdir.join("eval_scorecard.json"))
                    .ok()
                    .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                    .map(|ev| {
                        json!({
                            "verdict": ev.get("verdict").cloned().unwrap_or(Value::Null),
                            "mode": ev.get("mode").cloned().unwrap_or(Value::Null),
                            "updated_at": ev.get("updated_at").cloned().unwrap_or(Value::Null),
                            "metrics": ev.get("metrics").cloned().unwrap_or_else(|| json!({})),
                            "coverage_health": ev.get("coverage_health").cloned().unwrap_or_else(|| json!({})),
                            "reasons": ev.get("reasons").cloned().unwrap_or_else(|| json!([])),
                        })
                    })
                    .unwrap_or(Value::Null);
                trainers.push(json!({
                    "slug": slug.clone(),
                    "in_place": is_in_place,
                    "target_locira_home": t_home_str,
                    "target_workspace": t_ws_str,
                    "running": running,
                    "pid": pid,
                    "cycle": state_val.get("cycle").and_then(|v| v.as_u64()).unwrap_or(0),
                    "covered_modules": covered_count,
                    "total_study_secs": state_val.get("total_study_secs").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    "last_updated": state_val.get("last_updated").cloned().unwrap_or(Value::Null),
                    "last_stats": last_stats,
                    "last_plug": state_val.get("last_plug").cloned().unwrap_or_else(|| json!({})),
                    "coverage_health": state_val.get("coverage_health").cloned().unwrap_or_else(|| json!({})),
                    "last_eval": last_eval,
                    "active_settings": state_val.get("active_settings").cloned().unwrap_or(Value::Null),
                    "history": state_val.get("history").cloned().unwrap_or_else(|| json!([])),
                    "pack_bytes": pack_bytes,
                    "meta": meta_val,
                }));
                if !topics.iter().any(|t| t.get("slug").and_then(|v| v.as_str()) == Some(slug.as_str())) {
                    topics.push(json!({
                        "slug": slug,
                        "name": slug,
                        "summary": "Pulled or standalone trainer workspace",
                        "question": state_val.get("active_settings").and_then(|a| a.get("question")).and_then(|v| v.as_str()).unwrap_or(""),
                        "research_profile": "auto",
                        "curiosity_depth": "deep",
                        "module_count": 0,
                        "tags": [slug],
                        "in_place": is_in_place,
                        "target_locira_home": Value::Null,
                        "target_workspace": Value::Null,
                    }));
                }
            }
        }
        for t in &topics {
            let Some(slug_str) = t.get("slug").and_then(|s| s.as_str()) else {
                continue;
            };
            let is_ip = t.get("in_place").and_then(|b| b.as_bool()).unwrap_or(false);
            if !is_ip || trainers.iter().any(|tr| tr.get("slug").and_then(|s| s.as_str()) == Some(slug_str)) {
                continue;
            }
            let th = t.get("target_locira_home").and_then(|s| s.as_str()).map(str::to_string);
            let tw = t.get("target_workspace").and_then(|s| s.as_str()).map(str::to_string);
            let mut live_items = 0usize;
            let mut live_links = 0usize;
            if let Some(ref th_p) = th {
                let ws_opt = tw.as_deref().map(FsPath::new);
                if let Ok(tstore) = DualBrainStore::open(FsPath::new(th_p), ws_opt) {
                    (live_items, live_links) = if ws_opt.is_some() {
                        tstore.project_store_counts()
                    } else if let Ok(st_v) = tstore.viewer_stats() {
                        (st_v.items, st_v.links)
                    } else {
                        (0, 0)
                    };
                }
            }
            trainers.push(json!({
                "slug": slug_str,
                "in_place": true,
                "target_locira_home": th,
                "target_workspace": tw,
                "running": false,
                "pid": Value::Null,
                "cycle": 0,
                "covered_modules": 0,
                "total_study_secs": 0.0,
                "last_updated": Value::Null,
                "last_stats": { "items": live_items, "links": live_links },
                "last_plug": {},
                "coverage_health": {},
                "last_eval": Value::Null,
                "active_settings": Value::Null,
                "history": [],
                "pack_bytes": 0,
                "meta": {},
            }));
        }

        json!({
            "ok": true,
            "available": true,
            "trainer_dir": tdir_clone.display().to_string(),
            "topics": topics,
            "trainers": trainers,
            "defaults": defaults_for_block,
            "has_saved_defaults": has_saved_defaults,
        })
    })
    .await;

    match payload {
        Ok(v) => Json(v).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub(crate) struct TrainerStartBody {
    pub(crate) topic: Option<String>,
    pub(crate) question: Option<String>,
    pub(crate) model: Option<String>,
    pub(crate) endpoint: Option<String>,
    pub(crate) reasoning: Option<String>,
    pub(crate) research_profile: Option<String>,
    pub(crate) curiosity_depth: Option<String>,
    pub(crate) temperature: Option<f64>,
    pub(crate) top_p: Option<f64>,
    pub(crate) top_k: Option<u32>,
    pub(crate) sleep_temperature: Option<f64>,
    pub(crate) rebuild_curriculum: Option<bool>,
    pub(crate) plan_only: Option<bool>,
    pub(crate) seeds: Option<Vec<String>>,
    pub(crate) study_minutes: Option<f64>,
    pub(crate) max_turns: Option<u32>,
    pub(crate) cooldown_secs: Option<u32>,
    pub(crate) max_cycles: Option<u32>,
    pub(crate) schedule: Option<String>,
    pub(crate) plug_mode: Option<String>,
    pub(crate) auto_plug: Option<bool>,
}

pub(crate) async fn post_trainer_start(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<TrainerStartBody>,
) -> impl IntoResponse {
    let (_, base_store, _) = match st.resolve_base(&headers, bq.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    let Some(trainer_dir) = resolve_trainer_dir(&base_store.locira_home) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "trainer/brain_trainer.py not found" })),
        )
            .into_response();
    };
    let question = body
        .question
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let topic_opt = body
        .topic
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "__question__");
    let (raw_topic, slug) = if let Some(t) = topic_opt {
        match slugify_brain_id(t) {
            Ok(s) => (t.to_string(), s),
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": e.to_string() })),
                )
                    .into_response();
            }
        }
    } else if !question.is_empty() {
        match slugify_question(&question) {
            Ok(s) => (s.clone(), s),
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": e.to_string() })),
                )
                    .into_response();
            }
        }
    } else {
        ("food".to_string(), "food".to_string())
    };

    let (tr_defs, _) = load_trainer_defaults(&st.primary_home);
    let model = body
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| tr_defs.get("model").and_then(|v| v.as_str()).filter(|s| !s.is_empty()))
        .unwrap_or("Qwen4-35B-A3B-Unbound")
        .to_string();
    let endpoint = body
        .endpoint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| tr_defs.get("endpoint").and_then(|v| v.as_str()).filter(|s| !s.is_empty()))
        .unwrap_or("http://127.0.0.1:8000/v1")
        .to_string();
    let reasoning = body
        .reasoning
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| tr_defs.get("reasoning").and_then(|v| v.as_str()).filter(|s| !s.is_empty()))
        .unwrap_or("max")
        .to_string();
    let def_prof = tr_defs
        .get("research_profile")
        .and_then(|v| v.as_str())
        .unwrap_or("auto");
    let research_profile = match body
        .research_profile
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
        .or(Some(def_prof))
    {
        Some("exact") => "exact".to_string(),
        Some("balanced") => "balanced".to_string(),
        Some("creative") => "creative".to_string(),
        Some("frontier") => "frontier".to_string(),
        _ => "auto".to_string(),
    };
    let def_depth = tr_defs
        .get("curiosity_depth")
        .and_then(|v| v.as_str())
        .unwrap_or("auto");
    let explicit_depth = match body
        .curiosity_depth
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
        .or(Some(def_depth))
    {
        Some("practical") => Some("practical".to_string()),
        Some("deep") => Some("deep".to_string()),
        Some("unlimited") => Some("unlimited".to_string()),
        _ => None,
    };
    let study_minutes = body
        .study_minutes
        .or_else(|| tr_defs.get("study_minutes").and_then(|v| v.as_f64()))
        .unwrap_or(10.0)
        .clamp(0.5, 240.0);
    let max_turns = body
        .max_turns
        .or_else(|| tr_defs.get("max_turns").and_then(|v| v.as_u64()).map(|n| n as u32))
        .unwrap_or(40)
        .clamp(1, 200);
    let cooldown_secs = body
        .cooldown_secs
        .or_else(|| tr_defs.get("cooldown_secs").and_then(|v| v.as_u64()).map(|n| n as u32))
        .unwrap_or(15)
        .min(3600);
    let max_cycles = body
        .max_cycles
        .or_else(|| tr_defs.get("max_cycles").and_then(|v| v.as_u64()).map(|n| n as u32))
        .unwrap_or(0);
    let schedule = body
        .schedule
        .or_else(|| tr_defs.get("schedule").and_then(|v| v.as_str()).map(str::to_string))
        .unwrap_or_default()
        .trim()
        .to_string();
    let def_plug = tr_defs
        .get("plug_mode")
        .and_then(|v| v.as_str())
        .unwrap_or("sub-brain");
    let plug_mode = match body.plug_mode.as_deref().map(str::trim).or(Some(def_plug)) {
        Some("merge") => "merge".to_string(),
        _ => "sub-brain".to_string(),
    };
    let auto_plug = body
        .auto_plug
        .or_else(|| tr_defs.get("auto_plug").and_then(|v| v.as_bool()))
        .unwrap_or(false);
    let eff_temperature = body
        .temperature
        .or_else(|| tr_defs.get("temperature").and_then(|v| v.as_f64()));
    let eff_top_p = body
        .top_p
        .or_else(|| tr_defs.get("top_p").and_then(|v| v.as_f64()));
    let eff_top_k = body
        .top_k
        .or_else(|| tr_defs.get("top_k").and_then(|v| v.as_u64()).map(|n| n as u32));
    let eff_sleep_temperature = body
        .sleep_temperature
        .or_else(|| tr_defs.get("sleep_temperature").and_then(|v| v.as_f64()));
    let main_home = base_store.locira_home.display().to_string();
    let script_path = trainer_dir.join("brain_trainer.py");

    let mut args = vec![
        script_path.display().to_string(),
        raw_topic.clone(),
        "--daemon".to_string(),
        "--model".to_string(),
        model,
        "--endpoint".to_string(),
        endpoint,
        "--reasoning".to_string(),
        reasoning,
        "--research-profile".to_string(),
        research_profile,
        "--study-minutes".to_string(),
        format!("{study_minutes}"),
        "--max-turns".to_string(),
        max_turns.to_string(),
        "--cooldown-secs".to_string(),
        cooldown_secs.to_string(),
        "--max-cycles".to_string(),
        max_cycles.to_string(),
        "--plug-mode".to_string(),
        plug_mode,
        "--main-locira-home".to_string(),
        main_home,
    ];
    if !question.is_empty() {
        args.push("--question".to_string());
        args.push(question.clone());
    }
    if let Some(depth) = explicit_depth {
        args.push("--curiosity-depth".to_string());
        args.push(depth);
    }
    if let Some(t) = eff_temperature.filter(|x| x.is_finite()) {
        args.push("--temperature".to_string());
        args.push(format!("{:.3}", t.clamp(0.0, 2.0)));
    }
    if let Some(tp) = eff_top_p.filter(|x| x.is_finite()) {
        args.push("--top-p".to_string());
        args.push(format!("{:.3}", tp.clamp(0.05, 1.0)));
    }
    if let Some(tk) = eff_top_k {
        args.push("--top-k".to_string());
        args.push(tk.min(500).to_string());
    }
    if let Some(st_temp) = eff_sleep_temperature.filter(|x| x.is_finite()) {
        args.push("--sleep-temperature".to_string());
        args.push(format!("{:.3}", st_temp.clamp(0.0, 1.5)));
    }
    if body.rebuild_curriculum == Some(true) {
        args.push("--rebuild-curriculum".to_string());
    }
    if body.plan_only == Some(true) {
        args.push("--plan-only".to_string());
    }
    if let Some(seeds) = body.seeds.as_ref() {
        for seed in seeds
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .take(12)
        {
            args.push("--seed".to_string());
            args.push(seed.to_string());
        }
    }
    if !schedule.is_empty() {
        args.push("--schedule".to_string());
        args.push(schedule);
    }
    if auto_plug {
        args.push("--auto-plug".to_string());
    } else {
        args.push("--no-auto-plug".to_string());
    }

    let topic_cfg_path = trainer_dir.join("topics").join(format!("{slug}.json"));
    if let Ok(raw_topic_cfg) = std::fs::read_to_string(&topic_cfg_path) {
        if let Ok(tval) = serde_json::from_str::<Value>(&raw_topic_cfg) {
            if let Some(th) = tval
                .get("target_locira_home")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                args.push("--target-locira-home".to_string());
                args.push(th.to_string());
            }
            if let Some(tw) = tval
                .get("target_workspace")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                args.push("--target-workspace".to_string());
                args.push(tw.to_string());
            }
        }
    }

    let run = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        tokio::task::spawn_blocking(move || {
            std::process::Command::new("python3")
                .args(&args)
                .output()
        }),
    )
    .await;

    match run {
        Ok(Ok(Ok(out))) => {
            let stdout_s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr_s = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if out.status.success() {
                Json(json!({
                    "ok": true,
                    "topic": raw_topic,
                    "slug": slug,
                    "question": question,
                    "output": stdout_s,
                }))
                .into_response()
            } else {
                let err_msg = if stderr_s.is_empty() {
                    stdout_s
                } else {
                    stderr_s
                };
                (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "ok": false, "error": err_msg })),
                )
                    .into_response()
            }
        }
        Ok(Ok(Err(e))) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": format!("Failed to spawn python3: {e}") })),
        )
            .into_response(),
        Ok(Err(e)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
        Err(_) => (
            StatusCode::GATEWAY_TIMEOUT,
            Json(json!({ "ok": false, "error": "Trainer launcher timed out after 30s" })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub(crate) struct TrainerPlugBody {
    pub(crate) topic: Option<String>,
    pub(crate) mode: Option<String>,
    pub(crate) trust_pack: Option<bool>,
}

pub(crate) async fn post_trainer_plug(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<TrainerPlugBody>,
) -> impl IntoResponse {
    let (brain_id, base_store, base_researcher) =
        match st.resolve_base(&headers, bq.brain.as_deref()) {
            Ok(triple) => triple,
            Err(resp) => return resp,
        };
    let Some(trainer_dir) = resolve_trainer_dir(&base_store.locira_home) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "trainer/packs not found" })),
        )
            .into_response();
    };
    let raw_topic = body
        .topic
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("food");
    let slug = match slugify_brain_id(raw_topic) {
        Ok(s) => s,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "ok": false, "error": e.to_string() })),
            )
                .into_response();
        }
    };

    let packs_dir = trainer_dir.join("packs");
    let pack_path = packs_dir.join(format!("{slug}.ctxpack"));
    let bytes = match tokio::fs::read(&pack_path).await {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({
                    "ok": false,
                    "error": format!("No exported pack found at {} ({e}). Train '{slug}' first.", pack_path.display())
                })),
            )
                .into_response();
        }
    };

    let meta_path = packs_dir.join(format!("{slug}.meta.json"));
    let meta: Option<Value> = tokio::fs::read_to_string(&meta_path)
        .await
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let summary = meta
        .as_ref()
        .and_then(|m| m.get("summary"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let tags: Vec<String> = meta
        .as_ref()
        .and_then(|m| m.get("tags"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    let mode = body.mode.as_deref().unwrap_or("sub-brain");
    let trust_pack = body.trust_pack.unwrap_or(true);

    install_ctxpack_into_brain(
        &st,
        &headers,
        &brain_id,
        bq.brain.as_deref(),
        &base_store,
        &base_researcher,
        bytes,
        mode,
        Some(slug),
        summary,
        tags,
        trust_pack,
    )
    .await
}

#[derive(Deserialize, Default)]
pub(crate) struct TrainerImportBrainBody {
    pub(crate) source_brain_id: String,
    pub(crate) source_project: Option<String>,
    pub(crate) target_slug: Option<String>,
    pub(crate) focus_question: Option<String>,
    pub(crate) clone_sandbox: Option<bool>,
}

pub(crate) async fn post_trainer_import_brain(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<TrainerImportBrainBody>,
) -> impl IntoResponse {
    let (_, caller_base, _) = match st.resolve_base(&headers, bq.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    let Some(trainer_dir) = resolve_trainer_dir(&caller_base.locira_home) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "trainer directory not found" })),
        )
            .into_response();
    };

    let src_brain_id = body.source_brain_id.trim().to_string();
    if src_brain_id.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": "source_brain_id is required" })),
        )
            .into_response();
    }
    let src_project = body
        .source_project
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "__all__" && *s != "permanent")
        .map(str::to_string);
    let focus_q = body
        .focus_question
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let clone_sandbox = body.clone_sandbox.unwrap_or(false);

    let (_, src_store_resolved, _) = match st.resolve_base(&headers, Some(&src_brain_id)) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };

    let explicit_target_slug = body
        .target_slug
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let tdir_clone = trainer_dir.clone();
    let src_brain_clone = src_brain_id.clone();
    let src_home_clone = src_store_resolved.locira_home.clone();
    let src_proj_clone = src_project.clone();
    let focus_clone = focus_q.clone();

    let work = tokio::task::spawn_blocking(move || -> anyhow::Result<Value> {
        let mut target_locira_home = src_home_clone.clone();
        let mut target_workspace: Option<PathBuf> = None;
        let mut resolved_project_name: Option<String> = None;
        let mut source_summary = String::new();

        if let Some(ref proj_key) = src_proj_clone {
            let reg = DualBrainStore::open(&src_home_clone, None)?;
            let projects = reg.list_projects()?;
            let matched = projects
                .into_iter()
                .find(|p| p.name == *proj_key || p.uid == *proj_key)
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "Registered project '{}' not found in {}",
                        proj_key,
                        src_brain_clone
                    )
                })?;
            target_locira_home = src_home_clone.clone();
            target_workspace = Some(PathBuf::from(&matched.root_path));
            resolved_project_name = Some(matched.name.clone());
            if let Some(sum) = matched.summary.filter(|s| !s.trim().is_empty()) {
                source_summary = sum;
            }
        } else if let Some(raw_src_slug) = src_brain_clone.strip_prefix("trainer:") {
            let src_slug = slugify_brain_id(raw_src_slug)?;
            let src_bdir = tdir_clone.join("brains").join(&src_slug);
            target_locira_home = src_bdir.join("locira_home");
            target_workspace = Some(src_bdir.join("workspace"));
            resolved_project_name = Some(src_slug);
        }

        let raw_target = explicit_target_slug
            .or(resolved_project_name)
            .unwrap_or_else(|| src_brain_clone.trim_start_matches("trainer:").to_string());
        let slug_clone = slugify_brain_id(&raw_target)?;
        if source_summary.is_empty() {
            source_summary = format!("Continuing direct retraining on {slug_clone}.");
        }

        let is_same_trainer =
            src_proj_clone.is_none() && src_brain_clone == format!("trainer:{slug_clone}");

        let (total_items, total_links, imported, skipped) = if !clone_sandbox {
            let real_store = DualBrainStore::open(&target_locira_home, target_workspace.as_deref())?;
            let (ti, tl) = if target_workspace.is_some() {
                real_store.project_store_counts()
            } else {
                let st_v = real_store.viewer_stats()?;
                (st_v.items, st_v.links)
            };
            (ti, tl, 0usize, 0usize)
        } else {
            let brain_dir = tdir_clone.join("brains").join(&slug_clone);
            let target_home = brain_dir.join("locira_home");
            let target_ws = brain_dir.join("workspace");
            std::fs::create_dir_all(&target_home)?;
            std::fs::create_dir_all(&target_ws)?;

            let mut imp = 0usize;
            let mut skp = 0usize;

            if !is_same_trainer {
                let pack_bytes: Vec<u8> = if let Some(ref ws_path) = target_workspace {
                    let uniq_ns = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos())
                        .unwrap_or(0);
                    let tmp_home = std::env::temp_dir()
                        .join(format!("locira_tr_imp_{}_{}", std::process::id(), uniq_ns));
                    std::fs::create_dir_all(&tmp_home)?;
                    let p_store = DualBrainStore::open(&tmp_home, Some(ws_path));
                    let exp = p_store.and_then(|s| {
                        export_ctxpack_bytes(
                            &s,
                            None,
                            false,
                            Some(&slug_clone),
                            None,
                            Some(&source_summary),
                            Vec::new(),
                            Vec::new(),
                        )
                    });
                    let _ = std::fs::remove_dir_all(&tmp_home);
                    let (bytes, _) = exp?;
                    bytes
                } else {
                    let s_store = DualBrainStore::open(&target_locira_home, None)?;
                    let (bytes, _) = export_ctxpack_bytes(
                        &s_store,
                        None,
                        false,
                        Some(&slug_clone),
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                    )?;
                    bytes
                };

                let target_store = if target_ws.join(".locira").is_dir() {
                    DualBrainStore::open(&target_home, Some(&target_ws))?
                } else {
                    DualBrainStore::init_project_with_tags(
                        &target_home,
                        &target_ws,
                        &slug_clone,
                        Some(&source_summary),
                        vec![slug_clone.clone()],
                    )?
                };
                let (rep, _) = import_ctxpack_bytes_with_trust(&target_store, &pack_bytes, true)?;
                imp = rep.imported;
                skp = rep.skipped;
            }

            let final_store = if target_ws.join(".locira").is_dir() {
                DualBrainStore::open(&target_home, Some(&target_ws))?
            } else {
                DualBrainStore::init_project_with_tags(
                    &target_home,
                    &target_ws,
                    &slug_clone,
                    Some(&source_summary),
                    vec![slug_clone.clone()],
                )?
            };
            let (ti, tl) = final_store.project_store_counts();
            (ti, tl, imp, skp)
        };

        let topics_dir = tdir_clone.join("topics");
        std::fs::create_dir_all(&topics_dir)?;
        let topic_path = topics_dir.join(format!("{slug_clone}.json"));
        let mut topic_val: Value = if topic_path.is_file() {
            std::fs::read_to_string(&topic_path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_else(|| json!({}))
        } else {
            json!({
                "slug": slug_clone,
                "name": slug_clone.replace('-', " "),
                "persona": format!("Deep domain specialist continuing & expanding {slug_clone}."),
                "summary": source_summary,
                "curiosity_depth": "deep",
                "research_profile": "auto",
                "tags": [slug_clone],
                "initial_seeds": [],
                "modules": [
                    {
                        "id": "m01_consolidate_gaps",
                        "title": format!("Audit & Expand {} Knowledge", slug_clone),
                        "topic": format!("{slug_clone}/core"),
                        "goal": format!("Recall existing knowledge in {slug_clone}, verify formulas/facts, resolve contradictions, and deepen thin areas.")
                    }
                ]
            })
        };

        if let Some(obj) = topic_val.as_object_mut() {
            if !clone_sandbox {
                obj.insert("in_place".to_string(), json!(true));
                obj.insert(
                    "target_locira_home".to_string(),
                    json!(target_locira_home.display().to_string()),
                );
                obj.insert(
                    "target_workspace".to_string(),
                    target_workspace
                        .as_ref()
                        .map(|p| json!(p.display().to_string()))
                        .unwrap_or(Value::Null),
                );
                obj.insert("source_brain_id".to_string(), json!(src_brain_clone));
                obj.insert(
                    "source_project".to_string(),
                    src_proj_clone
                        .as_ref()
                        .map(|s| json!(s))
                        .unwrap_or(Value::Null),
                );
            } else {
                obj.insert("in_place".to_string(), json!(false));
                obj.remove("target_locira_home");
                obj.remove("target_workspace");
            }
        }

        let mut focus_added = false;
        if let Some(ref fq) = focus_clone {
            if let Some(obj) = topic_val.as_object_mut() {
                let now_ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs() as i64;
                let mods = obj
                    .entry("modules")
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .ok_or_else(|| anyhow::anyhow!("invalid modules array"))?;
                let short: String = fq.chars().take(64).collect();
                mods.push(json!({
                    "id": format!("m_add_{now_ts}"),
                    "title": format!("Expand: {short}"),
                    "topic": format!("{slug_clone}/extension"),
                    "goal": fq,
                }));
                let seeds = obj
                    .entry("initial_seeds")
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .ok_or_else(|| anyhow::anyhow!("invalid initial_seeds array"))?;
                seeds.push(json!(fq));
                if obj.get("question").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
                    obj.insert("question".to_string(), json!(fq));
                }
                focus_added = true;
            }
        }
        std::fs::write(&topic_path, serde_json::to_string_pretty(&topic_val)?)?;

        Ok(json!({
            "ok": true,
            "slug": slug_clone,
            "in_place": !clone_sandbox,
            "continued": !clone_sandbox || is_same_trainer,
            "imported": imported,
            "skipped": skipped,
            "target_locira_home": target_locira_home.display().to_string(),
            "target_workspace": target_workspace.as_ref().map(|p| p.display().to_string()),
            "total_items": total_items,
            "total_links": total_links,
            "focus_added": focus_added,
        }))
    })
    .await;

    match work {
        Ok(Ok(v)) => {
            if let Some(s) = v.get("slug").and_then(|x| x.as_str()) {
                st.cache.write().remove(&format!("trainer:{s}"));
            }
            Json(v).into_response()
        }
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub(crate) struct TrainerStopBody {
    pub(crate) topic: Option<String>,
}

pub(crate) async fn post_trainer_stop(
    State(st): State<ServerState>,
    Query(bq): Query<BrainOnlyQuery>,
    headers: HeaderMap,
    Json(body): Json<TrainerStopBody>,
) -> impl IntoResponse {
    let (_, base_store, _) = match st.resolve_base(&headers, bq.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    let Some(trainer_dir) = resolve_trainer_dir(&base_store.locira_home) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "trainer directory not found" })),
        )
            .into_response();
    };
    let slug_opt = body
        .topic
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| slugify_brain_id(s).ok());
    let stop_script = trainer_dir.join("stop.sh");
    let slug_for_cmd = slug_opt.clone();

    let run = tokio::time::timeout(
        std::time::Duration::from_secs(15),
        tokio::task::spawn_blocking(move || {
            let mut cmd = std::process::Command::new("bash");
            cmd.arg(stop_script);
            if let Some(ref slug) = slug_for_cmd {
                cmd.arg(slug);
            }
            cmd.output()
        }),
    )
    .await;

    match run {
        Ok(Ok(Ok(out))) => {
            let stdout_s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr_s = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if out.status.success() {
                Json(json!({
                    "ok": true,
                    "topic": slug_opt,
                    "output": stdout_s,
                }))
                .into_response()
            } else {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "ok": false, "error": if stderr_s.is_empty() { stdout_s } else { stderr_s } })),
                )
                    .into_response()
            }
        }
        Ok(Ok(Err(e))) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
        Ok(Err(e)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": e.to_string() })),
        )
            .into_response(),
        Err(_) => (
            StatusCode::GATEWAY_TIMEOUT,
            Json(json!({ "ok": false, "error": "Trainer stop timed out after 15s" })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub(crate) struct TrainerLogQuery {
    pub(crate) brain: Option<String>,
    pub(crate) topic: Option<String>,
    pub(crate) lines: Option<usize>,
}

pub(crate) async fn get_trainer_log(
    State(st): State<ServerState>,
    Query(q): Query<TrainerLogQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let (_, base_store, _) = match st.resolve_base(&headers, q.brain.as_deref()) {
        Ok(triple) => triple,
        Err(resp) => return resp,
    };
    let raw_topic = q
        .topic
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("food");
    let slug = slugify_brain_id(raw_topic).unwrap_or_else(|_| "food".to_string());
    let Some(trainer_dir) = resolve_trainer_dir(&base_store.locira_home) else {
        return Json(json!({
            "ok": true,
            "slug": slug,
            "running": false,
            "pid": null,
            "log": "",
        }))
        .into_response();
    };
    let max_lines = q.lines.unwrap_or(400).clamp(20, 2000);
    let brain_dir = trainer_dir.join("brains").join(&slug);
    let (running, pid) = read_trainer_pid(&brain_dir);
    let log_path = brain_dir.join("trainer.log");

    let log_text = tokio::task::spawn_blocking(move || -> String {
        use std::io::{Read, Seek, SeekFrom};
        let Ok(mut f) = std::fs::File::open(&log_path) else {
            return String::new();
        };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        let tail_bytes: u64 = 65536;
        if len > tail_bytes {
            let _ = f.seek(SeekFrom::Start(len - tail_bytes));
        }
        let mut buf = Vec::new();
        if f.read_to_end(&mut buf).is_err() {
            return String::new();
        }
        let raw = String::from_utf8_lossy(&buf);
        let mut lines: Vec<&str> = raw.lines().collect();
        if len > tail_bytes && !lines.is_empty() {
            lines.remove(0);
        }
        if lines.len() > max_lines {
            let start = lines.len() - max_lines;
            lines = lines[start..].to_vec();
        }
        lines.join("\n")
    })
    .await
    .unwrap_or_default();

    Json(json!({
        "ok": true,
        "slug": slug,
        "running": running,
        "pid": pid,
        "log": log_text,
    }))
    .into_response()
}

#[derive(Deserialize, Default)]
pub(crate) struct TrainerModelsBody {
    pub(crate) endpoint: Option<String>,
}

pub(crate) async fn post_trainer_models(Json(body): Json<TrainerModelsBody>) -> impl IntoResponse {
    let endpoint = body
        .endpoint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("http://127.0.0.1:8000/v1")
        .trim_end_matches('/')
        .to_string();
    let probed = locira_core::model_probe::probe_endpoint(&endpoint, None, 5000).await;
    let models: Vec<String> = probed.models.iter().map(|m| m.id.clone()).collect();
    if probed.ok || !models.is_empty() {
        return Json(json!({
            "ok": true,
            "endpoint": if probed.api_base.is_empty() { endpoint } else { probed.api_base },
            "models": models,
            "api_type": probed.api_type,
            "server_kind": probed.server_kind,
            "sleep_provider": probed.sleep_provider,
            "inference_provider": probed.inference_provider,
            "capabilities": probed.capabilities,
            "detailed_models": probed.models,
            "error": probed.error,
        }))
        .into_response();
    }
    (
        StatusCode::BAD_GATEWAY,
        Json(json!({
            "ok": false,
            "endpoint": endpoint,
            "models": [],
            "api_type": probed.api_type,
            "server_kind": probed.server_kind,
            "capabilities": probed.capabilities,
            "detailed_models": [],
            "error": probed.error.unwrap_or_else(|| "Endpoint unreachable".into()),
        })),
    )
        .into_response()
}

