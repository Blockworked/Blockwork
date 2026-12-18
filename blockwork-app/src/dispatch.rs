//! Maps a command name plus its JSON arguments onto the matching function in
//! `commands/`. Arguments are camelCase, as the Qt editor sends them over
//! the daemon socket.

use crate::Backend;
use crate::state::{HotkeyActionDto, PathStep, ValueLocation};
use crate::{commands, detector_trainer, trainer_training};
use blockwork_core::input::value::Value as BlockValue;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::HashMap;

fn arg<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T, String> {
    let value = args.get(name).cloned().unwrap_or(Value::Null);
    serde_json::from_value(value).map_err(|e| format!("invalid argument '{name}': {e}"))
}

fn to_json<T: serde::Serialize>(value: T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|e| e.to_string())
}

/// Runs an AT-SPI or KWin lookup on a blocking thread: their blocking D-Bus
/// calls start a runtime, which panics on an async worker and drops the reply.
async fn blocking<T: serde::Serialize + Send + 'static>(
    lookup: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<Value, String> {
    to_json(
        tokio::task::spawn_blocking(lookup)
            .await
            .map_err(|e| e.to_string())??,
    )
}

/// Said when AT-SPI can't be reached, in place of the raw D-Bus error.
const NO_ACCESSIBILITY_BUS: &str = "Can't reach the accessibility bus: install at-spi2-core and turn on \
     your desktop's accessibility support (on GNOME: gsettings set org.gnome.desktop.interface \
     toolkit-accessibility true), then sign out and back in";

/// An AT-SPI lookup on a blocking thread, a missing accessibility bus told as how to fix it.
async fn native_ui<T: serde::Serialize + Send + 'static>(
    lookup: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<Value, String> {
    blocking(lookup).await.map_err(accessibility_error)
}

fn accessibility_error(error: String) -> String {
    let unowned = ["NameHasNoOwner", "ServiceUnknown"]
        .iter()
        .any(|name| error.contains(name))
        && error.contains("org.a11y");
    if unowned || error.starts_with("AT-SPI accessibility bus unavailable") {
        tracing::warn!("no accessibility bus: {error}");
        NO_ACCESSIBILITY_BUS.into()
    } else {
        error
    }
}

impl Backend {
    /// Runs the command named `cmd` with `args` (a JSON object keyed by
    /// camelCase argument name) and returns its result as JSON.
    pub async fn dispatch(&self, cmd: &str, args: Value) -> Result<Value, String> {
        if blockwork_protocol::AGENT_COMMANDS.contains(&cmd) {
            return commands::agent::dispatch_agent(&self.state, &self.app, cmd, args).await;
        }
        if let Some(result) = commands::edit_command(&self.state, &self.app, cmd, &args).await {
            return result;
        }
        match cmd {
            "set_controller_input_enabled" => commands::set_controller_input_enabled(
                &self.state,
                &self.app,
                arg(&args, "enabled")?,
            )
            .map(|_| Value::Null),
            "set_controller_deadzone" => {
                commands::set_controller_deadzone(&self.state, &self.app, arg(&args, "value")?)
                    .map(|_| Value::Null)
            }
            "set_virtual_gamepad_enabled" => commands::set_virtual_gamepad_enabled(
                &self.state,
                &self.app,
                arg(&args, "enabled")?,
            )
            .map(|_| Value::Null),
            "set_agent_enabled" => {
                commands::set_agent_enabled(&self.state, &self.app, arg(&args, "enabled")?)
                    .map(|_| Value::Null)
            }
            "set_agent_input_allowed" => {
                commands::set_agent_input_allowed(&self.state, &self.app, arg(&args, "enabled")?)
                    .map(|_| Value::Null)
            }
            "set_ui_automation_enabled" => {
                commands::set_ui_automation_enabled(&self.state, &self.app, arg(&args, "enabled")?)
                    .map(|_| Value::Null)
            }
            "list_game_controllers" => to_json(blockwork_core::input::controllers::list()?),
            "native_ui_applications" => {
                native_ui(blockwork_core::accessibility::applications).await
            }
            "native_ui_inspect" => {
                let selector: String = arg(&args, "selector")?;
                let selector = blockwork_core::input::ui::UiSelector::parse(&selector)?;
                native_ui(move || blockwork_core::accessibility::inspect(&selector)).await
            }
            "native_ui_element_at" | "native_ui_pick" | "window_at" | "inspect_at" => {
                let (x, y): (f64, f64) = (arg(&args, "x")?, arg(&args, "y")?);
                let ignore: Option<String> = arg(&args, "ignore")?;
                let ignore = ignore.unwrap_or_default();
                match cmd {
                    "native_ui_element_at" => {
                        native_ui(move || blockwork_core::accessibility::element_at(x, y, &ignore))
                            .await
                    }
                    "native_ui_pick" => {
                        native_ui(move || blockwork_core::accessibility::pick(x, y, &ignore)).await
                    }
                    "inspect_at" => {
                        blocking(move || Ok(blockwork_core::inspect::at(x, y, &ignore, true))).await
                    }
                    _ => blocking(move || blockwork_core::inspect::window_at(x, y, &ignore)).await,
                }
            }
            "inspect_mouse" => {
                let ignore: Option<String> = arg(&args, "ignore")?;
                let color: Option<bool> = arg(&args, "color")?;
                blocking(move || {
                    blockwork_core::inspect::at_mouse(
                        ignore.as_deref().unwrap_or_default(),
                        color.unwrap_or(false),
                    )
                })
                .await
            }
            "validate_touch_paths" => {
                let sequence: String = arg(&args, "sequence")?;
                let paths = blockwork_core::input::touch::TouchSequence::parse(&sequence)?;
                to_json(paths)
            }
            "get_state" => to_json(commands::get_state(&self.state)?),
            "open_detector_trainer" | "close_detector_trainer" => {
                detector_trainer::navigate(&self.state, &self.app, cmd == "open_detector_trainer")?;
                Ok(Value::Null)
            }
            "detector_project" => detector_trainer::project(&self.state),
            "detector_projects" => tokio::task::spawn_blocking(detector_trainer::projects)
                .await
                .map_err(|e| e.to_string())?,
            "detector_open_projects_folder" => {
                tokio::task::spawn_blocking(detector_trainer::open_projects_folder)
                    .await
                    .map_err(|e| e.to_string())??;
                Ok(Value::Null)
            }
            "detector_rename_project" => {
                let path: std::path::PathBuf = arg(&args, "path")?;
                let name: String = arg(&args, "name")?;
                tokio::task::spawn_blocking(move || detector_trainer::rename_project(&path, &name))
                    .await
                    .map_err(|e| e.to_string())??;
                Ok(Value::Null)
            }
            "detector_show_project_folder" => {
                let path: std::path::PathBuf = arg(&args, "path")?;
                tokio::task::spawn_blocking(move || detector_trainer::show_project_folder(&path))
                    .await
                    .map_err(|e| e.to_string())??;
                Ok(Value::Null)
            }
            "detector_delete_project" => {
                let path: std::path::PathBuf = arg(&args, "path")?;
                tokio::task::spawn_blocking(move || detector_trainer::delete_project(&path))
                    .await
                    .map_err(|e| e.to_string())??;
                Ok(Value::Null)
            }
            "detector_close_project" => {
                detector_trainer::close_project(&self.state, &self.app)?;
                Ok(Value::Null)
            }
            "detector_open_project" => {
                let path: Option<std::path::PathBuf> = arg(&args, "path")?;
                let labels = arg(&args, "labels")?;
                let backend = self.clone();
                tokio::task::spawn_blocking(move || {
                    detector_trainer::open_project(
                        &backend.state,
                        &backend.app,
                        path.as_deref(),
                        labels,
                    )
                })
                .await
                .map_err(|e| e.to_string())??;
                Ok(Value::Null)
            }
            "detector_windows" => {
                let state = self.state.clone();
                tokio::task::spawn_blocking(move || detector_trainer::list_windows(&state))
                    .await
                    .map_err(|e| e.to_string())?
            }
            "detector_preview_window" => {
                let window: String = arg(&args, "windowId")?;
                let state = self.state.clone();
                tokio::task::spawn_blocking(move || {
                    detector_trainer::preview_window(&state, &window)
                })
                .await
                .map_err(|e| e.to_string())?
            }
            "detector_set_capture_region" => {
                detector_trainer::set_capture_region(
                    &self.state,
                    &self.app,
                    arg(&args, "region")?,
                )?;
                Ok(Value::Null)
            }
            "detector_arm" => {
                let window: String = arg(&args, "windowId")?;
                let backend = self.clone();
                tokio::task::spawn_blocking(move || {
                    detector_trainer::arm(&backend.state, &backend.app, &window)
                })
                .await
                .map_err(|e| e.to_string())??;
                Ok(Value::Null)
            }
            "detector_disarm" => {
                self.disarm_detector_capture();
                Ok(Value::Null)
            }
            "detector_export_dataset" => {
                let path: Option<std::path::PathBuf> = arg(&args, "path")?;
                let backend = self.clone();
                tokio::task::spawn_blocking(move || {
                    detector_trainer::export_dataset(&backend.state, &backend.app, path)
                })
                .await
                .map_err(|e| e.to_string())?
            }
            "detector_show_dataset_folder" => {
                let backend = self.clone();
                tokio::task::spawn_blocking(move || {
                    detector_trainer::show_dataset_folder(&backend.state)
                })
                .await
                .map_err(|e| e.to_string())??;
                Ok(Value::Null)
            }
            "detector_replay" => {
                let model: String = arg(&args, "model")?;
                let min_score: f64 = arg(&args, "minScore")?;
                let backend = self.clone();
                tokio::task::spawn_blocking(move || {
                    detector_trainer::replay(&backend.state, &backend.app, &model, min_score)
                })
                .await
                .map_err(|e| e.to_string())?
            }
            "detector_install_model" => {
                let name: String = arg(&args, "name")?;
                let state = self.state.clone();
                tokio::task::spawn_blocking(move || detector_trainer::install_model(&state, &name))
                    .await
                    .map_err(|e| e.to_string())?
            }
            "detector_rename_label" => {
                detector_trainer::rename_label(
                    &self.state,
                    &self.app,
                    &arg::<String>(&args, "from")?,
                    &arg::<String>(&args, "to")?,
                )?;
                Ok(Value::Null)
            }
            "detector_training_status" => trainer_training::status(),
            "detector_training_setup" => {
                trainer_training::setup()?;
                Ok(Value::Null)
            }
            "detector_training_cancel" => {
                trainer_training::cancel();
                Ok(Value::Null)
            }
            "detector_training_remove" => Ok(json!(trainer_training::remove()?)),
            "detector_train_model" => {
                let base: String = arg(&args, "base")?;
                let epochs: u32 = arg(&args, "epochs")?;
                let image_size: u32 = arg(&args, "imageSize")?;
                let backend = self.clone();
                tokio::task::spawn_blocking(move || {
                    detector_trainer::train(&backend.state, &backend.app, base, epochs, image_size)
                })
                .await
                .map_err(|e| e.to_string())??;
                Ok(Value::Null)
            }
            "detector_review_sample" => {
                detector_trainer::review_sample(
                    &self.state,
                    &self.app,
                    &arg::<String>(&args, "sampleId")?,
                    arg(&args, "review")?,
                    arg(&args, "boxes")?,
                )?;
                Ok(Value::Null)
            }
            "new_macro" => {
                let mac = blockwork_core::macros::creation::from_args(&args)?;
                to_json(commands::new_macro(
                    &self.state,
                    &self.app,
                    mac,
                    arg(&args, "permissions")?,
                )?)
            }
            "select_macro_by_id" => {
                let id: String = arg(&args, "id")?;
                to_json(commands::select_macro_by_id(&self.state, &self.app, &id)?)
            }
            "duplicate_macro" => {
                let id: String = arg(&args, "id")?;
                to_json(commands::duplicate_macro(&self.state, &self.app, &id)?)
            }
            "set_macro_folder" => {
                let (id, folder): (String, String) = (arg(&args, "id")?, arg(&args, "folder")?);
                to_json(commands::set_macro_folder(
                    &self.state,
                    &self.app,
                    &id,
                    &folder,
                )?)
            }
            "delete_macro" => {
                let id: String = arg(&args, "id")?;
                to_json(commands::delete_macro(&self.state, &self.app, &id)?)
            }
            "toggle_breakpoint" => {
                let block_id: String = arg(&args, "blockId")?;
                to_json(commands::toggle_breakpoint(&self.state, &block_id)?)
            }
            "clear_breakpoints" => to_json(commands::clear_breakpoints(&self.state)?),
            "debug_action" => {
                let action: String = arg(&args, "action")?;
                to_json(commands::debug_action(&self.state, &action)?)
            }
            "set_secret" | "delete_secret" => {
                let name: String = arg(&args, "name")?;
                let value: String = if cmd == "set_secret" {
                    arg(&args, "value")?
                } else {
                    String::new()
                };
                let (state, app, set) = (self.state.clone(), self.app.clone(), cmd == "set_secret");
                to_json(
                    tokio::task::spawn_blocking(move || {
                        if set {
                            commands::set_secret(&state, &app, &name, &value)
                        } else {
                            commands::delete_secret(&state, &app, &name)
                        }
                    })
                    .await
                    .map_err(|e| e.to_string())??,
                )
            }
            "new_macro_from_template" => {
                let template: String = arg(&args, "template")?;
                to_json(commands::new_macro_from_template(
                    &self.state,
                    &self.app,
                    &template,
                )?)
            }
            "remove_macro" => to_json(commands::remove_macro(&self.state, &self.app)?),
            "set_title" => {
                let title: String = arg(&args, "title")?;
                to_json(commands::set_title(&self.state, &self.app, title)?)
            }
            "set_macro_speed_multiplier" => {
                let multiplier: f64 = arg(&args, "multiplier")?;
                to_json(commands::set_macro_speed_multiplier(
                    &self.state,
                    &self.app,
                    multiplier,
                )?)
            }
            "set_macro_always_listen" => {
                let enabled: bool = arg(&args, "enabled")?;
                to_json(commands::set_macro_always_listen(
                    &self.state,
                    &self.app,
                    enabled,
                )?)
            }
            "set_macro_catch_up" => {
                let enabled: bool = arg(&args, "enabled")?;
                to_json(commands::set_macro_catch_up(
                    &self.state,
                    &self.app,
                    enabled,
                )?)
            }
            "set_macro_restricted" => {
                let restricted: bool = arg(&args, "restricted")?;
                to_json(commands::set_macro_restricted(
                    &self.state,
                    &self.app,
                    restricted,
                )?)
            }
            "set_macro_permission" => {
                let (kind, allowed): (String, bool) = (arg(&args, "kind")?, arg(&args, "allowed")?);
                to_json(commands::set_macro_permission(
                    &self.state,
                    &self.app,
                    &kind,
                    allowed,
                )?)
            }
            "bundle_macro_ids" => to_json(commands::bundle_macro_ids(arg(&args, "macroIds")?)),
            "export_bundle" => {
                let ids: Vec<String> = arg(&args, "macroIds")?;
                let (name, path): (String, String) = (arg(&args, "name")?, arg(&args, "path")?);
                to_json(commands::export_bundle(ids, name, path)?)
            }
            "set_webhook" => {
                let (enabled, port): (bool, u16) = (arg(&args, "enabled")?, arg(&args, "port")?);
                to_json(crate::webhook::configure(
                    &self.state,
                    &self.app,
                    enabled,
                    port,
                )?)
            }
            "refresh_block_library" => {
                to_json(crate::block_library::refresh(&self.state, &self.app)?)
            }
            "add_block_library_source" | "remove_block_library_source" => {
                let url: String = arg(&args, "url")?;
                if cmd == "add_block_library_source" {
                    to_json(crate::block_library::add_source(
                        &self.state,
                        &self.app,
                        url,
                    )?)
                } else {
                    to_json(crate::block_library::remove_source(
                        &self.state,
                        &self.app,
                        url,
                    )?)
                }
            }
            "review_block_pack" => {
                let key: String = arg(&args, "key")?;
                to_json(crate::block_library::review(&self.state, &self.app, key)?)
            }
            "review_block_pack_file" => {
                let path: String = arg(&args, "path")?;
                to_json(crate::block_library::review_file(
                    &self.state,
                    &self.app,
                    path,
                )?)
            }
            "remove_block_pack" => {
                let pack_id: String = arg(&args, "packId")?;
                to_json(crate::block_library::remove(
                    &self.state,
                    &self.app,
                    pack_id,
                )?)
            }
            "confirm_block_pack" => to_json(crate::block_library::confirm(&self.state, &self.app)?),
            "cancel_block_pack" => to_json(crate::block_library::cancel(&self.state, &self.app)?),
            "set_pack_setting" => to_json(crate::block_library::set_setting(
                &self.state,
                &self.app,
                arg(&args, "packId")?,
                arg(&args, "name")?,
                arg(&args, "value")?,
            )?),
            "pack_variable_candidates" => {
                let s = self.state.lock().map_err(|e| e.to_string())?;
                let mac = s.current_macro.as_ref().ok_or("No macro selected")?;
                let pack = blockwork_core::block_packs::pack_from_macro(
                    mac,
                    &arg::<Vec<String>>(&args, "blockIds")?,
                    blockwork_core::block_packs::PackInfo {
                        name: "Preview".into(),
                        ..Default::default()
                    },
                )?;
                to_json(
                    pack.content
                        .variables
                        .iter()
                        .map(|v| v.name.clone())
                        .collect::<Vec<_>>(),
                )
            }
            "export_block_pack" => {
                let block_ids: Vec<String> = arg(&args, "blockIds")?;
                let info = blockwork_core::block_packs::PackInfo {
                    id: arg::<Option<String>>(&args, "id")?.unwrap_or_default(),
                    name: arg(&args, "name")?,
                    description: arg::<Option<String>>(&args, "description")?.unwrap_or_default(),
                    author: arg::<Option<String>>(&args, "author")?.unwrap_or_default(),
                    version: arg::<Option<String>>(&args, "version")?.unwrap_or_default(),
                };
                let path: String = arg(&args, "path")?;
                to_json(crate::block_library::export(
                    &self.state,
                    &self.app,
                    block_ids,
                    info,
                    path,
                    arg::<Option<Vec<blockwork_core::block_packs::VariableInterface>>>(
                        &args,
                        "variableRoles",
                    )?
                    .unwrap_or_default(),
                )?)
            }
            "block_library_previews" => to_json(crate::block_library::previews(
                &self.state,
                &self.app,
                arg(&args, "keys")?,
            )),
            "block_library_pack" => to_json(crate::block_library::pack_view(
                &self.state,
                &self.app,
                arg(&args, "key")?,
                arg::<Option<String>>(&args, "sha256")?.unwrap_or_default(),
            )?),
            "community_macros" => {
                let query = arg(&args, "query")?;
                let page = arg(&args, "page")?;
                tokio::task::spawn_blocking(move || crate::community_macros::browse(query, page))
                    .await
                    .map_err(|e| e.to_string())?
            }
            "community_macro_detail" => {
                let slug: String = arg(&args, "slug")?;
                tokio::task::spawn_blocking(move || crate::community_macros::detail(&slug))
                    .await
                    .map_err(|e| e.to_string())?
            }
            "community_macro_version" => {
                let slug: String = arg(&args, "slug")?;
                let version: String = arg(&args, "version")?;
                tokio::task::spawn_blocking(move || {
                    crate::community_macros::version(&slug, &version)
                })
                .await
                .map_err(|e| e.to_string())?
            }
            "community_models" => {
                let query = arg(&args, "query")?;
                let page = arg(&args, "page")?;
                tokio::task::spawn_blocking(move || crate::community_models::browse(query, page))
                    .await
                    .map_err(|e| e.to_string())?
            }
            "community_model_detail" => {
                let slug: String = arg(&args, "slug")?;
                tokio::task::spawn_blocking(move || crate::community_models::detail(&slug))
                    .await
                    .map_err(|e| e.to_string())?
            }
            "community_model_version" => {
                let slug: String = arg(&args, "slug")?;
                let version: String = arg(&args, "version")?;
                tokio::task::spawn_blocking(move || {
                    crate::community_models::version(&slug, &version)
                })
                .await
                .map_err(|e| e.to_string())?
            }
            "community_model_install" => {
                let release = arg(&args, "release")?;
                tokio::task::spawn_blocking(move || crate::community_models::install(release))
                    .await
                    .map_err(|e| e.to_string())?
            }
            "community_macro_review" => {
                let release = arg(&args, "release")?;
                let file = tokio::task::spawn_blocking(move || {
                    crate::community_macros::fetch_import(release)
                })
                .await
                .map_err(|e| e.to_string())??;
                commands::stage_import_file(&self.state, &self.app, file).map(|_| Value::Null)
            }
            "community_pack" => to_json(crate::community::pack_detail(
                &self.state,
                &self.app,
                &arg::<String>(&args, "packId")?,
                arg::<Option<bool>>(&args, "refresh")?.unwrap_or(false),
            )),
            "community_sign_in" => to_json(crate::community::sign_in(&self.state, &self.app)?),
            "community_cancel_sign_in" => {
                to_json(crate::community::cancel_sign_in(&self.state, &self.app)?)
            }
            "community_sign_out" => {
                let (state, app) = (self.state.clone(), self.app.clone());
                to_json(
                    tokio::task::spawn_blocking(move || crate::community::sign_out(&state, &app))
                        .await
                        .map_err(|e| e.to_string())??,
                )
            }
            "community_post_comment" => to_json(crate::community::post_comment(
                &self.state,
                &self.app,
                arg(&args, "packId")?,
                arg(&args, "body")?,
            )?),
            "community_delete_comment" => to_json(crate::community::delete_comment(
                &self.state,
                &self.app,
                arg(&args, "packId")?,
                arg(&args, "id")?,
            )?),
            "community_report" => to_json(crate::community::report(
                &self.state,
                &self.app,
                arg(&args, "packId")?,
                arg::<Option<u64>>(&args, "id")?,
                arg::<Option<String>>(&args, "reason")?.unwrap_or_default(),
            )?),
            "community_my_packs" => to_json(crate::community::my_packs(
                &self.state,
                &self.app,
                arg::<Option<bool>>(&args, "refresh")?.unwrap_or(false),
            )),
            "community_publish_file" => to_json(crate::community::publish_file(
                &self.state,
                &self.app,
                arg(&args, "path")?,
            )?),
            "community_publish" => {
                let block_ids: Vec<String> = arg(&args, "blockIds")?;
                let info = blockwork_core::block_packs::PackInfo {
                    id: arg::<Option<String>>(&args, "id")?.unwrap_or_default(),
                    name: arg(&args, "name")?,
                    description: arg::<Option<String>>(&args, "description")?.unwrap_or_default(),
                    author: String::new(),
                    version: arg::<Option<String>>(&args, "version")?.unwrap_or_default(),
                };
                to_json(crate::community::publish_blocks(
                    &self.state,
                    &self.app,
                    block_ids,
                    info,
                    arg::<Option<Vec<blockwork_core::block_packs::VariableInterface>>>(
                        &args,
                        "variableRoles",
                    )?
                    .unwrap_or_default(),
                )?)
            }
            "set_browser_bridge" => {
                let (enabled, port): (bool, u16) = (arg(&args, "enabled")?, arg(&args, "port")?);
                to_json(crate::browser_bridge::configure(
                    &self.state,
                    &self.app,
                    enabled,
                    port,
                )?)
            }
            "new_browser_key" => to_json(crate::browser_bridge::new_key(&self.state, &self.app)?),
            "browser_key" => to_json(blockwork_core::browser::key()),
            "background_input_status" => to_json(
                tokio::task::spawn_blocking(background_input_status)
                    .await
                    .map_err(|e| e.to_string())?,
            ),
            #[cfg(target_os = "linux")]
            "kwin_plugin_install" => {
                let build = args.get("build").and_then(|v| v.as_bool()).unwrap_or(false);
                to_json(
                    tokio::task::spawn_blocking(move || {
                        blockwork_core::macros::lane::kwin_plugin::install(build)
                    })
                    .await
                    .map_err(|e| e.to_string())??,
                )
            }
            #[cfg(target_os = "linux")]
            "kwin_plugin_remove" => {
                blockwork_core::macros::lane::kwin_plugin::remove()?;
                to_json(true)
            }
            "new_webhook_token" => to_json(crate::webhook::new_token(&self.state, &self.app)?),
            "webhook_token" => to_json(crate::webhook::token()),
            "set_macro_max_run_secs" => {
                let seconds: u32 = arg(&args, "seconds")?;
                to_json(commands::set_macro_max_run_secs(
                    &self.state,
                    &self.app,
                    seconds,
                )?)
            }
            "set_macro_max_loop_iterations" => {
                let iterations: u32 = arg(&args, "iterations")?;
                to_json(commands::set_macro_max_loop_iterations(
                    &self.state,
                    &self.app,
                    iterations,
                )?)
            }
            "set_macro_conditions" => {
                let window: String = arg(&args, "onlyInWindow")?;
                let power = arg(&args, "power")?;
                let (from, until): (String, String) =
                    (arg(&args, "activeFrom")?, arg(&args, "activeUntil")?);
                let days: u8 = arg(&args, "activeDays")?;
                to_json(commands::set_macro_conditions(
                    &self.state,
                    &self.app,
                    window,
                    power,
                    &from,
                    &until,
                    days,
                )?)
            }
            "list_macros" => to_json(crate::macro_runs::list(&self.state)?),
            // For the region picker: where a window is, to make a pick window-relative.
            "window_bounds" => {
                let pattern: String = arg(&args, "pattern")?;
                let by: blockwork_core::window::MatchBy = arg::<String>(&args, "by")?.parse()?;
                to_json(
                    tokio::task::spawn_blocking(move || {
                        blockwork_core::window::bounds(&pattern, by)
                    })
                    .await
                    .map_err(|e| e.to_string())??,
                )
            }
            "screen_grab" => {
                let (x, y): (f64, f64) = (arg(&args, "x")?, arg(&args, "y")?);
                let (width, height): (f64, f64) = (arg(&args, "width")?, arg(&args, "height")?);
                to_json(
                    tokio::task::spawn_blocking(move || {
                        crate::screen_pick::grab(x, y, width, height)
                    })
                    .await
                    .map_err(|e| e.to_string())??,
                )
            }
            // For the USB device picker.
            "list_usb_devices" => to_json(
                tokio::task::spawn_blocking(blockwork_core::system::usb_devices)
                    .await
                    .map_err(|e| e.to_string())??,
            ),
            "list_models" => to_json(blockwork_core::detect::models::catalog()?),
            "download_model" => {
                let id: String = arg(&args, "id")?;
                to_json(
                    tokio::task::spawn_blocking(move || {
                        blockwork_core::detect::models::install(&id)
                    })
                    .await
                    .map_err(|e| e.to_string())??,
                )
            }
            "import_model" => {
                let path: String = arg(&args, "path")?;
                to_json(blockwork_core::detect::models::import(&path)?)
            }
            "image_from_file" => {
                let path: String = arg(&args, "path")?;
                to_json(crate::screen_pick::image_from_file(&path)?)
            }
            "run_macro_named" => {
                let name: String = arg(&args, "name")?;
                to_json(crate::macro_runs::run_named(&self.state, &self.app, &name)?)
            }
            "run_macro_file" => {
                let path: String = arg(&args, "path")?;
                to_json(crate::macro_runs::run_file(&self.state, &self.app, &path)?)
            }
            "macro_running" => {
                let id: String = arg(&args, "id")?;
                to_json(crate::macro_runs::running(&id))
            }
            "stop_macro_named" => {
                let name: String = arg(&args, "name")?;
                to_json(crate::macro_runs::stop_named(&self.state, &name)?)
            }
            "create_global" => {
                let name: String = arg(&args, "name")?;
                to_json(commands::create_global(&self.state, &self.app, &name)?)
            }
            "delete_global" => {
                let name: String = arg(&args, "name")?;
                to_json(commands::delete_global(&self.state, &self.app, &name)?)
            }
            "emergency_stop" => {
                commands::emergency_stop(&self.state, &self.app);
                to_json(())
            }
            "resume_triggers" => to_json(commands::resume_triggers(&self.state, &self.app)?),
            "clear_run_log" => to_json(commands::clear_run_log(&self.state, &self.app)?),
            "save_macro" => to_json(commands::save_macro(&self.state, &self.app)?),
            "export_macro_file_name" => {
                let macro_id: String = arg(&args, "macroId")?;
                to_json(commands::export_macro_file_name(macro_id)?)
            }
            "export_macro" => {
                let macro_id: String = arg(&args, "macroId")?;
                let path: String = arg(&args, "path")?;
                to_json(commands::export_macro(macro_id, path)?)
            }
            "export_runnable" => {
                let macro_id: String = arg(&args, "macroId")?;
                let folder: String = arg(&args, "folder")?;
                to_json(commands::export_runnable(macro_id, folder)?)
            }
            "import_macro" => {
                let path: String = arg(&args, "path")?;
                to_json(commands::import_macro(&self.state, &self.app, path)?)
            }
            "confirm_import_macro" => {
                let keep_settings: HashMap<String, bool> = arg(&args, "keepSettings")?;
                let allow: Vec<String> = args
                    .get("allow")
                    .cloned()
                    .map(serde_json::from_value)
                    .transpose()
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default();
                to_json(
                    commands::confirm_import_macro(&self.state, &self.app, keep_settings, allow)
                        .await?,
                )
            }
            "cancel_import_macro" => {
                to_json(commands::cancel_import_macro(&self.state, &self.app)?)
            }
            "preview_value" => {
                let value: BlockValue = arg(&args, "value")?;
                // Reporters may block (files, windows, the keyring over D-Bus).
                let state = self.state.clone();
                to_json(
                    tokio::task::spawn_blocking(move || commands::preview_value(&state, value))
                        .await
                        .map_err(|e| e.to_string())??,
                )
            }
            "start_key_capture" => {
                let strand_id: String = arg(&args, "strandId")?;
                let path: Vec<PathStep> = arg(&args, "path")?;
                let field: Option<String> = arg(&args, "field")?;
                to_json(commands::start_key_capture(
                    &self.state,
                    &self.app,
                    strand_id,
                    path,
                    field,
                )?)
            }
            "start_value_key_capture" => {
                let location: ValueLocation = arg(&args, "location")?;
                to_json(commands::start_value_key_capture(
                    &self.state,
                    &self.app,
                    location,
                )?)
            }
            "start_standalone_key_capture" => to_json(commands::start_standalone_key_capture(
                &self.state,
                &self.app,
            )?),
            "key_capture_event" => {
                let keys: Vec<(String, String)> = arg(&args, "keys")?;
                to_json(commands::key_capture_event(&self.state, &self.app, keys)?)
            }
            "clear_standalone_key_capture" => to_json(commands::clear_standalone_key_capture(
                &self.state,
                &self.app,
            )?),
            "run_macro" => to_json(commands::run_macro(&self.state, &self.app)?),
            "run_strand" => {
                let strand_id: String = arg(&args, "strandId")?;
                to_json(commands::run_strand(&self.state, &self.app, strand_id)?)
            }
            "start_recording" => to_json(commands::start_recording(&self.state, &self.app)?),
            "stop_recording" => to_json(commands::stop_recording(&self.state, &self.app)?),
            "set_recording_countdown" => {
                let seconds: u8 = arg(&args, "seconds")?;
                to_json(commands::set_recording_countdown(
                    &self.state,
                    &self.app,
                    seconds,
                )?)
            }
            "toggle_record_mouse_relative" => {
                let relative: bool = arg(&args, "relative")?;
                to_json(
                    commands::toggle_record_mouse_relative(&self.state, &self.app, relative)
                        .await?,
                )
            }
            "toggle_record_mouse_movement" => {
                let enabled: bool = arg(&args, "enabled")?;
                to_json(commands::toggle_record_mouse_movement(
                    &self.state,
                    &self.app,
                    enabled,
                )?)
            }
            "set_record_touch" => {
                commands::set_record_touch(&self.state, &self.app, arg(&args, "enabled")?)
                    .map(|_| Value::Null)
            }
            "set_record_controller" => {
                commands::set_record_controller(&self.state, &self.app, arg(&args, "enabled")?)
                    .map(|_| Value::Null)
            }
            "set_review_recordings" => {
                commands::set_review_recordings(&self.state, &self.app, arg(&args, "enabled")?)
                    .map(|_| Value::Null)
            }
            "apply_recording_review" => {
                let options: Option<_> = arg(&args, "options")?;
                to_json(commands::apply_recording_review(
                    &self.state,
                    &self.app,
                    options.unwrap_or_default(),
                )?)
            }
            "discard_recording_review" => {
                commands::discard_recording_review(&self.state, &self.app).map(|_| Value::Null)
            }
            "input_diagnostics" => to_json(crate::diagnostics::input()),
            "install_gnome_extension" => {
                to_json(blockwork_core::window::install_gnome_extension()?)
            }
            "open_settings" => to_json(commands::open_settings(&self.state, &self.app)?),
            "close_settings" => to_json(commands::close_settings(&self.state, &self.app)?),
            "start_combo_capture" => {
                let action: HotkeyActionDto = arg(&args, "action")?;
                to_json(commands::start_combo_capture(
                    &self.state,
                    &self.app,
                    action,
                )?)
            }
            "start_binding_combo_capture" => {
                let index: usize = arg(&args, "index")?;
                to_json(commands::start_binding_combo_capture(
                    &self.state,
                    &self.app,
                    index,
                )?)
            }
            "start_pending_combo_capture" => to_json(commands::start_pending_combo_capture(
                &self.state,
                &self.app,
            )?),
            "combo_capture_event" => {
                let code: String = arg(&args, "code")?;
                let modifiers: u8 = arg(&args, "modifiers")?;
                to_json(commands::combo_capture_event(
                    &self.state,
                    &self.app,
                    code,
                    modifiers,
                )?)
            }
            "cancel_combo_capture" => {
                to_json(commands::cancel_combo_capture(&self.state, &self.app)?)
            }
            "set_pending_macro_idx" => {
                let index: Option<usize> = arg(&args, "index")?;
                to_json(commands::set_pending_macro_idx(
                    &self.state,
                    &self.app,
                    index,
                )?)
            }
            "add_macro_hotkey" => to_json(commands::add_macro_hotkey(&self.state, &self.app)?),
            "remove_hotkey_binding" => {
                let index: usize = arg(&args, "index")?;
                to_json(commands::remove_hotkey_binding(
                    &self.state,
                    &self.app,
                    index,
                )?)
            }
            "clear_named_hotkey" => {
                let action: HotkeyActionDto = arg(&args, "action")?;
                to_json(commands::clear_named_hotkey(
                    &self.state,
                    &self.app,
                    action,
                )?)
            }
            "reset_hotkey_to_default" => {
                let action: HotkeyActionDto = arg(&args, "action")?;
                to_json(commands::reset_hotkey_to_default(
                    &self.state,
                    &self.app,
                    action,
                )?)
            }
            "set_ipc_port_text" => {
                let text: String = arg(&args, "text")?;
                to_json(commands::set_ipc_port_text(&self.state, &self.app, text)?)
            }
            "start_ipc_server" => {
                to_json(commands::start_ipc_server(&self.state, &self.app).await?)
            }
            "stop_ipc_server" => to_json(commands::stop_ipc_server(&self.state, &self.app)?),
            "set_ipc_auto_start" => {
                let enabled: bool = arg(&args, "enabled")?;
                to_json(commands::set_ipc_auto_start(
                    &self.state,
                    &self.app,
                    enabled,
                )?)
            }
            "set_close_to_tray" => {
                let enabled: bool = arg(&args, "enabled")?;
                to_json(commands::set_close_to_tray(
                    &self.state,
                    &self.app,
                    enabled,
                )?)
            }
            "set_language" => {
                let language: String = arg(&args, "language")?;
                to_json(commands::set_language(&self.state, &self.app, language)?)
            }
            "set_color_scheme" => {
                let scheme: String = arg(&args, "scheme")?;
                to_json(commands::set_color_scheme(&self.state, &self.app, scheme)?)
            }
            "set_clock_format" => {
                let format: String = arg(&args, "format")?;
                to_json(commands::set_clock_format(&self.state, &self.app, format)?)
            }
            "set_animation_speed" => {
                let speed: f64 = arg(&args, "speed")?;
                to_json(commands::set_animation_speed(
                    &self.state,
                    &self.app,
                    speed,
                )?)
            }
            "set_palette_layout" => {
                let layout: String = arg(&args, "layout")?;
                to_json(commands::set_palette_layout(
                    &self.state,
                    &self.app,
                    layout,
                )?)
            }
            "set_start_at_startup" => {
                let enabled: bool = arg(&args, "enabled")?;
                to_json(commands::set_start_at_startup(
                    &self.state,
                    &self.app,
                    enabled,
                )?)
            }
            "set_onboarding_done" => {
                let done: bool = arg(&args, "done")?;
                to_json(commands::set_onboarding_done(&self.state, &self.app, done)?)
            }
            "set_update_channel" => to_json(commands::set_update_channel(
                &self.state,
                &self.app,
                arg(&args, "channel")?,
                arg::<Option<bool>>(&args, "confirmed")?.unwrap_or(false),
            )?),
            "check_for_updates" => to_json(commands::check_for_updates(&self.state, &self.app)?),
            "apply_update" => to_json(commands::apply_update(&self.state, &self.app)?),
            "list_installed_apps" => to_json(commands::list_installed_apps().await),
            other => Err(format!("unknown command: {other}")),
        }
    }
}

/// Background input's state for Settings; on Linux, the KWin plugin's too.
fn background_input_status() -> serde_json::Value {
    #[cfg(target_os = "linux")]
    {
        let status = blockwork_core::macros::lane::kwin_plugin::status();
        if status.state != "unsupported" {
            return serde_json::json!({
                "ready": status.ready,
                "detail": status.detail,
                "plugin": status,
            });
        }
    }
    let status = blockwork_core::macros::lane::availability();
    serde_json::json!({
        "ready": status.is_ok(),
        "detail": status.unwrap_or_else(|e| e),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // zbus's blocking calls block on a runtime; on an async worker that panics.
    #[tokio::test(flavor = "multi_thread")]
    async fn lookups_may_block_on_a_runtime() {
        let handle = tokio::runtime::Handle::current();
        let value = blocking(move || Ok::<_, String>(handle.block_on(async { 7 }))).await;
        assert_eq!(value, Ok(json!(7)));
        let failed = blocking(|| Err::<(), _>("no AT-SPI bus".to_string())).await;
        assert_eq!(failed, Err("no AT-SPI bus".into()));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_missing_accessibility_bus_says_how_to_turn_it_on() {
        for raw in [
            "org.freedesktop.DBus.Error.NameHasNoOwner: Could not activate remote peer 'org.a11y.atspi.Registry': unit failed",
            "AT-SPI accessibility bus unavailable: org.freedesktop.DBus.Error.ServiceUnknown: The name org.a11y.Bus was not provided by any .service files",
        ] {
            let failed = native_ui(move || Err::<(), _>(raw.to_string())).await;
            let message = failed.unwrap_err();
            assert_eq!(message, NO_ACCESSIBILITY_BUS);
            let (what, fix) = message.split_once(": ").unwrap();
            assert!(!what.contains("org.") && fix.contains("at-spi2-core"));
        }
        // Other failures, like a closed app's, keep their own words.
        for kept in [
            "Native UI automation is disabled in Settings",
            "org.freedesktop.DBus.Error.UnknownObject: Unknown object '/org/a11y/atspi/accessible/12'",
        ] {
            let failed = native_ui(move || Err::<(), _>(kept.to_string())).await;
            assert_eq!(failed, Err(kept.into()));
        }
    }
}
