pub mod adapters;
pub mod patchers;
pub mod service;

use adapters::{detect_adapter, load_all_adapters, AdapterSpec};
use anyhow::Result;
use chrono::Utc;
use locira_core::config::LociraConfig;
use locira_infer_onnx::{hardware_profiles, recommend_hardware_profile, HardwareRecommendation, ProfileSpec};
use patchers::{
    check_config_has_locira, locira_skill_markdown, remove_hermes_memory_config,
    remove_instruction_block, remove_json_config, remove_toml_config, remove_yaml_block,
    upsert_hermes_memory_config, upsert_instruction_block, upsert_json_config,
    upsert_toml_config, upsert_yaml_config, write_atomic_with_backup, HERMES_PLUGIN_INIT_PY,
    INSTR_START, PI_EXTENSION_TS,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareProbeReport {
    pub recommendation: HardwareRecommendation,
    pub profiles: Vec<ProfileSpec>,
}

pub fn hardware_probe(locira_home: &Path) -> HardwareProbeReport {
    let models_dir = locira_home.join("models");
    HardwareProbeReport {
        recommendation: recommend_hardware_profile(&models_dir),
        profiles: hardware_profiles(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentStatusDto {
    pub id: String,
    pub name: String,
    pub method: String,
    pub config_format: String,
    pub source: String,
    pub detected: bool,
    pub detect_reasons: Vec<String>,
    pub configured: bool,
    pub config_path: Option<String>,
    pub instructions_path: Option<String>,
    pub skills_dir: Option<String>,
    pub restart_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupFileAction {
    pub client_id: String,
    pub kind: String,
    pub path: String,
    pub changed: bool,
    pub preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupPlan {
    pub locira_home: String,
    pub locira_bin: String,
    pub profile: String,
    pub embed_model: String,
    pub rerank_model: String,
    pub visual_model: String,
    pub clients: Vec<String>,
    pub actions: Vec<SetupFileAction>,
    pub install_service: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupOptions {
    pub locira_home: PathBuf,
    pub user_home: PathBuf,
    pub project_root: Option<PathBuf>,
    pub locira_bin: String,
    pub profile: Option<String>,
    pub clients: Option<Vec<String>>,
    pub all_detected: bool,
    pub install_service: bool,
    pub enable_service_now: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct IntegrationRecord {
    pub id: String,
    pub updated_at: i64,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct IntegrationsManifest {
    pub integrations: BTreeMap<String, IntegrationRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupApplyReport {
    pub ok: bool,
    pub dry_run: bool,
    pub profile: String,
    pub backup_dir: Option<String>,
    pub applied_clients: Vec<String>,
    pub files_written: Vec<String>,
    pub service_unit: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientTestReport {
    pub client_id: String,
    pub ok: bool,
    pub config_ok: bool,
    pub binary_ok: bool,
    pub details: Vec<String>,
}

pub fn default_locira_bin() -> String {
    std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
        .filter(|s| !s.contains("deps/"))
        .unwrap_or_else(|| "locira".to_string())
}

fn manifest_path(locira_home: &Path) -> PathBuf {
    locira_home.join("integrations.json")
}

pub fn load_integrations(locira_home: &Path) -> IntegrationsManifest {
    let p = manifest_path(locira_home);
    std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_integrations(locira_home: &Path, man: &IntegrationsManifest) -> Result<()> {
    let p = manifest_path(locira_home);
    let raw = serde_json::to_string_pretty(man)?;
    write_atomic_with_backup(&p, &raw, None, "integrations")
}

fn client_target_paths(
    spec: &AdapterSpec,
    user_home: &Path,
    project_root: Option<&Path>,
) -> (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>) {
    let cfg_path = if !spec.user_config_path.trim().is_empty() {
        Some(user_home.join(spec.user_config_path.trim()))
    } else if !spec.project_config_path.trim().is_empty() {
        project_root.map(|r| r.join(spec.project_config_path.trim()))
    } else {
        None
    };

    let instr_path = if !spec.user_instructions.trim().is_empty() {
        Some(user_home.join(spec.user_instructions.trim()))
    } else if !spec.project_instructions.trim().is_empty() {
        project_root.map(|r| r.join(spec.project_instructions.trim()))
    } else {
        None
    };

    let skills_path = if !spec.skills_dir.trim().is_empty() {
        Some(user_home.join(spec.skills_dir.trim()))
    } else {
        None
    };

    (cfg_path, instr_path, skills_path)
}

fn compute_client_actions(
    spec: &AdapterSpec,
    locira_home: &Path,
    user_home: &Path,
    project_root: Option<&Path>,
    locira_bin: &str,
) -> Result<Vec<SetupFileAction>> {
    let mut actions = Vec::new();
    let home_str = locira_home.to_string_lossy();
    let (cfg_path, instr_path, skills_dir) = client_target_paths(spec, user_home, project_root);

    let conv_path_str = instr_path
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| user_home.join(".aider.conventions.md").display().to_string());

    if let Some(cp) = cfg_path {
        let existing = std::fs::read_to_string(&cp).ok();
        let next_opt: Option<String> = match spec.config_format.as_str() {
            "json" | "jsonc" => Some(upsert_json_config(
                existing.as_deref(),
                spec,
                locira_bin,
                &home_str,
            )?),
            "toml" => Some(upsert_toml_config(
                existing.as_deref(),
                spec,
                locira_bin,
                &home_str,
            )?),
            "yaml" => Some(upsert_yaml_config(
                existing.as_deref(),
                spec,
                locira_bin,
                &home_str,
                &conv_path_str,
            )),
            "hermes_memory" => Some(upsert_hermes_memory_config(existing.as_deref(), &home_str)),
            _ => None,
        };
        if let Some(next) = next_opt {
            let changed = existing.as_deref() != Some(next.as_str());
            actions.push(SetupFileAction {
                client_id: spec.id.clone(),
                kind: "config".into(),
                path: cp.display().to_string(),
                changed,
                preview: next,
            });
        }
    }

    if let Some(ip) = instr_path {
        let existing = std::fs::read_to_string(&ip).ok();
        let next = upsert_instruction_block(existing.as_deref());
        let changed = existing.as_deref() != Some(next.as_str());
        actions.push(SetupFileAction {
            client_id: spec.id.clone(),
            kind: "instructions".into(),
            path: ip.display().to_string(),
            changed,
            preview: next,
        });
    }

    if let Some(sd) = skills_dir {
        let skill_file = sd.join("locira").join("SKILL.md");
        let existing = std::fs::read_to_string(&skill_file).ok();
        let next = locira_skill_markdown().to_string();
        let changed = existing.as_deref() != Some(next.as_str());
        actions.push(SetupFileAction {
            client_id: spec.id.clone(),
            kind: "skill".into(),
            path: skill_file.display().to_string(),
            changed,
            preview: next,
        });
    }

    if spec.id == "pi" {
        let pi_ext = user_home.join(".pi/agent/extensions/locira.ts");
        let existing = std::fs::read_to_string(&pi_ext).ok();
        let changed = existing.as_deref() != Some(PI_EXTENSION_TS);
        actions.push(SetupFileAction {
            client_id: spec.id.clone(),
            kind: "plugin".into(),
            path: pi_ext.display().to_string(),
            changed,
            preview: PI_EXTENSION_TS.to_string(),
        });
    } else if spec.id == "hermes" {
        let hermes_plug = user_home.join(".hermes/plugins/locira/__init__.py");
        let existing = std::fs::read_to_string(&hermes_plug).ok();
        let changed = existing.as_deref() != Some(HERMES_PLUGIN_INIT_PY);
        actions.push(SetupFileAction {
            client_id: spec.id.clone(),
            kind: "plugin".into(),
            path: hermes_plug.display().to_string(),
            changed,
            preview: HERMES_PLUGIN_INIT_PY.to_string(),
        });
    }

    Ok(actions)
}

fn is_client_configured(spec: &AdapterSpec, user_home: &Path, project_root: Option<&Path>) -> bool {
    let (cfg_path, instr_path, skills_dir) = client_target_paths(spec, user_home, project_root);
    if let Some(cp) = cfg_path {
        if let Ok(raw) = std::fs::read_to_string(&cp) {
            if check_config_has_locira(&raw, spec) {
                return true;
            }
        }
    }
    if let Some(sd) = skills_dir {
        if sd.join("locira/SKILL.md").is_file() {
            return true;
        }
    }
    if spec.id == "pi" && user_home.join(".pi/agent/extensions/locira.ts").is_file() {
        return true;
    }
    if spec.id == "hermes" && user_home.join(".hermes/plugins/locira/__init__.py").is_file() {
        return true;
    }
    if let Some(ip) = instr_path {
        if let Ok(raw) = std::fs::read_to_string(&ip) {
            if raw.contains(INSTR_START) {
                return true;
            }
        }
    }
    false
}

pub fn list_agent_statuses(
    locira_home: &Path,
    user_home: &Path,
    project_root: Option<&Path>,
) -> Result<Vec<AgentStatusDto>> {
    let specs = load_all_adapters(locira_home)?;
    let mut out = Vec::with_capacity(specs.len());
    for spec in specs {
        let det = detect_adapter(&spec, user_home);
        let (cfg_p, instr_p, skill_p) = client_target_paths(&spec, user_home, project_root);
        let configured = is_client_configured(&spec, user_home, project_root);
        out.push(AgentStatusDto {
            id: spec.id,
            name: spec.name,
            method: spec.method,
            config_format: spec.config_format,
            source: spec.source,
            detected: det.detected,
            detect_reasons: det.reasons,
            configured,
            config_path: cfg_p.map(|p| p.display().to_string()),
            instructions_path: instr_p.map(|p| p.display().to_string()),
            skills_dir: skill_p.map(|p| p.display().to_string()),
            restart_hint: spec.restart_hint,
        });
    }
    Ok(out)
}

fn select_profile_models(locira_home: &Path, req_profile: Option<&str>) -> (String, String, String, String) {
    let probe = hardware_probe(locira_home);
    let chosen = req_profile
        .map(str::trim)
        .filter(|s| matches!(s.to_ascii_lowercase().as_str(), "lite" | "standard" | "max"))
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| probe.recommendation.recommended_profile.clone());
    if let Some(spec) = probe.profiles.into_iter().find(|p| p.name == chosen) {
        (spec.name, spec.text_embed_id, spec.reranker_id, spec.visual_model_id)
    } else {
        (
            "lite".into(),
            "BAAI/bge-small-en-v1.5-int8".into(),
            "cross-encoder/ms-marco-MiniLM-L-6-v2-int8".into(),
            "color-layout-512-v1".into(),
        )
    }
}

pub fn build_setup_plan(opts: &SetupOptions) -> Result<SetupPlan> {
    let all_specs = load_all_adapters(&opts.locira_home)?;
    let (profile, embed_model, rerank_model, visual_model) =
        select_profile_models(&opts.locira_home, opts.profile.as_deref());

    let selected_ids: Vec<String> = if let Some(ref explicit) = opts.clients {
        explicit
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    } else if opts.all_detected {
        all_specs
            .iter()
            .filter(|s| detect_adapter(s, &opts.user_home).detected)
            .map(|s| s.id.clone())
            .collect()
    } else {
        Vec::new()
    };

    let mut actions = Vec::new();
    let mut final_clients = Vec::new();
    for id in selected_ids {
        let Some(spec) = all_specs.iter().find(|s| s.id == id) else {
            continue;
        };
        final_clients.push(spec.id.clone());
        let acts = compute_client_actions(
            spec,
            &opts.locira_home,
            &opts.user_home,
            opts.project_root.as_deref(),
            &opts.locira_bin,
        )?;
        actions.extend(acts);
    }

    Ok(SetupPlan {
        locira_home: opts.locira_home.display().to_string(),
        locira_bin: opts.locira_bin.clone(),
        profile,
        embed_model,
        rerank_model,
        visual_model,
        clients: final_clients,
        actions,
        install_service: opts.install_service,
    })
}

pub fn apply_setup_plan(opts: &SetupOptions) -> Result<SetupApplyReport> {
    let plan = build_setup_plan(opts)?;
    if opts.dry_run {
        return Ok(SetupApplyReport {
            ok: true,
            dry_run: true,
            profile: plan.profile,
            backup_dir: None,
            applied_clients: plan.clients,
            files_written: plan.actions.iter().map(|a| a.path.clone()).collect(),
            service_unit: None,
        });
    }

    std::fs::create_dir_all(&opts.locira_home)?;
    let cfg_path = opts.locira_home.join("config.toml");
    let mut cfg = LociraConfig::load_or_default(&cfg_path)?;
    cfg.inference.profile = plan.profile.clone();
    cfg.inference.embed_model = plan.embed_model.clone();
    cfg.inference.rerank_model = plan.rerank_model.clone();
    cfg.inference.visual_model = if plan.visual_model.contains("siglip2") {
        "siglip2".into()
    } else {
        "color_hist".into()
    };
    cfg.save_atomic(&cfg_path)?;

    let ts = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let backup_dir = opts.locira_home.join("setup-backups").join(&ts);
    let mut manifest = load_integrations(&opts.locira_home);
    let now_ts = Utc::now().timestamp();
    let mut files_written = Vec::new();

    for cid in &plan.clients {
        let mut client_files = Vec::new();
        for act in plan.actions.iter().filter(|a| &a.client_id == cid) {
            let dest = PathBuf::from(&act.path);
            let label = format!("{}_{}", act.client_id, act.kind);
            write_atomic_with_backup(&dest, &act.preview, Some(&backup_dir), &label)?;
            files_written.push(act.path.clone());
            client_files.push(act.path.clone());
        }
        manifest.integrations.insert(
            cid.clone(),
            IntegrationRecord {
                id: cid.clone(),
                updated_at: now_ts,
                files: client_files,
            },
        );
    }
    save_integrations(&opts.locira_home, &manifest)?;

    let service_unit = if opts.install_service {
        let unit = service::install_service(
            &opts.locira_bin,
            &opts.locira_home,
            &opts.user_home,
            opts.enable_service_now,
        )?;
        Some(unit.display().to_string())
    } else {
        None
    };

    Ok(SetupApplyReport {
        ok: true,
        dry_run: false,
        profile: plan.profile,
        backup_dir: Some(backup_dir.display().to_string()),
        applied_clients: plan.clients,
        files_written,
        service_unit,
    })
}

pub fn install_single_agent(
    locira_home: &Path,
    user_home: &Path,
    project_root: Option<&Path>,
    client_id: &str,
    locira_bin: &str,
) -> Result<SetupApplyReport> {
    let specs = load_all_adapters(locira_home)?;
    if !specs.iter().any(|s| s.id == client_id) {
        anyhow::bail!("Unknown agent adapter '{client_id}'");
    }
    apply_setup_plan(&SetupOptions {
        locira_home: locira_home.to_path_buf(),
        user_home: user_home.to_path_buf(),
        project_root: project_root.map(Path::to_path_buf),
        locira_bin: locira_bin.to_string(),
        profile: None,
        clients: Some(vec![client_id.to_string()]),
        all_detected: false,
        install_service: false,
        enable_service_now: false,
        dry_run: false,
    })
}

pub fn uninstall_single_agent(
    locira_home: &Path,
    user_home: &Path,
    project_root: Option<&Path>,
    client_id: &str,
) -> Result<Vec<String>> {
    let specs = load_all_adapters(locira_home)?;
    let spec = specs
        .iter()
        .find(|s| s.id == client_id)
        .ok_or_else(|| anyhow::anyhow!("Unknown agent adapter '{client_id}'"))?;
    let (cfg_path, instr_path, skills_dir) = client_target_paths(spec, user_home, project_root);
    let mut touched = Vec::new();

    if let Some(cp) = cfg_path {
        if let Ok(raw) = std::fs::read_to_string(&cp) {
            let next_opt = match spec.config_format.as_str() {
                "json" | "jsonc" => remove_json_config(&raw, spec)?,
                "toml" => remove_toml_config(&raw, spec)?,
                "yaml" => {
                    let cleaned = remove_yaml_block(&raw);
                    if cleaned != raw {
                        Some(cleaned)
                    } else {
                        None
                    }
                }
                "hermes_memory" => remove_hermes_memory_config(&raw),
                _ => None,
            };
            if let Some(next) = next_opt {
                write_atomic_with_backup(&cp, &next, None, "uninstall")?;
                touched.push(cp.display().to_string());
            }
        }
    }

    if let Some(ip) = instr_path {
        if let Ok(raw) = std::fs::read_to_string(&ip) {
            if let Some(next) = remove_instruction_block(&raw) {
                if next.trim().is_empty() {
                    let _ = std::fs::remove_file(&ip);
                } else {
                    write_atomic_with_backup(&ip, &next, None, "uninstall-instr")?;
                }
                touched.push(ip.display().to_string());
            }
        }
    }

    if let Some(sd) = skills_dir {
        let skill_dir = sd.join("locira");
        if skill_dir.is_dir() {
            let _ = std::fs::remove_dir_all(&skill_dir);
            touched.push(skill_dir.display().to_string());
        }
    }

    if spec.id == "pi" {
        let pi_ext = user_home.join(".pi/agent/extensions/locira.ts");
        if pi_ext.is_file() {
            let _ = std::fs::remove_file(&pi_ext);
            touched.push(pi_ext.display().to_string());
        }
    } else if spec.id == "hermes" {
        let h_dir = user_home.join(".hermes/plugins/locira");
        if h_dir.is_dir() {
            let _ = std::fs::remove_dir_all(&h_dir);
            touched.push(h_dir.display().to_string());
        }
    }

    let mut manifest = load_integrations(locira_home);
    if manifest.integrations.remove(client_id).is_some() {
        let _ = save_integrations(locira_home, &manifest);
    }

    Ok(touched)
}

pub fn uninstall_all(
    locira_home: &Path,
    user_home: &Path,
    project_root: Option<&Path>,
    purge_data: bool,
) -> Result<Vec<String>> {
    let mut removed = Vec::new();
    for spec in load_all_adapters(locira_home)? {
        let files = uninstall_single_agent(locira_home, user_home, project_root, &spec.id)?;
        removed.extend(files);
    }
    let _ = service::uninstall_service(user_home, true);
    if purge_data && locira_home.exists() {
        std::fs::remove_dir_all(locira_home)?;
    }
    Ok(removed)
}

pub fn test_single_agent(
    locira_home: &Path,
    user_home: &Path,
    project_root: Option<&Path>,
    client_id: &str,
    locira_bin: &str,
) -> Result<ClientTestReport> {
    let specs = load_all_adapters(locira_home)?;
    let spec = specs
        .iter()
        .find(|s| s.id == client_id)
        .ok_or_else(|| anyhow::anyhow!("Unknown agent adapter '{client_id}'"))?;
    let config_ok = is_client_configured(spec, user_home, project_root);
    let bin_path = Path::new(locira_bin);
    let binary_ok = bin_path.is_file() || adapters::bin_exists_on_path(locira_bin);
    let mut details = Vec::new();
    details.push(if config_ok {
        format!("configuration verified for {}", spec.name)
    } else {
        format!("{} is not configured yet", spec.name)
    });
    details.push(if binary_ok {
        format!("locira executable reachable ({locira_bin})")
    } else {
        format!("locira executable not found on disk ({locira_bin})")
    });
    Ok(ClientTestReport {
        client_id: client_id.into(),
        ok: config_ok && binary_ok,
        config_ok,
        binary_ok,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_22_adapters_loaded_without_legacy_locira_next_and_roundtrip_cleanly() {
        let base = std::env::temp_dir().join(format!("locira_setup_{}", uuid::Uuid::now_v7()));
        let locira_home = base.join("locira_home");
        let user_home = base.join("user_home");
        let proj_dir = base.join("proj");
        std::fs::create_dir_all(&locira_home).unwrap();
        std::fs::create_dir_all(&user_home).unwrap();
        std::fs::create_dir_all(&proj_dir).unwrap();

        let specs = load_all_adapters(&locira_home).unwrap();
        assert_eq!(specs.len(), 22);

        // Seed existing sibling settings in JSONC, TOML, YAML, and Markdown files to ensure preservation
        let zed_cfg = user_home.join(".config/zed/settings.json");
        std::fs::create_dir_all(zed_cfg.parent().unwrap()).unwrap();
        std::fs::write(
            &zed_cfg,
            "// user comment\n{\n  \"theme\": \"One Dark\",\n  \"context_servers\": {\n    \"other\": { \"command\": \"other-mcp\" }\n  }\n}\n",
        )
        .unwrap();

        let codex_cfg = user_home.join(".codex/config.toml");
        std::fs::create_dir_all(codex_cfg.parent().unwrap()).unwrap();
        std::fs::write(
            &codex_cfg,
            "# Keep my codex comment\nmodel = \"o3\"\n\n[mcp_servers.other]\ncommand = \"other-bin\"\n",
        )
        .unwrap();

        let claude_md = user_home.join(".claude/CLAUDE.md");
        std::fs::create_dir_all(claude_md.parent().unwrap()).unwrap();
        std::fs::write(&claude_md, "# Existing user rules\nDo not delete me.\n").unwrap();

        for spec in &specs {
            let fake_bin = locira_home.join("locira-test-bin");
            std::fs::write(&fake_bin, "#!/bin/sh\necho ok\n").unwrap();
            let bin_s = fake_bin.display().to_string();

            let rep = install_single_agent(
                &locira_home,
                &user_home,
                Some(&proj_dir),
                &spec.id,
                &bin_s,
            )
            .unwrap();
            assert!(rep.ok, "install failed for {}", spec.id);

            let test_rep = test_single_agent(
                &locira_home,
                &user_home,
                Some(&proj_dir),
                &spec.id,
                &bin_s,
            )
            .unwrap();
            assert!(test_rep.config_ok, "config_ok failed for {}", spec.id);

            // Idempotent re-run must keep all written files clean
            let rep2 = install_single_agent(
                &locira_home,
                &user_home,
                Some(&proj_dir),
                &spec.id,
                &bin_s,
            )
            .unwrap();
            assert!(rep2.ok);
        }

        // Verify JSONC + TOML + Markdown preserved sibling keys and comments
        let zed_after: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&zed_cfg).unwrap()).unwrap();
        assert_eq!(zed_after["theme"], "One Dark");
        assert!(zed_after["context_servers"]["other"].is_object());
        assert!(zed_after["context_servers"]["locira"].is_object());

        let codex_after = std::fs::read_to_string(&codex_cfg).unwrap();
        assert!(codex_after.contains("# Keep my codex comment"));
        assert!(codex_after.contains("[mcp_servers.other]"));
        assert!(codex_after.contains("[mcp_servers.locira]"));

        let claude_after = std::fs::read_to_string(&claude_md).unwrap();
        assert!(claude_after.contains("Do not delete me."));
        assert!(claude_after.contains(INSTR_START));

        // Verify pi installed extension + skill, hermes installed yaml + plugin
        assert!(user_home.join(".pi/agent/extensions/locira.ts").is_file());
        assert!(user_home.join(".pi/agent/skills/locira/SKILL.md").is_file());
        assert!(user_home.join(".hermes/plugins/locira/__init__.py").is_file());

        // Uninstall all and check unrelated user settings survived intact
        for spec in &specs {
            uninstall_single_agent(&locira_home, &user_home, Some(&proj_dir), &spec.id).unwrap();
        }
        let zed_clean: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&zed_cfg).unwrap()).unwrap();
        assert_eq!(zed_clean["theme"], "One Dark");
        assert!(zed_clean["context_servers"]["other"].is_object());
        assert!(zed_clean["context_servers"].get("locira").is_none());

        let codex_clean = std::fs::read_to_string(&codex_cfg).unwrap();
        assert!(codex_clean.contains("[mcp_servers.other]"));
        assert!(!codex_clean.contains("mcp_servers.locira"));

        let claude_clean = std::fs::read_to_string(&claude_md).unwrap();
        assert!(claude_clean.contains("Do not delete me."));
        assert!(!claude_clean.contains(INSTR_START));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn custom_dropin_adapter_and_dry_run_plan_work() {
        let base = std::env::temp_dir().join(format!("locira_dropin_{}", uuid::Uuid::now_v7()));
        let locira_home = base.join("locira_home");
        let user_home = base.join("user_home");
        std::fs::create_dir_all(locira_home.join("clients.d")).unwrap();
        std::fs::create_dir_all(&user_home).unwrap();

        std::fs::write(
            locira_home.join("clients.d/my-custom.toml"),
            r#"id = "my-custom"
name = "My Custom Agent"
method = "mcp_stdio"
detect_dirs = [".mycustom"]
user_config_path = ".mycustom/mcp.json"
config_format = "json"
key_path = "mcpServers"
"#,
        )
        .unwrap();
        std::fs::create_dir_all(user_home.join(".mycustom")).unwrap();

        let dry = apply_setup_plan(&SetupOptions {
            locira_home: locira_home.clone(),
            user_home: user_home.clone(),
            project_root: None,
            locira_bin: "/usr/local/bin/locira".into(),
            profile: Some("standard".into()),
            clients: None,
            all_detected: true,
            install_service: true,
            enable_service_now: false,
            dry_run: true,
        })
        .unwrap();
        assert!(dry.dry_run);
        assert!(dry.applied_clients.contains(&"my-custom".to_string()));
        assert!(!user_home.join(".mycustom/mcp.json").exists());

        let svc = service::render_systemd_unit("/usr/local/bin/locira", &locira_home);
        assert!(svc.contains("ExecStart=/usr/local/bin/locira"));
        let plist = service::render_launchd_plist("/usr/local/bin/locira", &locira_home);
        assert!(plist.contains("io.locira.daemon"));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn hermes_adapter_wires_native_plugin_without_mcp_duplicate() {
        let base = std::env::temp_dir().join(format!("locira_hermes_{}", uuid::Uuid::now_v7()));
        let locira_home = base.join("locira_home");
        let user_home = base.join("user_home");
        std::fs::create_dir_all(&locira_home).unwrap();
        std::fs::create_dir_all(user_home.join(".hermes")).unwrap();

        let cfg_path = user_home.join(".hermes/config.yaml");
        std::fs::write(
            &cfg_path,
            "model: claude-sonnet\n\
             memory:\n  \
               provider: builtin\n  \
               locira_sync_turns: false\n\n\
             mcp_servers:\n\
             # locira:start\n  \
               locira:\n    \
                 command: locira\n    \
                 args:\n      \
                   - mcp\n\
             # locira:end\n",
        )
        .unwrap();

        let fake_bin = locira_home.join("locira-test-bin");
        std::fs::write(&fake_bin, "#!/bin/sh\necho ok\n").unwrap();
        let bin_s = fake_bin.display().to_string();

        let rep1 = install_single_agent(&locira_home, &user_home, None, "hermes", &bin_s).unwrap();
        assert!(rep1.ok);
        let rep2 = install_single_agent(&locira_home, &user_home, None, "hermes", &bin_s).unwrap();
        assert!(rep2.ok);

        assert!(user_home.join(".hermes/plugins/locira/__init__.py").is_file());
        let after = std::fs::read_to_string(&cfg_path).unwrap();
        assert!(after.contains("provider: locira"), "got:\n{after}");
        assert!(after.contains("locira_home:"), "got:\n{after}");
        assert!(after.contains("locira_sync_turns: false"), "got:\n{after}");
        assert!(after.contains("model: claude-sonnet"), "got:\n{after}");
        assert!(!after.contains("mcp_servers:"), "got:\n{after}");
        assert!(!after.contains("# locira:start"), "got:\n{after}");
        assert!(!after.contains("locira mcp"), "got:\n{after}");

        let test_rep = test_single_agent(&locira_home, &user_home, None, "hermes", &bin_s).unwrap();
        assert!(test_rep.config_ok);

        uninstall_single_agent(&locira_home, &user_home, None, "hermes").unwrap();
        assert!(!user_home.join(".hermes/plugins/locira").exists());
        let cleaned = std::fs::read_to_string(&cfg_path).unwrap();
        assert!(cleaned.contains("model: claude-sonnet"), "got:\n{cleaned}");
        assert!(cleaned.contains("locira_sync_turns: false"), "got:\n{cleaned}");
        assert!(!cleaned.contains("provider: locira"), "got:\n{cleaned}");
        assert!(!cleaned.contains("locira_home:"), "got:\n{cleaned}");

        let specs = load_all_adapters(&locira_home).unwrap();
        let hermes_spec = specs.iter().find(|s| s.id == "hermes").unwrap();
        assert_eq!(hermes_spec.method, "native_plugin");
        assert!(!is_client_configured(hermes_spec, &user_home, None));

        let _ = std::fs::remove_dir_all(&base);
    }
}
