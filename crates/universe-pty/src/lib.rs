pub mod ai_policy;
pub mod manager;
#[cfg(unix)]
pub mod procutil;
pub mod shell;

pub use ai_policy::{AiCommandDecision, SessionOwner, evaluate_ai_command};
pub use manager::{
    EmitFn, MAX_SESSIONS, PtyEvent, PtyManager, PtySessionInfo, PtySpawnRequest,
};
pub use shell::{ShellInfo, detect_shells, resolve_shell};
