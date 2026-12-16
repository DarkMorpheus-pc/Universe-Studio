use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Command;

/// Result of probing a single compiler, SDK, language server, or runtime on the host.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ToolProbeStatus {
    pub id: String,
    pub name: String,
    pub installed: bool,
    pub version: Option<String>,
    pub binary_path: Option<String>,
}

/// Checks whether a binary exists in `$PATH` without spawning a shell.
pub fn find_binary_in_path(binary_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(binary_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn probe_cli_version(id: &str, name: &str, bin: &str, args: &[&str]) -> ToolProbeStatus {
    let found = find_binary_in_path(bin);
    let version = found.as_ref().and_then(|path| {
        Command::new(path)
            .args(args)
            .output()
            .ok()
            .filter(|out| out.status.success())
            .and_then(|out| {
                let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let fallback = String::from_utf8_lossy(&out.stderr).trim().to_string();
                let first_line = if !text.is_empty() { text } else { fallback };
                first_line.lines().next().map(|s| s.trim().to_string())
            })
    });

    ToolProbeStatus {
        id: id.to_string(),
        name: name.to_string(),
        installed: found.is_some(),
        version,
        binary_path: found.map(|p| p.display().to_string()),
    }
}

fn probe_pkg_config(id: &str, name: &str, pkg: &str) -> ToolProbeStatus {
    let version = find_binary_in_path("pkg-config").and_then(|pc| {
        Command::new(pc)
            .args(["--modversion", pkg])
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    });

    ToolProbeStatus {
        id: id.to_string(),
        name: name.to_string(),
        installed: version.is_some(),
        version,
        binary_path: None,
    }
}

/// Probes real installed SDKs, compilers, LSP servers, and local AI runtimes.
pub fn probe_environment() -> Vec<ToolProbeStatus> {
    vec![
        probe_cli_version("dep-rust-toolchain", "rustc", "rustc", &["--version"]),
        probe_cli_version("dep-cargo", "cargo", "cargo", &["--version"]),
        probe_cli_version("dep-rust-analyzer", "rust-analyzer", "rust-analyzer", &["--version"]),
        probe_cli_version("dep-node", "node", "node", &["--version"]),
        probe_cli_version("dep-ts-lsp", "typescript-language-server", "typescript-language-server", &["--version"]),
        probe_pkg_config("dep-gtk4-dev", "gtk4 (pkg-config)", "gtk4"),
        probe_pkg_config("dep-adw-dev", "libadwaita-1 (pkg-config)", "libadwaita-1"),
        probe_cli_version("dep-slint-lsp", "slint-lsp", "slint-lsp", &["--version"]),
        probe_cli_version("dep-clangd", "clangd", "clangd", &["--version"]),
        probe_cli_version("dep-dotnet-sdk", "dotnet", "dotnet", &["--version"]),
        probe_cli_version("dep-android-adb", "adb", "adb", &["version"]),
        probe_cli_version("dep-flutter-sdk", "flutter", "flutter", &["--version"]),
        probe_cli_version("dep-ollama", "ollama", "ollama", &["--version"]),
    ]
}
