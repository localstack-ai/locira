use crate::patchers::write_atomic_with_backup;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceStatus {
    pub platform: String,
    pub unit_path: String,
    pub installed: bool,
    pub running: bool,
}

pub fn service_unit_path(user_home: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        user_home
            .join("Library/LaunchAgents")
            .join("io.locira.daemon.plist")
    } else {
        user_home
            .join(".config/systemd/user")
            .join("locira.service")
    }
}

pub fn render_systemd_unit(locira_bin: &str, locira_home: &Path) -> String {
    let home_s = locira_home.display();
    format!(
        "[Unit]\n\
         Description=Locira Cognitive Memory Engine UI & MCP Daemon\n\
         After=network-online.target\n\n\
         [Service]\n\
         Type=simple\n\
         ExecStart={locira_bin} --home {home_s} ui --host 127.0.0.1 --port 8777\n\
         Restart=on-failure\n\
         RestartSec=3\n\
         Environment=LOCIRA_HOME={home_s}\n\n\
         [Install]\n\
         WantedBy=default.target\n"
    )
}

pub fn render_launchd_plist(locira_bin: &str, locira_home: &Path) -> String {
    let home_s = locira_home.display();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
           <key>Label</key><string>io.locira.daemon</string>\n\
           <key>ProgramArguments</key>\n\
           <array>\n\
             <string>{locira_bin}</string>\n\
             <string>--home</string>\n\
             <string>{home_s}</string>\n\
             <string>ui</string>\n\
             <string>--host</string>\n\
             <string>127.0.0.1</string>\n\
             <string>--port</string>\n\
             <string>8777</string>\n\
           </array>\n\
           <key>RunAtLoad</key><true/>\n\
           <key>KeepAlive</key><true/>\n\
         </dict>\n\
         </plist>\n"
    )
}

pub fn install_service(
    locira_bin: &str,
    locira_home: &Path,
    user_home: &Path,
    enable_now: bool,
) -> Result<PathBuf> {
    let dest = service_unit_path(user_home);
    let body = if cfg!(target_os = "macos") {
        render_launchd_plist(locira_bin, locira_home)
    } else {
        render_systemd_unit(locira_bin, locira_home)
    };
    write_atomic_with_backup(&dest, &body, None, "service")?;

    if enable_now {
        #[cfg(target_os = "linux")]
        {
            let _ = std::process::Command::new("systemctl")
                .args(["--user", "daemon-reload"])
                .status();
            let _ = std::process::Command::new("systemctl")
                .args(["--user", "enable", "--now", "locira.service"])
                .status();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("launchctl")
                .args(["load", "-w", &dest.to_string_lossy()])
                .status();
        }
    }
    Ok(dest)
}

pub fn uninstall_service(user_home: &Path, stop_now: bool) -> Result<bool> {
    let dest = service_unit_path(user_home);
    if stop_now {
        #[cfg(target_os = "linux")]
        {
            let _ = std::process::Command::new("systemctl")
                .args(["--user", "disable", "--now", "locira.service"])
                .status();
        }
        #[cfg(target_os = "macos")]
        if dest.exists() {
            let _ = std::process::Command::new("launchctl")
                .args(["unload", "-w", &dest.to_string_lossy()])
                .status();
        }
    }
    if dest.exists() {
        std::fs::remove_file(&dest)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

pub fn service_status(locira_home: &Path, user_home: &Path) -> ServiceStatus {
    let dest = service_unit_path(user_home);
    let running = if let Ok(raw) = std::fs::read_to_string(locira_home.join("ui-runtime.json")) {
        serde_json::from_str::<serde_json::Value>(&raw)
            .ok()
            .and_then(|v| v.get("pid").and_then(|p| p.as_u64()))
            .map(|pid| Path::new(&format!("/proc/{pid}")).exists())
            .unwrap_or(false)
    } else {
        false
    };
    ServiceStatus {
        platform: if cfg!(target_os = "macos") {
            "launchd".into()
        } else {
            "systemd".into()
        },
        unit_path: dest.display().to_string(),
        installed: dest.is_file(),
        running,
    }
}
