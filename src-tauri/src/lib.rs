mod ipc;
mod web_preview;

use ipc::StudioAppState;
use web_preview::LocalWebPreviewServer;
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager, RunEvent};
use tracing::{info, warn};
use universe_blazeai::{ActiveStreamRegistry, BlazeEditPlanStore};
use universe_core::{StudioConfig, StudioPaths, init_logging};
use universe_debugger::{DebugManager, DebuggerEvent};
use universe_designer::SyntaxEngine;
use universe_lsp::{LspEvent, LspManager};
use universe_pty::{PtyEvent, PtyManager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_logging("info,universe_core=debug,universe_fs=debug,universe_pty=debug");

    let paths = StudioPaths::resolve().expect("Failed to resolve Universe Motion Studio directories");
    let config = match StudioConfig::load_or_default(&paths.config_file()) {
        Ok(cfg) => cfg,
        Err(err) => {
            warn!(error = %err, "Failed to load studio.toml; falling back to defaults");
            StudioConfig::default()
        }
    };

    info!(
        config_dir = %paths.config_dir.display(),
        blazeai_dir = %paths.blazeai_motion_dir.display(),
        "Starting Universe Motion Studio Tauri 2 backend"
    );

    let state = StudioAppState {
        paths,
        config: Mutex::new(config),
        active_workspace_root: Mutex::new(None),
        watcher: Mutex::new(None),
    };

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .setup(|app| {
            let handle = app.handle().clone();
            let emit = Arc::new(move |event: PtyEvent| {
                let name = match &event {
                    PtyEvent::Output { .. } => "pty://output",
                    PtyEvent::Exit { .. } => "pty://exit",
                };
                if let Err(err) = handle.emit(name, &event) {
                    warn!(error = %err, "failed to emit PTY event");
                }
            });
            app.manage(PtyManager::new(emit));

            let lsp_handle = app.handle().clone();
            let lsp_emit = Arc::new(move |event: LspEvent| {
                let name = match &event {
                    LspEvent::Diagnostics { .. } => "lsp://diagnostics",
                    LspEvent::Status { .. } => "lsp://status",
                    LspEvent::Log { .. } => "lsp://log",
                };
                if let Err(err) = lsp_handle.emit(name, &event) {
                    warn!(error = %err, "failed to emit LSP event");
                }
            });
            app.manage(LspManager::new(lsp_emit));
            app.manage(SyntaxEngine::new());
            app.manage(ActiveStreamRegistry::default());
            app.manage(BlazeEditPlanStore::default());
            app.manage(LocalWebPreviewServer::default());

            let dbg_handle = app.handle().clone();
            let dbg_emit = Arc::new(move |event: DebuggerEvent| {
                if let Err(err) = dbg_handle.emit("debugger://event", &event) {
                    warn!(error = %err, "failed to emit debugger event");
                }
            });
            app.manage(DebugManager::new(dbg_emit));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ipc::studio_health_check,
            ipc::studio_get_config,
            ipc::studio_save_config,
            ipc::studio_pick_folder,
            ipc::studio_pick_file,
            ipc::studio_save_file_as,
            ipc::studio_quit_app,
            ipc::studio_launch_web_preview,
            ipc::studio_sync_preview_buffers,
            ipc::studio_pick_and_import_asset,
            ipc::sdk_probe_environment,
            ipc::project_list_recent,
            ipc::project_create,
            ipc::project_open,
            ipc::fs_read_tree,
            ipc::fs_read_file,
            ipc::fs_write_file,
            ipc::fs_create_entry,
            ipc::fs_rename_entry,
            ipc::fs_delete_entry,
            ipc::fs_search_in_files,
            ipc::fs_replace_in_files,
            ipc::git_status,
            ipc::git_diff,
            ipc::git_create_checkpoint,
            ipc::git_list_checkpoints,
            ipc::git_plan_restore,
            ipc::git_restore_checkpoint,
            ipc::lsp_discover_servers,
            ipc::lsp_start_session,
            ipc::lsp_stop_session,
            ipc::lsp_session_status,
            ipc::lsp_list_sessions,
            ipc::lsp_did_open,
            ipc::lsp_did_change,
            ipc::lsp_did_save,
            ipc::lsp_did_close,
            ipc::lsp_send_request,
            ipc::lsp_discover_rust_analyzer,
            ipc::lsp_discover_cargo_workspace,
            ipc::lsp_ensure_rust_session,
            ipc::lsp_completion,
            ipc::lsp_hover,
            ipc::lsp_definition,
            ipc::lsp_references,
            ipc::lsp_prepare_rename,
            ipc::lsp_rename_plan,
            ipc::lsp_code_actions,
            ipc::lsp_apply_workspace_edit,
            ipc::lsp_discover_typescript_server,
            ipc::lsp_discover_ts_workspace,
            ipc::lsp_ensure_typescript_session,
            ipc::designer_validate_schema,
            ipc::designer_sync_code_to_document,
            ipc::designer_render_web_preview,
            ipc::syntax_parse_document,
            ipc::syntax_enclosing_symbols,
            ipc::syntax_node_at,
            ipc::blaze_motion_discover,
            ipc::blazeai_probe_runtimes,
            ipc::blazeai_stream_chat,
            ipc::blazeai_cancel_stream,
            ipc::blazeai_plan_edit,
            ipc::blazeai_apply_edit,
            ipc::blazeai_discard_edit,
            ipc::designer_render_framework_preview,
            ipc::toolchain_probe,
            ipc::toolchain_run_task,
            ipc::plugins_list,
            ipc::plugins_toggle,
            ipc::plugins_catalog_list,
            ipc::plugins_install_catalog,
            ipc::plugins_uninstall_global,
            ipc::debug_start_session,
            ipc::debug_set_breakpoint,
            ipc::debug_run,
            ipc::debug_continue,
            ipc::debug_step_over,
            ipc::debug_stack_frames,
            ipc::debug_evaluate,
            ipc::debug_stop_session,
            ipc::pty_detect_shells,
            ipc::pty_spawn,
            ipc::pty_write,
            ipc::pty_resize,
            ipc::pty_close,
            ipc::pty_list,
            ipc::ai_terminal_evaluate,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Universe Motion Studio");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            // never leave shells, LSP servers, or debugger sessions behind when the IDE quits
            app_handle.state::<PtyManager>().close_all();
            tauri::async_runtime::block_on(app_handle.state::<LspManager>().shutdown_all());
            tauri::async_runtime::block_on(app_handle.state::<DebugManager>().shutdown_all());
        }
    });
}
