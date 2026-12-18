use anyhow::Result;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_OUTPUT_BYTES: usize = 65_536;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxBackend {
    BwrapOverlay,
    GitShared,
}

/// Probe whether `bwrap` can actually create unprivileged user + network namespaces
/// (catching Ubuntu 23.10+ `apparmor_restrict_unprivileged_userns=1` and container limits).
pub fn probe_bwrap() -> (bool, String) {
    if !cfg!(target_os = "linux") {
        return (false, "bubblewrap is only supported on Linux".to_string());
    }
    match Command::new("bwrap")
        .args(["--unshare-all", "--ro-bind", "/", "/", "true"])
        .output()
    {
        Ok(out) if out.status.success() => (true, "bwrap unprivileged namespaces available".to_string()),
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let reason = if err.is_empty() {
                format!("bwrap exited with status {}", out.status)
            } else {
                err
            };
            (false, reason)
        }
        Err(e) => (false, format!("bwrap not found or unusable: {e}")),
    }
}

fn csprng_hex_token() -> String {
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}

pub struct DreamSandbox {
    pub run_id: i64,
    pub root_dir: PathBuf,
    pub scratch_dir: PathBuf,
    pub upper_dir: PathBuf,
    pub work_dir: PathBuf,
    pub merged_dir: PathBuf,
    pub repos_dir: PathBuf,
    pub backend: SandboxBackend,
    pub bwrap_probe_reason: String,
    pub dream_token: String,
    pub timeout_secs: u64,
    pub mem_limit_mb: u64,
    pub allow_unsandboxed_tests: bool,
    live_repos: Mutex<HashMap<String, PathBuf>>,
}

impl DreamSandbox {
    pub fn new(run_id: i64, sandbox_backend: &str) -> Result<Self> {
        let root_dir = std::env::temp_dir().join(format!(
            "locira-dream-{}-{}",
            run_id,
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        ));
        let scratch_dir = root_dir.join("scratch");
        let upper_dir = root_dir.join("upper");
        let work_dir = root_dir.join("work");
        let merged_dir = root_dir.join("merged");
        let repos_dir = root_dir.join("repos");

        for d in [&scratch_dir, &upper_dir, &work_dir, &merged_dir, &repos_dir] {
            std::fs::create_dir_all(d)?;
        }

        let (bwrap_ok, bwrap_reason) = if sandbox_backend == "git_shared" {
            (false, "forced git_shared backend".to_string())
        } else {
            probe_bwrap()
        };

        let backend = if bwrap_ok && cfg!(target_os = "linux") {
            SandboxBackend::BwrapOverlay
        } else {
            SandboxBackend::GitShared
        };

        let dream_token = csprng_hex_token();

        Ok(Self {
            run_id,
            root_dir,
            scratch_dir,
            upper_dir,
            work_dir,
            merged_dir,
            repos_dir,
            backend,
            bwrap_probe_reason: bwrap_reason,
            dream_token,
            timeout_secs: 300,
            mem_limit_mb: 2048,
            allow_unsandboxed_tests: false,
            live_repos: Mutex::new(HashMap::new()),
        })
    }

    pub fn prepare_repo(&self, live_repo: &Path, slug: &str) -> Result<PathBuf> {
        if let Ok(mut map) = self.live_repos.lock() {
            map.insert(slug.to_string(), live_repo.to_path_buf());
        }
        if self.backend == SandboxBackend::GitShared {
            let dest = self.repos_dir.join(slug);
            if !dest.exists() {
                let out = Command::new("git")
                    .args(["clone", "--shared", "--no-hardlinks"])
                    .arg(live_repo)
                    .arg(&dest)
                    .output()?;
                if !out.status.success() {
                    anyhow::bail!(
                        "git clone --shared failed: {}",
                        String::from_utf8_lossy(&out.stderr)
                    );
                }
                let _ = Command::new("git")
                    .arg("-C")
                    .arg(&dest)
                    .args(["config", "remote.origin.pushurl", "DISABLED"])
                    .output();
            }
            Ok(dest)
        } else {
            let repo_upper = self.upper_dir.join(slug);
            std::fs::create_dir_all(&repo_upper)?;
            Ok(live_repo.to_path_buf())
        }
    }

    pub fn run_in_sandbox(&self, live_repo: Option<&Path>, slug: &str, cmd: &str) -> Result<(i32, String)> {
        if self.backend == SandboxBackend::GitShared && !self.allow_unsandboxed_tests {
            anyhow::bail!(
                "approval_required: GitShared fallback provides file isolation only (reason: {}). Explicit approval is required before executing sandbox test commands.",
                self.bwrap_probe_reason
            );
        }

        if let Some(repo) = live_repo {
            if let Ok(mut map) = self.live_repos.lock() {
                map.insert(slug.to_string(), repo.to_path_buf());
            }
        }

        let wrapped_cmd = if self.mem_limit_mb > 0 {
            let kb = self.mem_limit_mb.saturating_mul(1024);
            format!("ulimit -v {kb} 2>/dev/null || true; {cmd}")
        } else {
            cmd.to_string()
        };

        let mut command = if self.backend == SandboxBackend::BwrapOverlay {
            let mut c = Command::new("bwrap");
            c.args([
                "--unshare-all",
                "--die-with-parent",
                "--new-session",
                "--ro-bind",
                "/",
                "/",
                "--dev",
                "/dev",
                "--proc",
                "/proc",
                "--tmpfs",
                "/tmp",
                "--bind",
            ])
            .arg(&self.scratch_dir)
            .arg(&self.scratch_dir);

            if let Some(home) = std::env::var_os("HOME") {
                let home_path = PathBuf::from(&home);
                for secret_dir in [
                    ".ssh",
                    ".aws",
                    ".config/gh",
                    ".config/gcloud",
                    ".gnupg",
                    ".kube",
                    ".docker",
                ] {
                    let p = home_path.join(secret_dir);
                    if p.exists() {
                        c.arg("--tmpfs").arg(p);
                    }
                }
                for secret_file in [".locira/secrets.toml", ".locira/config.toml"] {
                    let p = home_path.join(secret_file);
                    if p.exists() {
                        c.args(["--ro-bind", "/dev/null"]).arg(p);
                    }
                }
            }

            if let Some(repo) = live_repo {
                let repo_upper = self.upper_dir.join(slug);
                let repo_work = self.work_dir.join(format!("{}_work", slug));
                let _ = std::fs::create_dir_all(&repo_upper);
                let _ = std::fs::create_dir_all(&repo_work);
                c.arg("--overlay-src")
                    .arg(repo)
                    .arg("--overlay")
                    .arg(&repo_upper)
                    .arg(&repo_work)
                    .arg(repo);

                // Mask .env* files inside the overlay mount
                if let Ok(entries) = std::fs::read_dir(repo) {
                    for entry in entries.flatten() {
                        let name = entry.file_name();
                        let s = name.to_string_lossy();
                        if s.starts_with(".env") && entry.path().is_file() {
                            c.args(["--ro-bind", "/dev/null"]).arg(entry.path());
                        }
                    }
                }
                let repo_locira_dir = repo.join(".locira");
                if repo_locira_dir.is_dir() {
                    c.arg("--tmpfs").arg(repo_locira_dir);
                }
                c.current_dir(repo);
            } else {
                c.current_dir(&self.scratch_dir);
            }

            c.args(["sh", "-c", &wrapped_cmd]);
            c
        } else {
            let work_dir = if let Some(repo) = live_repo {
                self.prepare_repo(repo, slug)?
            } else {
                self.scratch_dir.clone()
            };
            let mut c = Command::new("sh");
            c.current_dir(work_dir);
            c.args(["-c", &wrapped_cmd]);
            c
        };

        command
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_CONFIG_PARAMETERS", "'remote.origin.pushurl=DISABLED'")
            .env("LOCIRA_DREAM_TOKEN", &self.dream_token)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = command.spawn()?;
        let mut stdout_pipe = child.stdout.take();
        let mut stderr_pipe = child.stderr.take();

        let timeout = Duration::from_secs(self.timeout_secs.max(1));
        let start = Instant::now();
        let mut timed_out = false;
        let status = loop {
            if let Some(st) = child.try_wait()? {
                break st;
            }
            if start.elapsed() >= timeout {
                timed_out = true;
                let _ = child.kill();
                break child.wait()?;
            }
            std::thread::sleep(Duration::from_millis(25));
        };

        let mut out_buf = Vec::new();
        if let Some(ref mut sp) = stdout_pipe {
            let _ = sp.take((MAX_OUTPUT_BYTES + 1) as u64).read_to_end(&mut out_buf);
        }
        let mut err_buf = Vec::new();
        if let Some(ref mut ep) = stderr_pipe {
            let _ = ep.take((MAX_OUTPUT_BYTES + 1) as u64).read_to_end(&mut err_buf);
        }

        let mut combined = String::from_utf8_lossy(&out_buf).to_string();
        if !err_buf.is_empty() {
            if !combined.is_empty() {
                combined.push('\n');
            }
            combined.push_str(&String::from_utf8_lossy(&err_buf));
        }
        if timed_out {
            combined.push_str(&format!("\n[dream-sandbox] timed out after {}s", self.timeout_secs));
        }
        if combined.len() > MAX_OUTPUT_BYTES {
            let mut cut = MAX_OUTPUT_BYTES;
            while cut > 0 && !combined.is_char_boundary(cut) {
                cut -= 1;
            }
            combined.truncate(cut);
            combined.push_str("\n...[output truncated at 64 KiB]");
        }

        let code = if timed_out {
            124
        } else {
            status.code().unwrap_or(-1)
        };
        Ok((code, combined))
    }

    pub fn capture_diff(&self, slug: &str) -> Result<String> {
        let clone_dir = self.repos_dir.join(slug);
        if clone_dir.exists() {
            let out = Command::new("git")
                .arg("-C")
                .arg(&clone_dir)
                .args(["diff", "HEAD"])
                .output()?;
            return Ok(String::from_utf8_lossy(&out.stdout).to_string());
        }
        let upper_repo = self.upper_dir.join(slug);
        if upper_repo.exists() {
            let live_repo = self
                .live_repos
                .lock()
                .ok()
                .and_then(|m| m.get(slug).cloned());
            let mut rel_files = Vec::new();
            collect_upper_files(&upper_repo, &upper_repo, &mut rel_files);
            let mut patches = Vec::new();
            for rel in rel_files {
                let modified_path = upper_repo.join(&rel);
                if let Some(ref orig_root) = live_repo {
                    let orig_path = orig_root.join(&rel);
                    let src_arg = if orig_path.exists() {
                        orig_path.as_path()
                    } else {
                        Path::new("/dev/null")
                    };
                    if let Ok(out) = Command::new("diff")
                        .args(["-u"])
                        .arg(src_arg)
                        .arg(&modified_path)
                        .output()
                    {
                        let txt = String::from_utf8_lossy(&out.stdout);
                        if !txt.trim().is_empty() {
                            patches.push(txt.to_string());
                            continue;
                        }
                    }
                }
                patches.push(format!("Modified file in overlay: {}", rel.display()));
            }
            return Ok(patches.join("\n"));
        }
        Ok(String::new())
    }
}

fn collect_upper_files(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_upper_files(root, &p, out);
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(root) {
                out.push(rel.to_path_buf());
            }
        }
    }
}

impl Drop for DreamSandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root_dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dream_sandbox_readonly_live_repo_and_hardening() {
        let tmp = std::env::temp_dir().join(format!("locira_live_repo_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join(".locira")).unwrap();
        std::fs::write(tmp.join("README.md"), "original\n").unwrap();
        std::fs::write(tmp.join(".locira/memory.db"), "live-db").unwrap();

        Command::new("git").arg("-C").arg(&tmp).arg("init").output().unwrap();
        Command::new("git").arg("-C").arg(&tmp).args(["config", "user.email", "test@example.com"]).output().unwrap();
        Command::new("git").arg("-C").arg(&tmp).args(["config", "user.name", "Test"]).output().unwrap();
        Command::new("git").arg("-C").arg(&tmp).args(["add", "README.md"]).output().unwrap();
        Command::new("git").arg("-C").arg(&tmp).args(["commit", "-m", "init"]).output().unwrap();

        let mut sb = DreamSandbox::new(9001, "git_shared").unwrap();
        // Token must be 64 hex chars (256-bit CSPRNG)
        assert_eq!(sb.dream_token.len(), 64);
        assert!(sb.dream_token.chars().all(|c| c.is_ascii_hexdigit()));

        // GitShared refuses unsandboxed execution until explicitly approved
        let unapproved = sb.run_in_sandbox(Some(&tmp), "demo", "echo modified >> README.md");
        assert!(unapproved.is_err());
        assert!(unapproved.unwrap_err().to_string().contains("approval_required"));

        sb.allow_unsandboxed_tests = true;
        let (code, _out) = sb
            .run_in_sandbox(Some(&tmp), "demo", "echo modified >> README.md")
            .unwrap();
        assert_eq!(code, 0);

        let diff = sb.capture_diff("demo").unwrap();
        assert!(diff.contains("modified"), "expected captured diff, got: {diff}");

        let live_readme = std::fs::read_to_string(tmp.join("README.md")).unwrap();
        assert_eq!(live_readme, "original\n");
        let live_db = std::fs::read_to_string(tmp.join(".locira/memory.db")).unwrap();
        assert_eq!(live_db, "live-db");

        // Timeout terminates hung command
        sb.timeout_secs = 1;
        let (tcode, tout) = sb.run_in_sandbox(Some(&tmp), "demo", "sleep 5").unwrap();
        assert_eq!(tcode, 124);
        assert!(tout.contains("timed out"));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
