use crate::adapters::AdapterSpec;
use anyhow::{Context, Result};
use serde_json::{json, Map, Value};
use std::path::Path;

pub const INSTR_START: &str = "<!-- locira:start -->";
pub const INSTR_END: &str = "<!-- locira:end -->";
pub const YAML_START: &str = "# locira:start";
pub const YAML_END: &str = "# locira:end";

pub const PI_EXTENSION_TS: &str = include_str!("../../../plugins/pi/locira.ts");
pub const HERMES_PLUGIN_INIT_PY: &str = include_str!("../../../plugins/hermes/locira/__init__.py");

pub fn locira_instruction_block() -> String {
    format!(
        "{INSTR_START}\n\
         ## Locira Memory Engine\n\
         - Always query `locira_recall` (or run `locira recall <query>`) before non-trivial tasks or unfamiliar modules to recover past fixes, preferences, and warnings.\n\
         - Record durable bugs, architectural decisions, user preferences, and verified playbooks with `locira_remember` / `locira_record_lesson`.\n\
         - Never store unredacted API keys or credentials; Locira separates `secrets.toml` automatically.\n\
         {INSTR_END}"
    )
}

pub fn locira_skill_markdown() -> &'static str {
    "---\n\
     name: locira\n\
     description: Cognitive persistent memory recall and storage for coding agents via Locira CLI & MCP.\n\
     ---\n\n\
     # Locira Memory Skill\n\n\
     ## Commands\n\
     - Recall context before editing: `locira recall \"<query>\" --json`\n\
     - Store a typed decision/fact/fix: `locira remember --kind decision --title \"...\" --content \"...\"`\n\
     - Record a reusable lesson: `locira lesson record ...`\n\
     - Forget a memory safely: `locira forget <id_or_uid>` (`--hard` to purge)\n\
     - Run local MCP stdio server: `locira mcp --auto-init`\n"
}

/// Strip `//` line comments and `/* ... */` block comments outside JSON strings (JSONC -> JSON).
pub fn strip_jsonc_comments(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let mut in_str = false;
    while i < bytes.len() {
        let c = bytes[i];
        let next = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
        if in_str {
            out.push(c);
            if c == b'\\' && i + 1 < bytes.len() {
                i += 1;
                out.push(bytes[i]);
            } else if c == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if c == b'"' {
            in_str = true;
            out.push(c);
            i += 1;
            continue;
        }
        if c == b'/' && next == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if c == b'/' && next == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        out.push(c);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn build_json_server_payload(spec: &AdapterSpec, locira_bin: &str, locira_home: &str) -> Value {
    match spec.id.as_str() {
        "zed" => json!({
            "source": "custom",
            "command": locira_bin,
            "args": ["mcp", "--auto-init"],
            "env": { "LOCIRA_HOME": locira_home }
        }),
        "opencode" => json!({
            "type": "local",
            "command": [locira_bin, "mcp", "--auto-init"],
            "environment": { "LOCIRA_HOME": locira_home },
            "enabled": true
        }),
        "vscode-copilot" => json!({
            "type": "stdio",
            "command": locira_bin,
            "args": ["mcp", "--auto-init"],
            "env": { "LOCIRA_HOME": locira_home }
        }),
        _ => json!({
            "command": locira_bin,
            "args": ["mcp", "--auto-init"],
            "env": { "LOCIRA_HOME": locira_home }
        }),
    }
}

pub fn upsert_json_config(
    raw: Option<&str>,
    spec: &AdapterSpec,
    locira_bin: &str,
    locira_home: &str,
) -> Result<String> {
    let mut root: Value = match raw {
        Some(txt) if !txt.trim().is_empty() => {
            let cleaned = if spec.config_format == "jsonc" {
                strip_jsonc_comments(txt)
            } else {
                txt.to_string()
            };
            serde_json::from_str(&cleaned)
                .with_context(|| format!("parse JSON config for {}", spec.id))?
        }
        _ => Value::Object(Map::new()),
    };
    if !root.is_object() {
        root = Value::Object(Map::new());
    }

    let parts: Vec<&str> = spec
        .key_path
        .split('.')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let mut cursor = &mut root;
    for part in parts {
        if !cursor.is_object() {
            *cursor = Value::Object(Map::new());
        }
        let obj = cursor.as_object_mut().unwrap();
        cursor = obj
            .entry(part.to_string())
            .or_insert_with(|| Value::Object(Map::new()));
    }
    if !cursor.is_object() {
        *cursor = Value::Object(Map::new());
    }
    cursor.as_object_mut().unwrap().insert(
        "locira".to_string(),
        build_json_server_payload(spec, locira_bin, locira_home),
    );
    Ok(serde_json::to_string_pretty(&root)? + "\n")
}

pub fn remove_json_config(raw: &str, spec: &AdapterSpec) -> Result<Option<String>> {
    if raw.trim().is_empty() {
        return Ok(None);
    }
    let cleaned = if spec.config_format == "jsonc" {
        strip_jsonc_comments(raw)
    } else {
        raw.to_string()
    };
    let Ok(mut root) = serde_json::from_str::<Value>(&cleaned) else {
        return Ok(None);
    };
    let parts: Vec<&str> = spec
        .key_path
        .split('.')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let mut cursor = &mut root;
    for part in parts {
        let Some(next) = cursor.as_object_mut().and_then(|o| o.get_mut(part)) else {
            return Ok(None);
        };
        cursor = next;
    }
    let removed = cursor
        .as_object_mut()
        .map(|o| o.remove("locira").is_some())
        .unwrap_or(false);
    if !removed {
        return Ok(None);
    }
    Ok(Some(serde_json::to_string_pretty(&root)? + "\n"))
}

pub fn upsert_toml_config(
    raw: Option<&str>,
    spec: &AdapterSpec,
    locira_bin: &str,
    locira_home: &str,
) -> Result<String> {
    let mut doc: toml_edit::DocumentMut = match raw {
        Some(txt) if !txt.trim().is_empty() => txt
            .parse()
            .with_context(|| format!("parse TOML config for {}", spec.id))?,
        _ => toml_edit::DocumentMut::new(),
    };
    let key = if spec.key_path.trim().is_empty() {
        "mcp_servers"
    } else {
        spec.key_path.trim()
    };
    if !doc.as_table().contains_key(key) {
        let mut t = toml_edit::Table::new();
        t.set_implicit(true);
        doc[key] = toml_edit::Item::Table(t);
    }
    let mut server_tbl = toml_edit::Table::new();
    server_tbl["command"] = toml_edit::value(locira_bin);
    let mut args = toml_edit::Array::new();
    args.push("mcp");
    args.push("--auto-init");
    server_tbl["args"] = toml_edit::value(args);
    let mut env_tbl = toml_edit::Table::new();
    env_tbl["LOCIRA_HOME"] = toml_edit::value(locira_home);
    server_tbl["env"] = toml_edit::Item::Table(env_tbl);

    if let Some(parent_tbl) = doc[key].as_table_mut() {
        parent_tbl["locira"] = toml_edit::Item::Table(server_tbl);
    }
    Ok(doc.to_string())
}

pub fn remove_toml_config(raw: &str, spec: &AdapterSpec) -> Result<Option<String>> {
    if raw.trim().is_empty() {
        return Ok(None);
    }
    let mut doc: toml_edit::DocumentMut = raw
        .parse()
        .with_context(|| format!("parse TOML config for {}", spec.id))?;
    let key = if spec.key_path.trim().is_empty() {
        "mcp_servers"
    } else {
        spec.key_path.trim()
    };
    let removed = doc
        .get_mut(key)
        .and_then(|item| item.as_table_mut())
        .map(|tbl| tbl.remove("locira").is_some())
        .unwrap_or(false);
    if !removed {
        return Ok(None);
    }
    Ok(Some(doc.to_string()))
}

pub fn remove_yaml_block(raw: &str) -> String {
    let mut out = Vec::new();
    let mut skip = false;
    for line in raw.lines() {
        let tr = line.trim();
        if tr == YAML_START {
            skip = true;
            continue;
        }
        if tr == YAML_END {
            skip = false;
            continue;
        }
        if !skip {
            out.push(line);
        }
    }
    let mut joined = out.join("\n");
    if !joined.is_empty() && !joined.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

pub fn upsert_yaml_config(
    raw: Option<&str>,
    spec: &AdapterSpec,
    locira_bin: &str,
    locira_home: &str,
    conventions_path: &str,
) -> String {
    let cleaned = raw.map(remove_yaml_block).unwrap_or_default();
    let key = if spec.key_path.trim().is_empty() {
        "mcp_servers"
    } else {
        spec.key_path.trim()
    };

    let block = if key == "read" {
        // Aider list entry under `read:`
        format!(
            "{YAML_START}\n  - {conventions_path}\n{YAML_END}"
        )
    } else if spec.id == "goose" {
        format!(
            "{YAML_START}\n\
               locira:\n\
                 name: locira\n\
                 type: stdio\n\
                 enabled: true\n\
                 cmd: {locira_bin}\n\
                 args:\n\
                   - mcp\n\
                   - --auto-init\n\
                 envs:\n\
                   LOCIRA_HOME: \"{locira_home}\"\n\
             {YAML_END}"
        )
    } else {
        format!(
            "{YAML_START}\n\
               locira:\n\
                 command: {locira_bin}\n\
                 args:\n\
                   - mcp\n\
                   - --auto-init\n\
                 env:\n\
                   LOCIRA_HOME: \"{locira_home}\"\n\
             {YAML_END}"
        )
    };

    let section_header = format!("{key}:");
    let lines: Vec<&str> = cleaned.lines().collect();
    if let Some(idx) = lines.iter().position(|l| l.trim() == section_header) {
        let mut new_lines: Vec<String> = lines[..=idx].iter().map(|s| (*s).to_string()).collect();
        new_lines.push(block);
        new_lines.extend(lines[idx + 1..].iter().map(|s| (*s).to_string()));
        let mut out = new_lines.join("\n");
        if !out.ends_with('\n') {
            out.push('\n');
        }
        return out;
    }

    let mut out = cleaned;
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&section_header);
    out.push('\n');
    out.push_str(&block);
    out.push('\n');
    out
}

fn unquote_yaml_scalar(raw: &str) -> String {
    let mut s = raw.trim();
    if let Some((before, _)) = s.split_once(" #") {
        s = before.trim();
    }
    if (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
        || (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2)
    {
        s = &s[1..s.len() - 1];
    }
    s.to_string()
}

fn format_yaml_scalar(val: &str) -> String {
    if val.is_empty()
        || val.contains(':')
        || val.contains('#')
        || val.contains(' ')
        || val.starts_with('\'')
        || val.starts_with('"')
    {
        format!("\"{}\"", val.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        val.to_string()
    }
}

fn strip_empty_mcp_servers_header(raw: &str) -> String {
    let lines: Vec<&str> = raw.lines().collect();
    let mut out: Vec<&str> = Vec::with_capacity(lines.len());
    for (idx, line) in lines.iter().enumerate() {
        let is_top_level = !line.starts_with(' ') && !line.starts_with('\t');
        if is_top_level && line.trim() == "mcp_servers:" {
            let mut has_child = false;
            for next in &lines[idx + 1..] {
                let nt = next.trim();
                if nt.is_empty() || nt.starts_with('#') {
                    continue;
                }
                if next.starts_with(' ') || next.starts_with('\t') {
                    has_child = true;
                }
                break;
            }
            if !has_child {
                continue;
            }
        }
        out.push(*line);
    }
    let mut joined = out.join("\n");
    if !joined.is_empty() && !joined.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

pub fn upsert_hermes_memory_config(raw: Option<&str>, locira_home: &str) -> String {
    let cleaned = raw
        .map(|r| strip_empty_mcp_servers_header(&remove_yaml_block(r)))
        .unwrap_or_default();
    let mut lines: Vec<String> = cleaned.lines().map(|l| l.to_string()).collect();
    let mut mem_idx: Option<usize> = None;
    for (idx, line) in lines.iter().enumerate() {
        let t = line.trim();
        if !line.starts_with(' ')
            && !line.starts_with('\t')
            && (t == "memory:" || t == "memory: {}")
        {
            mem_idx = Some(idx);
            break;
        }
    }

    let desired_home = format_yaml_scalar(locira_home);
    match mem_idx {
        None => {
            if !lines.is_empty() && !lines.last().map(|l| l.is_empty()).unwrap_or(true) {
                lines.push(String::new());
            }
            lines.push("memory:".to_string());
            lines.push("  memory_enabled: true".to_string());
            lines.push("  user_profile_enabled: true".to_string());
            lines.push("  provider: locira".to_string());
            lines.push(format!("  locira_home: {desired_home}"));
        }
        Some(start) => {
            lines[start] = "memory:".to_string();
            let mut end = start + 1;
            while end < lines.len() {
                let l = &lines[end];
                let t = l.trim();
                if !t.is_empty()
                    && !t.starts_with('#')
                    && !l.starts_with(' ')
                    && !l.starts_with('\t')
                {
                    break;
                }
                end += 1;
            }
            let mut saw_provider = false;
            let mut saw_home = false;
            let mut saw_mem_en = false;
            let mut saw_user_en = false;
            for line in &mut lines[start + 1..end] {
                let t = line.trim();
                if t.is_empty() || t.starts_with('#') {
                    continue;
                }
                let indent: String = line.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
                if let Some((k, _)) = t.split_once(':') {
                    match k.trim() {
                        "provider" => {
                            *line = format!("{indent}provider: locira");
                            saw_provider = true;
                        }
                        "locira_home" => {
                            *line = format!("{indent}locira_home: {desired_home}");
                            saw_home = true;
                        }
                        "memory_enabled" => {
                            *line = format!("{indent}memory_enabled: true");
                            saw_mem_en = true;
                        }
                        "user_profile_enabled" => {
                            *line = format!("{indent}user_profile_enabled: true");
                            saw_user_en = true;
                        }
                        _ => {}
                    }
                }
            }
            let mut extra = Vec::new();
            if !saw_mem_en {
                extra.push("  memory_enabled: true".to_string());
            }
            if !saw_user_en {
                extra.push("  user_profile_enabled: true".to_string());
            }
            if !saw_provider {
                extra.push("  provider: locira".to_string());
            }
            if !saw_home {
                extra.push(format!("  locira_home: {desired_home}"));
            }
            if !extra.is_empty() {
                let mut insert_at = end;
                while insert_at > start + 1 && lines[insert_at - 1].trim().is_empty() {
                    insert_at -= 1;
                }
                lines.splice(insert_at..insert_at, extra);
            }
        }
    }

    let mut out = lines.join("\n");
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

pub fn remove_hermes_memory_config(raw: &str) -> Option<String> {
    let cleaned = strip_empty_mcp_servers_header(&remove_yaml_block(raw));
    let mut lines: Vec<String> = cleaned.lines().map(|l| l.to_string()).collect();

    if let Some(start) = lines.iter().position(|l| {
        !l.starts_with(' ') && !l.starts_with('\t') && l.trim() == "memory:"
    }) {
        let mut end = start + 1;
        while end < lines.len() {
            let l = &lines[end];
            let t = l.trim();
            if !t.is_empty()
                && !t.starts_with('#')
                && !l.starts_with(' ')
                && !l.starts_with('\t')
            {
                break;
            }
            end += 1;
        }

        let mut kept_section = Vec::with_capacity(end - (start + 1));
        for line in &lines[start + 1..end] {
            let t = line.trim();
            let mut drop_line = false;
            if !t.is_empty() && !t.starts_with('#') {
                if let Some((k, v)) = t.split_once(':') {
                    match k.trim() {
                        "provider" if unquote_yaml_scalar(v) == "locira" => drop_line = true,
                        "locira_home" => drop_line = true,
                        _ => {}
                    }
                }
            }
            if !drop_line {
                kept_section.push(line.clone());
            }
        }
        lines.splice(start + 1..end, kept_section);
    }

    let mut next = lines.join("\n");
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    if next != raw {
        Some(next)
    } else {
        None
    }
}

pub fn check_hermes_memory_config(raw: &str) -> bool {
    let mut in_memory = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let is_top_level = !line.starts_with(' ') && !line.starts_with('\t');
        if is_top_level {
            in_memory = trimmed == "memory:";
            continue;
        }
        if !in_memory {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.trim() == "provider" && unquote_yaml_scalar(v) == "locira" {
                return true;
            }
        }
    }
    false
}

pub fn upsert_instruction_block(raw: Option<&str>) -> String {
    let block = locira_instruction_block();
    let existing = raw.unwrap_or("");
    if let (Some(s), Some(e)) = (existing.find(INSTR_START), existing.find(INSTR_END)) {
        if e >= s {
            let after_end = e + INSTR_END.len();
            let before = existing[..s].trim_end();
            let after = existing[after_end..].trim_start();
            let mut out = String::new();
            if !before.is_empty() {
                out.push_str(before);
                out.push_str("\n\n");
            }
            out.push_str(&block);
            if !after.is_empty() {
                out.push_str("\n\n");
                out.push_str(after);
            }
            out.push('\n');
            return out;
        }
    }
    let trimmed = existing.trim_end();
    if trimmed.is_empty() {
        format!("{block}\n")
    } else {
        format!("{trimmed}\n\n{block}\n")
    }
}

pub fn remove_instruction_block(raw: &str) -> Option<String> {
    let s = raw.find(INSTR_START)?;
    let e = raw.find(INSTR_END)?;
    if e < s {
        return None;
    }
    let after_end = e + INSTR_END.len();
    let before = raw[..s].trim_end();
    let after = raw[after_end..].trim_start();
    let combined = match (before.is_empty(), after.is_empty()) {
        (true, true) => String::new(),
        (false, true) => format!("{before}\n"),
        (true, false) => format!("{after}\n"),
        (false, false) => format!("{before}\n\n{after}\n"),
    };
    Some(combined)
}

pub fn check_config_has_locira(raw: &str, spec: &AdapterSpec) -> bool {
    match spec.config_format.as_str() {
        "json" | "jsonc" => {
            let cleaned = if spec.config_format == "jsonc" {
                strip_jsonc_comments(raw)
            } else {
                raw.to_string()
            };
            let Ok(mut root) = serde_json::from_str::<Value>(&cleaned) else {
                return false;
            };
            let parts: Vec<&str> = spec
                .key_path
                .split('.')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            let mut cursor = &mut root;
            for part in parts {
                let Some(next) = cursor.as_object_mut().and_then(|o| o.get_mut(part)) else {
                    return false;
                };
                cursor = next;
            }
            cursor
                .as_object()
                .map(|o| o.contains_key("locira"))
                .unwrap_or(false)
        }
        "toml" => {
            let Ok(doc) = raw.parse::<toml_edit::DocumentMut>() else {
                return false;
            };
            let key = if spec.key_path.trim().is_empty() {
                "mcp_servers"
            } else {
                spec.key_path.trim()
            };
            doc.get(key)
                .and_then(|i| i.as_table())
                .map(|t| t.contains_key("locira"))
                .unwrap_or(false)
        }
        "yaml" => raw.contains(YAML_START) && raw.contains("locira"),
        "hermes_memory" => check_hermes_memory_config(raw),
        _ => false,
    }
}

pub fn write_atomic_with_backup(
    dest: &Path,
    content: &str,
    backup_root: Option<&Path>,
    backup_label: &str,
) -> Result<()> {
    if dest.exists() {
        if let Some(broot) = backup_root {
            std::fs::create_dir_all(broot)?;
            let safe_name = backup_label.replace(['/', '\\', ' '], "_");
            std::fs::copy(dest, broot.join(safe_name))?;
        }
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = dest.with_extension(format!("locira-tmp.{}", std::process::id()));
    std::fs::write(&tmp, content)?;
    std::fs::rename(&tmp, dest)?;
    Ok(())
}
