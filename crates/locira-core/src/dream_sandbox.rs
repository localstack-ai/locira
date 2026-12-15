use anyhow::Result;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxBackend {
    BwrapOverlay,
    GitShared,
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
    pub dream_token: String,
}

impl DreamSandbox {
    pub fn new(run_id: i64, sandbox_backend: &str) -> Result<Self> {
        let root_dir = std::env::temp_dir().join(format!("locira-dream-{}", run_id));
        let scratch_dir = root_dir.join("scratch");
        let upper_dir = root_dir.join("upper");
        let work_dir = root_dir.join("work");
        let merged_dir = root_dir.join("merged");
        let repos_dir = root_dir.join("repos");

        for d in [&scratch_dir, &upper_dir, &work_dir, &merged_dir, &repos_dir] {
            std::fs::create_dir_all(d)?;
        }

        let bwrap_ok = if sandbox_backend == "git_shared" {
            false
        } else {
            Command::new("bwrap")
                .arg("--version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
        };

        let backend = if bwrap_ok && cfg!(target_os = "linux") {
            SandboxBackend::BwrapOverlay
        } else {
            SandboxBackend::GitShared
        };

        let mut hasher = DefaultHasher::new();
        run_id.hash(&mut hasher);
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
            .hash(&mut hasher);
        std::process::id().hash(&mut hasher);
        let dream_token = format!("{:016x}{:016x}", hasher.finish(), run_id as u64);

        Ok(Self {
            run_id,
            root_dir,
            scratch_dir,
            upper_dir,
            work_dir,
            merged_dir,
            repos_dir,
            backend,
            dream_token,
        })
    }

    pub fn prepare_repo(&self, live_repo: &Path, slug: &str) -> Result<PathBuf> {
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
        let mut command = if self.backend == SandboxBackend::BwrapOverlay {
            let mut c = Command::new("bwrap");
            c.args(["--ro-bind", "/", "/"])
                .args(["--dev", "/dev"])
                .args(["--proc", "/proc"])
                .args(["--bind"])
                .arg(&self.scratch_dir)
                .arg(&self.scratch_dir);

            if let Some(home) = std::env::var_os("HOME") {
                let home_path = PathBuf::from(&home);
                for secret_dir in [".ssh", ".aws", ".config/gh"] {
                    let p = home_path.join(secret_dir);
                    if p.exists() {
                        c.arg("--tmpfs").arg(p);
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
            }

            c.current_dir(&self.scratch_dir);
            c.args(["sh", "-c", cmd]);
            c
        } else {
            let work_dir = if let Some(repo) = live_repo {
                self.prepare_repo(repo, slug)?
            } else {
                self.scratch_dir.clone()
            };
            let mut c = Command::new("sh");
            c.current_dir(work_dir);
            c.args(["-c", cmd]);
            c
        };

        command
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_CONFIG_PARAMETERS", "'remote.origin.pushurl=DISABLED'")
            .env("LOCIRA_DREAM_TOKEN", &self.dream_token);

        let out = command.output()?;
        let code = out.status.code().unwrap_or(-1);
        let mut combined = String::from_utf8_lossy(&out.stdout).to_string();
        if !out.stderr.is_empty() {
            combined.push('\n');
            combined.push_str(&String::from_utf8_lossy(&out.stderr));
        }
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
            let mut files = Vec::new();
            for entry in std::fs::read_dir(&upper_repo)? {
                let entry = entry?;
                if entry.file_type()?.is_file() {
                    files.push(entry.path().display().to_string());
                }
            }
            return Ok(format!("Modified files in overlay: {}", files.join(", ")));
        }
        Ok(String::new())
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
    fn test_dream_sandbox_readonly_live_repo() {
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

        let sb = DreamSandbox::new(9001, "git_shared").unwrap();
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

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
