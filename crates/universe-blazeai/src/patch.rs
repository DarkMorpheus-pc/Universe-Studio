use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use universe_core::{StudioError, StudioResult};
use universe_fs::{read_workspace_file, resolve_workspace_path, write_workspace_file};
use universe_git::{CheckpointKind, CheckpointOptions, create_checkpoint_with};
use uuid::Uuid;

const PLAN_TTL_SECS: u64 = 300;
const MAX_PLANS: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BlazeDiffLineKind {
    Context,
    Add,
    Remove,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BlazeDiffLine {
    pub kind: BlazeDiffLineKind,
    pub old_line_number: Option<usize>,
    pub new_line_number: Option<usize>,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlazeEditPlanView {
    pub plan_token: String,
    pub target_file_path: String,
    pub summary: String,
    pub model_name: String,
    pub persona_id: String,
    pub file_exists_on_disk: bool,
    pub diff_lines: Vec<BlazeDiffLine>,
    pub proposed_content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlazeApplyEditResult {
    pub applied: bool,
    pub target_file_path: String,
    pub checkpoint_short_oid: Option<String>,
    pub bytes_written: usize,
}

struct StoredEditPlan {
    workspace_root: PathBuf,
    relative_path: String,
    expected_original: Option<String>,
    proposed_content: String,
    created_at: Instant,
    consumed: bool,
}

#[derive(Default)]
pub struct BlazeEditPlanStore {
    plans: Mutex<HashMap<String, StoredEditPlan>>,
}

impl BlazeEditPlanStore {
    pub fn plan_edit(
        &self,
        workspace_root: &Path,
        relative_path: &str,
        proposed_content: String,
        summary: String,
        model_name: String,
        persona_id: String,
    ) -> StudioResult<BlazeEditPlanView> {
        let rel = Path::new(relative_path);
        let resolved = resolve_workspace_path(workspace_root, rel)?;

        let (file_exists_on_disk, expected_original) = if resolved.exists() {
            let file_res = read_workspace_file(workspace_root, rel)?;
            (true, Some(file_res.content))
        } else {
            (false, None)
        };

        let old_text = expected_original.as_deref().unwrap_or("");
        let diff_lines = compute_line_diff(old_text, &proposed_content);
        let plan_token = Uuid::new_v4().to_string();

        let mut guard = self
            .plans
            .lock()
            .map_err(|_| StudioError::BlazeAi("Plan deposu kilitlenemedi".into()))?;
        let now = Instant::now();
        guard.retain(|_, p| !p.consumed && now.duration_since(p.created_at) < Duration::from_secs(PLAN_TTL_SECS));
        if guard.len() >= MAX_PLANS {
            if let Some(oldest) = guard
                .iter()
                .min_by_key(|(_, p)| p.created_at)
                .map(|(k, _)| k.clone())
            {
                guard.remove(&oldest);
            }
        }
        guard.insert(
            plan_token.clone(),
            StoredEditPlan {
                workspace_root: workspace_root.to_path_buf(),
                relative_path: relative_path.to_string(),
                expected_original,
                proposed_content: proposed_content.clone(),
                created_at: now,
                consumed: false,
            },
        );

        Ok(BlazeEditPlanView {
            plan_token,
            target_file_path: relative_path.to_string(),
            summary,
            model_name,
            persona_id,
            file_exists_on_disk,
            diff_lines,
            proposed_content,
        })
    }

    pub fn apply_edit(
        &self,
        workspace_root: &Path,
        plan_token: &str,
        permission_level: u8,
        user_approved: bool,
        checkpoint_label: Option<&str>,
    ) -> StudioResult<BlazeApplyEditResult> {
        if permission_level < 2 {
            return Err(StudioError::BlazeAi(format!(
                "İzin Seviyesi {permission_level} dosya yazma yetkisine sahip değil (en az Seviye 2 gerekir)."
            )));
        }
        if permission_level == 2 && !user_approved {
            return Err(StudioError::BlazeAi(
                "İzin Seviyesi 2 için açık kullanıcı onayı (userApproved=true) zorunludur.".into(),
            ));
        }

        let (rel_path, expected_original, proposed_content) = {
            let mut guard = self
                .plans
                .lock()
                .map_err(|_| StudioError::BlazeAi("Plan deposu kilitlenemedi".into()))?;
            let plan = guard
                .get_mut(plan_token)
                .ok_or_else(|| StudioError::BlazeAi("Geçersiz veya süresi dolmuş değişiklik planı.".into()))?;
            if plan.consumed {
                return Err(StudioError::BlazeAi("Bu değişiklik planı zaten uygulandı (tek kullanımlık).".into()));
            }
            if Instant::now().duration_since(plan.created_at) >= Duration::from_secs(PLAN_TTL_SECS) {
                return Err(StudioError::BlazeAi("Değişiklik planının süresi doldu; lütfen yeni bir diff oluşturun.".into()));
            }
            if plan.workspace_root != workspace_root {
                return Err(StudioError::BlazeAi("Plan aktif çalışma alanı ile eşleşmiyor.".into()));
            }
            plan.consumed = true;
            (
                plan.relative_path.clone(),
                plan.expected_original.clone(),
                plan.proposed_content.clone(),
            )
        };

        let rel = Path::new(&rel_path);
        let resolved = resolve_workspace_path(workspace_root, rel)?;
        match (&expected_original, resolved.exists()) {
            (Some(expected), true) => {
                let current = read_workspace_file(workspace_root, rel)?;
                if &current.content != expected {
                    return Err(StudioError::BlazeAi(format!(
                        "`{rel_path}` plan oluşturulduktan sonra diskte değişti (TOCTOU koruması). Lütfen planı yenileyin."
                    )));
                }
            }
            (Some(_), false) => {
                return Err(StudioError::BlazeAi(format!(
                    "`{rel_path}` plan oluşturulduktan sonra diskten silindi."
                )));
            }
            (None, true) => {
                return Err(StudioError::BlazeAi(format!(
                    "`{rel_path}` plan oluşturulduktan sonra diskte başka bir işlemle oluşturuldu."
                )));
            }
            (None, false) => {}
        }

        let label = checkpoint_label.unwrap_or("BlazeAI dosya düzenlemesi öncesi otomatik kayıt");
        let checkpoint_short_oid = if workspace_root.join(".git").exists() {
            Some(
                create_checkpoint_with(
                    workspace_root,
                    label,
                    CheckpointKind::Auto,
                    &CheckpointOptions::default(),
                )?
                .short_oid,
            )
        } else {
            None
        };

        let bytes_written = proposed_content.len();
        write_workspace_file(workspace_root, rel, &proposed_content)?;

        Ok(BlazeApplyEditResult {
            applied: true,
            target_file_path: rel_path,
            checkpoint_short_oid,
            bytes_written,
        })
    }

    pub fn discard_plan(&self, plan_token: &str) -> bool {
        if let Ok(mut guard) = self.plans.lock() {
            guard.remove(plan_token).is_some()
        } else {
            false
        }
    }
}

/// Extracts `<<<BLAZE_EDIT path="...">>>\n...\n<<<END_BLAZE_EDIT>>>` blocks from LLM output.
pub fn extract_edit_proposals(response_text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = response_text;
    while let Some(start) = rest.find("<<<BLAZE_EDIT ") {
        let after_marker = &rest[start + "<<<BLAZE_EDIT ".len()..];
        let Some(header_end) = after_marker.find(">>>") else {
            break;
        };
        let header = &after_marker[..header_end];
        let body_start = &after_marker[header_end + 3..];
        let Some(end_idx) = body_start.find("<<<END_BLAZE_EDIT>>>") else {
            break;
        };
        if let Some(path) = extract_quoted_path(header) {
            let mut body = body_start[..end_idx].to_string();
            if body.starts_with('\n') {
                body.remove(0);
            }
            out.push((path, body));
        }
        rest = &body_start[end_idx + "<<<END_BLAZE_EDIT>>>".len()..];
    }
    out
}

fn extract_quoted_path(header: &str) -> Option<String> {
    let pos = header.find("path=\"")?;
    let tail = &header[pos + 6..];
    let end = tail.find('"')?;
    let p = tail[..end].trim();
    if p.is_empty() { None } else { Some(p.to_string()) }
}

pub fn compute_line_diff(old_text: &str, new_text: &str) -> Vec<BlazeDiffLine> {
    let old_lines: Vec<&str> = old_text.lines().collect();
    let new_lines: Vec<&str> = new_text.lines().collect();
    let n = old_lines.len();
    let m = new_lines.len();

    // Simple bounded LCS for clean unified diff output
    if n * m > 200_000 {
        let mut out = Vec::new();
        for (i, line) in old_lines.iter().enumerate() {
            out.push(BlazeDiffLine {
                kind: BlazeDiffLineKind::Remove,
                old_line_number: Some(i + 1),
                new_line_number: None,
                content: (*line).to_string(),
            });
        }
        for (j, line) in new_lines.iter().enumerate() {
            out.push(BlazeDiffLine {
                kind: BlazeDiffLineKind::Add,
                old_line_number: None,
                new_line_number: Some(j + 1),
                content: (*line).to_string(),
            });
        }
        return out;
    }

    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if old_lines[i] == new_lines[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }

    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if old_lines[i] == new_lines[j] {
            out.push(BlazeDiffLine {
                kind: BlazeDiffLineKind::Context,
                old_line_number: Some(i + 1),
                new_line_number: Some(j + 1),
                content: old_lines[i].to_string(),
            });
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(BlazeDiffLine {
                kind: BlazeDiffLineKind::Remove,
                old_line_number: Some(i + 1),
                new_line_number: None,
                content: old_lines[i].to_string(),
            });
            i += 1;
        } else {
            out.push(BlazeDiffLine {
                kind: BlazeDiffLineKind::Add,
                old_line_number: None,
                new_line_number: Some(j + 1),
                content: new_lines[j].to_string(),
            });
            j += 1;
        }
    }
    while i < n {
        out.push(BlazeDiffLine {
            kind: BlazeDiffLineKind::Remove,
            old_line_number: Some(i + 1),
            new_line_number: None,
            content: old_lines[i].to_string(),
        });
        i += 1;
    }
    while j < m {
        out.push(BlazeDiffLine {
            kind: BlazeDiffLineKind::Add,
            old_line_number: None,
            new_line_number: Some(j + 1),
            content: new_lines[j].to_string(),
        });
        j += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_blaze_edit_proposals() {
        let raw = "Tamam, güncelledim:\n<<<BLAZE_EDIT path=\"src/App.tsx\">>>\nexport const x = 2;\n<<<END_BLAZE_EDIT>>>\n";
        let props = extract_edit_proposals(raw);
        assert_eq!(props.len(), 1);
        assert_eq!(props[0].0, "src/App.tsx");
        assert_eq!(props[0].1, "export const x = 2;\n");
    }

    #[test]
    fn plan_store_enforces_permission_approval_toctou_and_git_checkpoint() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        std::fs::create_dir_all(root.join("src")).expect("mkdir");
        std::fs::write(root.join("src/App.tsx"), "export const a = 1;\n").expect("write");
        universe_git::init_repository(root).expect("git init");
        universe_git::create_initial_commit(root, "init").expect("init commit");

        let store = BlazeEditPlanStore::default();
        let plan = store
            .plan_edit(
                root,
                "src/App.tsx",
                "export const a = 2;\n".into(),
                "Update constant".into(),
                "qwen3.5:9b".into(),
                "koz".into(),
            )
            .expect("plan_edit");

        // Level 1 rejected
        let err_lvl = store
            .apply_edit(root, &plan.plan_token, 1, true, None)
            .expect_err("level 1 must fail");
        assert!(err_lvl.to_string().contains("İzin Seviyesi 1"));

        // Level 2 without user approval rejected
        let err_app = store
            .apply_edit(root, &plan.plan_token, 2, false, None)
            .expect_err("unapproved level 2 must fail");
        assert!(err_app.to_string().contains("userApproved=true"));

        // Level 2 with approval creates Git checkpoint and writes file
        let res = store
            .apply_edit(root, &plan.plan_token, 2, true, Some("BlazeAI test"))
            .expect("apply_edit");
        assert!(res.applied);
        assert!(res.checkpoint_short_oid.is_some());
        assert_eq!(
            std::fs::read_to_string(root.join("src/App.tsx")).unwrap(),
            "export const a = 2;\n"
        );

        // One-time token cannot be reused
        let err_reuse = store
            .apply_edit(root, &plan.plan_token, 2, true, None)
            .expect_err("reuse must fail");
        assert!(err_reuse.to_string().contains("zaten uygulandı"));

        // TOCTOU protection: modify disk after planning
        let plan2 = store
            .plan_edit(
                root,
                "src/App.tsx",
                "export const a = 3;\n".into(),
                "Update 3".into(),
                "qwen3.5:9b".into(),
                "persephone".into(),
            )
            .expect("plan2");
        std::fs::write(root.join("src/App.tsx"), "export const a = 999;\n").expect("external edit");
        let err_toctou = store
            .apply_edit(root, &plan2.plan_token, 2, true, None)
            .expect_err("TOCTOU must fail");
        assert!(err_toctou.to_string().contains("TOCTOU"));
    }
}
