use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Stdio;
use std::time::Instant;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use universe_core::{StudioError, StudioResult, find_binary_in_path};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ToolchainEntry {
    pub id: String,
    pub name: String,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub available: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ToolchainTaskKind {
    Build,
    Test,
    Run,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolchainOutputEvent {
    pub task_id: String,
    pub stream: String,
    pub line: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolchainTaskResult {
    pub task_id: String,
    pub command_display: String,
    pub exit_code: Option<i32>,
    pub success: bool,
    pub duration_ms: u64,
    pub output_lines: Vec<String>,
}

fn read_tool_version(bin: &Path, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(bin).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().next().map(|l| l.trim().to_string()).filter(|s| !s.is_empty())
}

pub fn probe_toolchains() -> Vec<ToolchainEntry> {
    let specs: &[(&str, &str, &str, &[&str])] = &[
        ("rust-cargo", "Cargo (Rust)", "cargo", &["--version"]),
        ("rust-rustc", "Rustc", "rustc", &["--version"]),
        ("web-npm", "npm (Node.js)", "npm", &["--version"]),
        ("csharp-dotnet", ".NET SDK (C#)", "dotnet", &["--version"]),
        ("android-adb", "Android Debug Bridge (adb)", "adb", &["version"]),
        ("android-gradle", "Gradle", "gradle", &["--version"]),
        ("debug-gdb", "GDB Debugger", "gdb", &["--version"]),
        ("qt-qmake6", "Qt6 (qmake6)", "qmake6", &["--version"]),
        ("pkg-rpmbuild", "RPM Builder (rpmbuild)", "rpmbuild", &["--version"]),
    ];

    specs
        .iter()
        .map(|(id, name, bin, ver_args)| {
            let found = find_binary_in_path(bin);
            let version = found.as_ref().and_then(|p| read_tool_version(p, ver_args));
            let available = version.is_some();
            ToolchainEntry {
                id: (*id).to_string(),
                name: (*name).to_string(),
                binary_path: found.map(|p| p.display().to_string()),
                version,
                available,
            }
        })
        .collect()
}

pub fn resolve_command_for_framework(
    workspace_root: &Path,
    framework: &str,
    task: ToolchainTaskKind,
) -> StudioResult<(String, Vec<String>)> {
    resolve_command_for_framework_with_profile(workspace_root, framework, task, false)
}

pub fn resolve_command_for_framework_with_profile(
    workspace_root: &Path,
    framework: &str,
    task: ToolchainTaskKind,
    release_profile: bool,
) -> StudioResult<(String, Vec<String>)> {
    match framework {
        "rust-gtk4" | "rust" => {
            let bin = find_binary_in_path("cargo")
                .ok_or_else(|| StudioError::Config("`cargo` sistemde bulunamadı.".into()))?;
            let mut args = vec![match task {
                ToolchainTaskKind::Build => "build".to_string(),
                ToolchainTaskKind::Test => "test".to_string(),
                ToolchainTaskKind::Run => "run".to_string(),
            }];
            if release_profile {
                args.push("--release".to_string());
            }
            Ok((bin.display().to_string(), args))
        }
        "csharp-dotnet" | "dotnet" => {
            let bin = find_binary_in_path("dotnet")
                .ok_or_else(|| StudioError::Config("`.NET SDK (dotnet)` sistemde bulunamadı.".into()))?;
            let arg = match task {
                ToolchainTaskKind::Build => "build",
                ToolchainTaskKind::Test => "test",
                ToolchainTaskKind::Run => "run",
            };
            let mut args = vec![arg.to_string(), "--nologo".to_string()];
            if release_profile {
                args.push("-c".to_string());
                args.push("Release".to_string());
            }
            Ok((bin.display().to_string(), args))
        }
        "android-kotlin" | "android" => {
            let gradlew = workspace_root.join("gradlew");
            let bin = if gradlew.is_file() {
                gradlew.display().to_string()
            } else {
                find_binary_in_path("gradle")
                    .ok_or_else(|| StudioError::Config("Android için `gradlew` veya `gradle` bulunamadı.".into()))?
                    .display()
                    .to_string()
            };
            let arg = match (task, release_profile) {
                (ToolchainTaskKind::Build, true) => "assembleRelease",
                (ToolchainTaskKind::Build, false) => "assembleDebug",
                (ToolchainTaskKind::Test, true) => "testReleaseUnitTest",
                (ToolchainTaskKind::Test, false) => "testDebugUnitTest",
                (ToolchainTaskKind::Run, true) => "installRelease",
                (ToolchainTaskKind::Run, false) => "installDebug",
            };
            Ok((bin, vec![arg.to_string()]))
        }
        _ => {
            let bin = find_binary_in_path("npm")
                .ok_or_else(|| StudioError::Config("`npm` sistemde bulunamadı.".into()))?;
            let args = match task {
                ToolchainTaskKind::Build => vec!["run".into(), "build".into()],
                ToolchainTaskKind::Test => vec!["test".into()],
                ToolchainTaskKind::Run => vec!["run".into(), "dev".into()],
            };
            Ok((bin.display().to_string(), args))
        }
    }
}

pub async fn run_toolchain_task(
    workspace_root: &Path,
    framework: &str,
    task: ToolchainTaskKind,
    task_id: String,
    tx: Option<mpsc::Sender<ToolchainOutputEvent>>,
) -> StudioResult<ToolchainTaskResult> {
    run_toolchain_task_with_profile(workspace_root, framework, task, false, task_id, tx).await
}

pub async fn run_toolchain_task_with_profile(
    workspace_root: &Path,
    framework: &str,
    task: ToolchainTaskKind,
    release_profile: bool,
    task_id: String,
    tx: Option<mpsc::Sender<ToolchainOutputEvent>>,
) -> StudioResult<ToolchainTaskResult> {
    let (bin, args) =
        resolve_command_for_framework_with_profile(workspace_root, framework, task, release_profile)?;
    let command_display = format!("{bin} {}", args.join(" "));
    let started = Instant::now();

    let mut child = Command::new(&bin)
        .args(&args)
        .current_dir(workspace_root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| StudioError::Config(format!("Araç zinciri başlatılamadı ({command_display}): {e}")))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let mut out_lines = Vec::new();
    let (line_tx, mut line_rx) = mpsc::channel::<(String, String)>(128);

    if let Some(out) = stdout {
        let ltx = line_tx.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(out).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let _ = ltx.send(("stdout".into(), line)).await;
            }
        });
    }
    if let Some(err) = stderr {
        let ltx = line_tx.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(err).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let _ = ltx.send(("stderr".into(), line)).await;
            }
        });
    }
    drop(line_tx);

    while let Some((stream, line)) = line_rx.recv().await {
        if out_lines.len() < 400 {
            out_lines.push(line.clone());
        }
        if let Some(ref sender) = tx {
            let _ = sender
                .send(ToolchainOutputEvent {
                    task_id: task_id.clone(),
                    stream,
                    line,
                })
                .await;
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| StudioError::Config(format!("Süreç beklenirken hata: {e}")))?;

    Ok(ToolchainTaskResult {
        task_id,
        command_display,
        exit_code: status.code(),
        success: status.success(),
        duration_ms: started.elapsed().as_millis() as u64,
        output_lines: out_lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn probes_toolchains_and_runs_cargo_build_on_temp_crate() {
        let probed = probe_toolchains();
        assert!(probed.iter().any(|t| t.id == "rust-cargo" && t.available));
        assert!(probed.iter().any(|t| t.id == "debug-gdb"));

        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("src")).expect("mkdir");
        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"probe_sample\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .expect("write Cargo.toml");
        std::fs::write(
            dir.path().join("src/main.rs"),
            "fn main() { println!(\"ok\"); }\n",
        )
        .expect("write main.rs");

        let res = run_toolchain_task(
            dir.path(),
            "rust-gtk4",
            ToolchainTaskKind::Build,
            "tc-1".into(),
            None,
        )
        .await
        .expect("cargo build");
        assert!(res.success, "cargo build failed: {:?}", res.output_lines);
    }
}
