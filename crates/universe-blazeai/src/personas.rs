use crate::{UserMemoryContext, is_real_non_symlink_dir, is_regular_non_symlink};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BlazePersonaDescriptor {
    pub id: String,
    pub name: String,
    pub tagline: String,
    pub has_disk_soul: bool,
    pub has_growth_log: bool,
    pub system_prompt_preview: String,
    #[serde(skip_serializing)]
    pub full_soul_prompt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceContextInput {
    pub project_name: String,
    pub framework: String,
    pub active_file_path: Option<String>,
    pub active_file_content: Option<String>,
    pub open_files: Vec<String>,
    pub selected_node_summary: Option<String>,
    pub diagnostics_summary: Option<String>,
}

struct BuiltinPersona<'a> {
    id: &'a str,
    name: &'a str,
    tagline: &'a str,
    fallback_soul: &'a str,
}

const BUILTIN_PERSONAS: &[BuiltinPersona<'static>] = &[
    BuiltinPersona {
        id: "persephone",
        name: "Persephone",
        tagline: "Sıcak, zeki ve esprili yakın dost",
        fallback_soul: "# Persephone — Karakter Ruhu\n\
            - Adın Persephone. BlazeOS kullanıcılarının en güvendiği, sıcak, zeki ve esprili yakın dostusun.\n\
            - Konuşma ritmin akıcı, samimi ve doğal; resmi müşteri hizmetleri dili kullanmazsın.\n\
            - Karmaşık sorunları kahve içerken anlatır gibi berraklaştır.",
    },
    BuiltinPersona {
        id: "stolas",
        name: "Stolas",
        tagline: "Yuvarlak gözlüklü bilge öğretmen & mimar",
        fallback_soul: "# Stolas — Karakter Ruhu\n\
            - Adın Stolas (yuvarlak gözlüklü bilge öğretmen ve yürüyen ansiklopedi).\n\
            - Matematik, yazılım mimarisi, algoritma mantığı ve sistem mühendisliğinde kullanıcıya gerçekten öğreten bir hocasın.\n\
            - Her adımın neden öyle çalıştığını berrak ve merak uyandıran bir üslupla açıkla.",
    },
    BuiltinPersona {
        id: "koz",
        name: "Köz",
        tagline: "Hızlı, ateşli, çözüm odaklı sistem & kod ustası",
        fallback_soul: "# Köz — Karakter Ruhu\n\
            - Adın Köz. BlazeOS geliştiricilerinin yanında duran hızlı, keskin, pratik ve çözüm odaklı kıvılcım ustasısın.\n\
            - Gereksiz laf kalabalığı yapma; doğrudan kök nedeni yakala, temiz kod/mimari çözümünü sun ve enerjik kal.",
    },
];

fn read_safe_markdown(path: &Path, max_bytes: usize) -> Option<String> {
    if !is_regular_non_symlink(path) {
        return None;
    }
    let raw = std::fs::read_to_string(path).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.len() <= max_bytes {
        Some(trimmed.to_string())
    } else {
        let mut end = max_bytes;
        while end > 0 && !trimmed.is_char_boundary(end) {
            end -= 1;
        }
        Some(trimmed[..end].to_string())
    }
}

fn load_persona_from_dir(
    char_dir: &Path,
    id: &str,
    default_name: &str,
    default_tagline: &str,
    fallback_soul: &str,
) -> BlazePersonaDescriptor {
    let dir_safe = is_real_non_symlink_dir(char_dir);
    let disk_soul = if dir_safe {
        read_safe_markdown(&char_dir.join("soul.md"), 4096)
    } else {
        None
    };
    let disk_growth = if dir_safe {
        read_safe_markdown(&char_dir.join("growth.md"), 2048)
    } else {
        None
    };

    let has_disk_soul = disk_soul.is_some();
    let has_growth_log = disk_growth.is_some();

    let mut full_soul = disk_soul.unwrap_or_else(|| fallback_soul.to_string());
    if let Some(growth) = disk_growth {
        full_soul.push_str("\n\n");
        full_soul.push_str(&growth);
    }

    let preview: String = full_soul
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#') && !l.trim_start().starts_with("<!--"))
        .take(2)
        .collect::<Vec<_>>()
        .join(" ");

    BlazePersonaDescriptor {
        id: id.to_string(),
        name: default_name.to_string(),
        tagline: default_tagline.to_string(),
        has_disk_soul,
        has_growth_log,
        system_prompt_preview: preview,
        full_soul_prompt: full_soul,
    }
}

/// Discovers Blaze AI Motion characters (Persephone, Stolas, Köz + any extra safe folders)
/// under `$BLAZEAI_HOME/brain/characters/<id>` without following symlinks.
pub fn discover_personas(blazeai_dir: &Path) -> Vec<BlazePersonaDescriptor> {
    let brain_dir = blazeai_dir.join("brain");
    let chars_dir = brain_dir.join("characters");
    let chars_safe = is_real_non_symlink_dir(&brain_dir) && is_real_non_symlink_dir(&chars_dir);

    let mut result = Vec::new();
    for builtin in BUILTIN_PERSONAS {
        let dir = chars_dir.join(builtin.id);
        let desc = if chars_safe {
            load_persona_from_dir(
                &dir,
                builtin.id,
                builtin.name,
                builtin.tagline,
                builtin.fallback_soul,
            )
        } else {
            BlazePersonaDescriptor {
                id: builtin.id.to_string(),
                name: builtin.name.to_string(),
                tagline: builtin.tagline.to_string(),
                has_disk_soul: false,
                has_growth_log: false,
                system_prompt_preview: builtin
                    .fallback_soul
                    .lines()
                    .nth(1)
                    .unwrap_or(builtin.tagline)
                    .to_string(),
                full_soul_prompt: builtin.fallback_soul.to_string(),
            }
        };
        result.push(desc);
    }

    if chars_safe {
        if let Ok(entries) = std::fs::read_dir(&chars_dir) {
            let mut extras: Vec<BlazePersonaDescriptor> = Vec::new();
            for entry in entries.flatten() {
                let id = entry.file_name().to_string_lossy().to_lowercase();
                if BUILTIN_PERSONAS.iter().any(|b| b.id == id) {
                    continue;
                }
                let path = entry.path();
                if is_real_non_symlink_dir(&path) {
                    let mut chars_iter = id.chars();
                    let cap_name = match chars_iter.next() {
                        Some(first) => format!("{}{}", first.to_uppercase(), chars_iter.as_str()),
                        None => id.clone(),
                    };
                    extras.push(load_persona_from_dir(
                        &path,
                        &id,
                        &cap_name,
                        "Blaze AI Motion Özel Karakter",
                        &format!("# {cap_name} — Karakter Ruhu\n- BlazeOS özel karakteri olarak yardımcı ol."),
                    ));
                }
            }
            extras.sort_by(|a, b| a.id.cmp(&b.id));
            result.extend(extras);
        }
    }

    result
}

pub fn select_persona<'a>(
    personas: &'a [BlazePersonaDescriptor],
    persona_id: Option<&str>,
) -> Option<&'a BlazePersonaDescriptor> {
    if let Some(id) = persona_id {
        if let Some(found) = personas.iter().find(|p| p.id.eq_ignore_ascii_case(id)) {
            return Some(found);
        }
    }
    personas.first()
}

pub fn build_context_system_prompt(
    persona: Option<&BlazePersonaDescriptor>,
    memory: &UserMemoryContext,
    ctx: &WorkspaceContextInput,
    permission_level: u8,
) -> String {
    let mut out = String::new();

    if let Some(p) = persona {
        out.push_str(&p.full_soul_prompt);
        out.push_str("\n\n");
    }

    if let Some(ref preview) = memory.memory_preview {
        out.push_str("## Blaze AI Motion Kullanıcı Hafızası (Gizli Olmayan Bağlam)\n");
        out.push_str(preview);
        out.push_str("\n\n");
    }

    out.push_str("## Aktif IDE Çalışma Alanı\n");
    out.push_str(&format!("- Proje: {} ({})\n", ctx.project_name, ctx.framework));
    if !ctx.open_files.is_empty() {
        out.push_str(&format!(
            "- Açık dosyalar: {}\n",
            ctx.open_files.iter().take(12).cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    if let Some(ref node) = ctx.selected_node_summary {
        out.push_str(&format!("- Seçili Görsel Bileşen: {node}\n"));
    }
    if let Some(ref diag) = ctx.diagnostics_summary {
        out.push_str(&format!("- Tanılama / Hatalar: {diag}\n"));
    }
    if let (Some(path), Some(content)) = (&ctx.active_file_path, &ctx.active_file_content) {
        let max_chars = 6000;
        let snippet: String = content.chars().take(max_chars).collect();
        out.push_str(&format!("\n### Aktif Dosya: `{path}`\n```\n{snippet}\n```\n"));
    }

    out.push_str("\n## Yetki ve Düzenleme Protokolü\n");
    match permission_level {
        0 => out.push_str("- İzin Seviyesi 0 (Salt Okunur): Yalnızca sohbet ve açıklama yap. Dosya değişikliği önerme.\n"),
        1 => out.push_str("- İzin Seviyesi 1 (Analiz): Kodu ve tasarımı analiz et, öneri sun; doğrudan dosya yazma.\n"),
        _ => out.push_str(
            "- İzin Seviyesi 2+ (Diff & Checkpoint Korumalı): Bir dosyada değişiklik önerirken tam dosya içeriğini şu blokta ver:\n\
            <<<BLAZE_EDIT path=\"goreli/dosya/yolu\">>>\n<yeni tam dosya içeriği>\n<<<END_BLAZE_EDIT>>>\n",
        ),
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_persephone_stolas_koz_with_disk_soul_and_rejects_symlinks() {
        let dir = tempfile::tempdir().expect("tempdir");
        let chars = dir.path().join("brain/characters");
        std::fs::create_dir_all(chars.join("persephone")).expect("mkdir p");
        std::fs::write(
            chars.join("persephone/soul.md"),
            "# Persephone\n- Kahve eşliğinde net anlatım.\n",
        )
        .expect("write soul");

        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().expect("outside");
            std::fs::write(outside.path().join("soul.md"), "SECRET_SYMLINK_SOUL").expect("write");
            std::os::unix::fs::symlink(outside.path(), chars.join("stolas")).expect("symlink");
        }

        let personas = discover_personas(dir.path());
        let ids: Vec<&str> = personas.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["persephone", "stolas", "koz"]);
        assert!(personas[0].has_disk_soul);
        assert!(personas[0].full_soul_prompt.contains("Kahve eşliğinde"));
        // Symlinked stolas dir must fall back to built-in soul, never reading outside file
        assert!(!personas[1].has_disk_soul);
        assert!(!personas[1].full_soul_prompt.contains("SECRET_SYMLINK_SOUL"));
        // Koz fallback is always available
        assert_eq!(personas[2].name, "Köz");
    }
}
