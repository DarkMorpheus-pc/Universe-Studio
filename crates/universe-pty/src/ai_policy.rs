use serde::{Deserialize, Serialize};

/// Who owns a terminal session. User sessions are real interactive shells controlled by the human;
/// AI sessions are a separate class that the user-facing write/resize IPC can never touch.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SessionOwner {
    User,
    Ai,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "decision", rename_all = "camelCase")]
pub enum AiCommandDecision {
    /// Command is refused outright; it must never reach a shell.
    Denied { reason: String },
    /// Command may only run after an explicit, per-command user approval.
    RequiresUserApproval { command: String },
}

const DENY_PATTERNS: &[(&str, &str)] = &[
    ("sudo", "Yetki yükseltme (sudo) AI için yasak"),
    ("su -", "Yetki yükseltme (su) AI için yasak"),
    ("rm -rf /", "Kök dizini silme girişimi"),
    ("rm -rf ~", "Ev dizinini silme girişimi"),
    ("rm -rf $home", "Ev dizinini silme girişimi"),
    ("mkfs", "Disk biçimlendirme komutu"),
    ("dd if=", "Ham disk yazma komutu"),
    ("> /dev/sd", "Ham disk yazma"),
    (":(){", "Fork bomb"),
    ("| sh", "Uzaktan indirilen betiği çalıştırma"),
    ("| bash", "Uzaktan indirilen betiği çalıştırma"),
    ("chmod -r 777 /", "Kök dizin izinlerini açma"),
    (".ssh", "SSH anahtar dizinine erişim"),
    (".gnupg", "GPG anahtar dizinine erişim"),
    ("blazeai_secrets", "Gizli anahtar kasasına erişim"),
    (".blaze-signing", "İmzalama anahtarlarına erişim"),
];

/// Evaluates a command proposed by the AI. The AI never executes anything on its own:
/// the best possible outcome is `RequiresUserApproval`.
pub fn evaluate_ai_command(permission_level: u8, command: &str) -> AiCommandDecision {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return AiCommandDecision::Denied {
            reason: "Boş komut".into(),
        };
    }
    if permission_level < 3 {
        return AiCommandDecision::Denied {
            reason: format!(
                "Seviye {permission_level} terminal komutu çalıştırma yetkisi vermez (en az Seviye 3 gerekir)"
            ),
        };
    }
    if trimmed.contains('\n') || trimmed.contains('\r') || trimmed.contains('\0') {
        return AiCommandDecision::Denied {
            reason: "Çok satırlı veya kontrol karakteri içeren komutlar kabul edilmez".into(),
        };
    }
    let lowered = trimmed.to_lowercase();
    for (pattern, reason) in DENY_PATTERNS {
        if lowered.contains(pattern) {
            return AiCommandDecision::Denied {
                reason: (*reason).to_string(),
            };
        }
    }
    AiCommandDecision::RequiresUserApproval {
        command: trimmed.to_string(),
    }
}
