//! Qualify a portable relay dock check with native packs and bundles.

use super::super::{Result, STARTUP, TICK, draw_image, macro_fixture, verify_pixel_format};
use super::TITLE;
use super::graphics::{HEIGHT, Sign, SignDetector, View, WIDTH};
use super::workflow::observe_sign;
use blockwork_core::block_packs::{self, BlockPack, PackInfo, VariableInterface, VariableRole};
use blockwork_core::config::{self, MacroFiles, persistence};
use blockwork_core::detect::{Detection, Detector};
use blockwork_core::input::value::{Evaluated, Op, Value};
use blockwork_core::macros::{
    BlockPiece, BlockShape, Instruction, InstructionKind as K, Macro, Run, VariableDef,
    backend::UnavailableBackend, runner::RunOptions,
};
use blockwork_core::screen::{self, FrameSource, Image, Shot};
use blockwork_core::{capabilities, permissions, run_log};
use serde_json::{Value as Json, json};
use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Instant;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt, CreateGCAux, CreateWindowAux, MapState, PropMode, WindowClass,
};
use x11rb::wrapper::ConnectionExt as _;

const PACK: &str = "relay-dock-check";
const ENDPOINT: &str = "detector URL";
const CONFIDENCE: &str = "minimum confidence";
const OBSERVATION: &str = "dock observation";
const BUNDLE: &str = "Relay dock check";
const CONFIGURE_DETECTOR: &str = "Set the local detector URL in the relay pack settings";

struct DockFrame {
    image: Image,
    reads: AtomicUsize,
}

impl FrameSource for DockFrame {
    fn shot(&self) -> std::result::Result<Shot, String> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        Ok(Shot {
            image: self.image.clone(),
            origin: (0.0, 0.0),
            scale: 1.0,
            captured: Instant::now(),
        })
    }

    fn focused(&self) -> std::result::Result<bool, String> {
        Ok(true)
    }
}

struct DockDetector(Arc<AtomicUsize>);

impl Detector for DockDetector {
    fn detect(&self, image: &Image) -> std::result::Result<Vec<Detection>, String> {
        self.0.fetch_add(1, Ordering::Relaxed);
        SignDetector.detect(image)
    }
}

fn relay_image(route: Sign) -> Image {
    View {
        travel: 18.0,
        elevation: 0.0,
        junction: 9.0,
        dock: 18.0,
        upper: 30.0,
        hazard: None,
        route,
        decoy: false,
        closed: false,
    }
    .image()
}

pub(in super::super) fn serve_window() -> Result<()> {
    let requests = Arc::new(AtomicUsize::new(0));
    macro_fixture::with_detector(DockDetector(requests.clone()), |endpoint| {
        let (connection, screen) = x11rb::connect(None)?;
        verify_pixel_format(&connection, screen)?;
        let root = &connection.setup().roots[screen];
        let window = connection.generate_id()?;
        connection
            .create_window(
                root.root_depth,
                window,
                root.root,
                0,
                0,
                WIDTH,
                HEIGHT,
                0,
                WindowClass::INPUT_OUTPUT,
                root.root_visual,
                &CreateWindowAux::new().background_pixel(root.black_pixel),
            )?
            .check()?;
        connection
            .change_property8(
                PropMode::REPLACE,
                window,
                AtomEnum::WM_NAME,
                AtomEnum::STRING,
                TITLE.as_bytes(),
            )?
            .check()?;
        let gc = connection.generate_id()?;
        connection
            .create_gc(gc, window, &CreateGCAux::new())?
            .check()?;
        connection.map_window(window)?.check()?;
        let deadline = Instant::now() + STARTUP;
        while connection.get_window_attributes(window)?.reply()?.map_state != MapState::VIEWABLE {
            if Instant::now() >= deadline {
                return Err("The dock fixture window did not map".into());
            }
            std::thread::sleep(TICK);
        }
        draw_image(
            &connection,
            window,
            gc,
            root.root_depth,
            relay_image(Sign::Rail),
        )?;
        println!("{}", json!({"detector": endpoint, "window": window}));
        std::io::stdout().flush()?;
        for command in std::io::stdin().lock().lines() {
            let command = command?;
            match command.as_str() {
                "docked" | "clear" => {
                    let sign = if command == "docked" {
                        Sign::Docked
                    } else {
                        Sign::Rail
                    };
                    draw_image(&connection, window, gc, root.root_depth, relay_image(sign))?;
                }
                "requests" => (),
                "quit" => break,
                _ => return Err(format!("Unknown renderer command {command}").into()),
            }
            println!(
                "{}",
                json!({"command": command, "requests": requests.load(Ordering::Relaxed)})
            );
            std::io::stdout().flush()?;
        }
        Ok(())
    })
}

fn var(name: &str) -> Value {
    Value::Var { name: name.into() }
}

fn field(name: &str) -> Value {
    Value::op(
        Op::from_name("RecordField"),
        vec![Value::text(name), var(OBSERVATION)],
    )
}

fn trace_value(prefix: &str, value: Value) -> K {
    K::Log(Value::op(Op::Join, vec![Value::text(prefix), value]))
}

fn dock_check() -> (Macro, String) {
    let mut mac = Macro::new(BUNDLE.into(), String::new(), vec![]);
    let id = mac.create_block(
        vec![BlockPiece::Label {
            id: "relay-dock-check-label".into(),
            text: "Check relay dock".into(),
        }],
        BlockShape::Normal,
        "#4C97FF".into(),
        0,
        160,
    );
    let body = mac
        .strands
        .iter_mut()
        .find(|strand| strand.block_header_id() == Some(&id))
        .expect("new custom block has a body");
    let count = Value::op(
        Op::from_name("StructuredListLength"),
        vec![field("detections")],
    );
    std::sync::Arc::make_mut(body).instructions.extend(
        [
            K::If {
                condition: Value::op(Op::Eq, vec![var(ENDPOINT), Value::text("")]),
                body: vec![Instruction::new(K::ThrowError(Value::text(
                    CONFIGURE_DETECTOR,
                )))]
                .into(),
            },
            observe_sign(
                var(ENDPOINT),
                Value::text(Sign::Docked.label()),
                var(CONFIDENCE),
                OBSERVATION,
            ),
            trace_value("Relay observation schema ", field("schema")),
            trace_value("Relay observation status ", field("status")),
            trace_value("Relay dock matches ", count),
        ]
        .into_iter()
        .map(Instruction::new),
    );
    mac.variables.extend([
        VariableDef {
            name: ENDPOINT.into(),
            value: Evaluated::Text(String::new()),
        },
        VariableDef {
            name: CONFIDENCE.into(),
            value: Evaluated::Number(50.0),
        },
    ]);
    (mac, id)
}

fn make_pack(author: &Macro, id: &str, version: &str) -> Result<BlockPack> {
    let mut pack = block_packs::pack_from_macro(
        author,
        &[id.into()],
        PackInfo {
            id: PACK.into(),
            name: BUNDLE.into(),
            author: "Blockworked".into(),
            version: version.into(),
            ..Default::default()
        },
    )?;
    pack.variable_roles = [ENDPOINT, CONFIDENCE]
        .into_iter()
        .map(|name| VariableInterface {
            name: name.into(),
            role: VariableRole::Setting,
        })
        .collect();
    Ok(pack)
}

fn install_file(mac: &mut Macro, path: &Path) -> Result<block_packs::MergeReport> {
    let text = std::fs::read_to_string(path)?;
    let pack = block_packs::read_pack(&text)?;
    Ok(block_packs::merge_into(
        mac,
        &pack,
        &block_packs::sha256_hex(text.as_bytes()),
    ))
}

fn pack_files(output: &Path) -> Result<()> {
    let (mut author, id) = dock_check();
    let mut workflow = Macro::new(
        BUNDLE.into(),
        "Check the maintenance relay viewport for a cargo-docked sign.".into(),
        vec![Instruction::new(K::RunWithin {
            duration: Value::number(1000.0),
            body: vec![Instruction::new(K::CallBlock {
                block_id: id.clone(),
                args: vec![],
                branches: vec![],
            })]
            .into(),
        })],
    );
    // A block pack omits the author's runnable entry as well as the target's.
    author.strands.extend(workflow.strands.iter().cloned());
    let first = make_pack(&author, &id, "1.0.0")?;
    let v1 = output.join("relay-dock-v1.blockpack");
    let text = block_packs::write_pack(&first)?;
    let parsed = block_packs::read_pack(&text)?;
    if parsed.content.strands.len() != 1 || parsed.content.block_body(&id).is_none() {
        return Err("Expected only the custom block body in the native pack".into());
    }
    std::fs::write(&v1, text)?;
    if install_file(&mut workflow, &v1)?.added.len() != 1 {
        return Err("The starter workflow failed to install its dock check".into());
    }
    persistence::write_bundle(&output.join("relay-dock.blockwork"), BUNDLE, &[workflow])?;
    author.variables[1].value = Evaluated::Number(60.0);
    let mut second = make_pack(&author, &id, "2.0.0")?;
    let body = second
        .content
        .strands
        .first_mut()
        .ok_or("Missing dock check body")?;
    std::sync::Arc::make_mut(body)
        .instructions
        .push(Instruction::new(K::Log(Value::text("Relay dock check v2"))));
    std::fs::write(
        output.join("relay-dock-v2.blockpack"),
        block_packs::write_pack(&second)?,
    )?;
    Ok(())
}

fn settings(mac: &mut Macro) -> Result<&mut [block_packs::PackVariable]> {
    let pack = mac
        .settings
        .block_packs
        .iter_mut()
        .find(|pack| pack.id == PACK)
        .ok_or("Missing installed relay dock check")?;
    Ok(&mut pack.variables)
}

fn bind(mac: &mut Macro, endpoint: &str) -> Result<()> {
    for setting in settings(mac)? {
        match (setting.role, setting.name.as_str(), &mut setting.value) {
            (VariableRole::Setting, ENDPOINT, Evaluated::Text(value)) if value.is_empty() => {
                *value = endpoint.into();
            }
            (VariableRole::Setting, CONFIDENCE, Evaluated::Number(value)) => *value = 75.0,
            _ => (),
        }
    }
    Ok(())
}

fn run_saved(id: &str) -> Result<Vec<run_log::Entry>> {
    let mac = persistence::read_macro_by_id(id).ok_or("Missing saved workflow")?;
    run_log::clear();
    let options = RunOptions::new(
        Arc::new(Mutex::new(UnavailableBackend::new())),
        mac.variable_store(),
    );
    mac.run_with(options);
    Ok(run_log::snapshot()
        .into_iter()
        .filter(|entry| entry.macro_id == id)
        .collect())
}

fn has(entries: &[run_log::Entry], message: &str) -> bool {
    entries.iter().any(|entry| entry.message == message)
}

fn block_error(entries: &[run_log::Entry], message: &str) -> bool {
    entries.iter().any(|entry| {
        entry.level == run_log::Level::Error
            && !entry.block_id.is_empty()
            && entry.message.contains(message)
    })
}

pub(in super::super) fn run(output: &Path) -> Result<()> {
    let _profile = macro_fixture::empty_profile()?;
    std::fs::create_dir(output)?;
    pack_files(output)?;

    let mut imported = persistence::read_import_file(&output.join("relay-dock.blockwork"))?;
    if !config::get_macros_from_config().is_empty() || imported.macros.len() != 1 {
        return Err("Expected one workflow and an empty install profile".into());
    }
    let mut mac = imported.macros.remove(0);
    let required = capabilities::macro_capabilities(&mac);
    if required.len() != 1 || !required.contains("screen") {
        return Err(format!("Expected only the screen capability, got {required:?}").into());
    }
    // Match the app's fresh-id import and host-owned grants.
    mac.id = uuid::Uuid::new_v4().simple().to_string();
    permissions::restrict(&mac.id, vec![]);

    let source = Arc::new(DockFrame {
        image: relay_image(Sign::Docked),
        reads: AtomicUsize::new(0),
    });
    let requests = Arc::new(AtomicUsize::new(0));
    let previous = screen::set_frame_source(Some(source.clone()));
    let result = (|| -> Result<Json> {
        permissions::set_allowed(&mac.id, "screen", true);
        mac.save()?;
        let unconfigured = run_saved(&mac.id)?;
        if !block_error(&unconfigured, CONFIGURE_DETECTOR) {
            return Err(format!("Expected a missing detector setting: {unconfigured:?}").into());
        }
        permissions::set_allowed(&mac.id, "screen", false);

        let (denied, ready, upgraded) =
            macro_fixture::with_detector(DockDetector(requests.clone()), |endpoint| {
                bind(&mut mac, endpoint)?;
                mac.save()?;
                let denied = run_saved(&mac.id)?;
                if source.reads.load(Ordering::Relaxed) != 0
                    || requests.load(Ordering::Relaxed) != 0
                    || !block_error(&denied, "not allowed to read the screen")
                {
                    return Err(
                        format!("Screen denial did not stop the provider: {denied:?}").into(),
                    );
                }
                permissions::set_allowed(&mac.id, "screen", true);
                let ready = run_saved(&mac.id)?;
                let mut saved =
                    persistence::read_macro_by_id(&mac.id).ok_or("Missing v1 install")?;
                let previous_settings = settings(&mut saved)?.to_vec();
                if !previous_settings.iter().any(|setting| {
                    setting.name == ENDPOINT && setting.value == Evaluated::Text(endpoint.into())
                }) || !previous_settings.iter().any(|setting| {
                    setting.name == CONFIDENCE && setting.value == Evaluated::Number(75.0)
                }) {
                    return Err("The local detector and confidence were not saved".into());
                }
                let report = install_file(&mut saved, &output.join("relay-dock-v2.blockpack"))?;
                if report.updated.len() != 1 || settings(&mut saved)? != previous_settings {
                    return Err("The pack update did not preserve its configured settings".into());
                }
                saved.save()?;
                let reloaded =
                    persistence::read_macro_by_id(&saved.id).ok_or("Missing v2 install")?;
                let installed = reloaded
                    .settings
                    .block_packs
                    .iter()
                    .find(|pack| pack.id == PACK);
                if !installed.is_some_and(|pack| {
                    pack.version == "2.0.0" && pack.variables == previous_settings
                }) || permissions::grants(&saved.id)
                    .is_none_or(|grants| grants.allowed != ["screen"])
                {
                    return Err(
                        "The saved upgrade lost the version, settings or permission grant".into(),
                    );
                }
                let upgraded = run_saved(&mac.id)?;
                Ok((denied, ready, upgraded))
            })?;
        let requests = requests.load(Ordering::Relaxed);
        let ready_ok = |entries: &[run_log::Entry]| {
            has(entries, "Relay observation schema blockwork.observation.v1")
                && has(entries, "Relay observation status ready")
                && has(entries, "Relay dock matches 1")
                && entries
                    .iter()
                    .all(|entry| entry.level != run_log::Level::Error)
        };
        if requests < 2
            || !ready_ok(&ready)
            || !ready_ok(&upgraded)
            || has(&ready, "Relay dock check v2")
            || !has(&upgraded, "Relay dock check v2")
        {
            return Err(format!(
                "Expected a verified dock on both versions: {ready:?} {upgraded:?}"
            )
            .into());
        }

        let unavailable = run_saved(&mac.id)?;
        if !has(&unavailable, "Relay observation status providerError")
            || !has(&unavailable, "Relay dock matches 0")
            || !block_error(&unavailable, "Detector POST failed")
        {
            return Err(format!("Expected a typed provider error: {unavailable:?}").into());
        }
        Ok(json!({
            "required_capability": "screen",
            "provider_requests": requests,
            "provider_requests_on_denial": 0,
            "retained_settings_on_upgrade": true,
            "v1": ready,
            "v2": upgraded,
            "permission_denied": denied,
            "detector_url_unconfigured": unconfigured,
            "provider_unavailable": unavailable
        }))
    })();
    screen::set_frame_source(previous);
    println!("{}", serde_json::to_string_pretty(&result?)?);
    Ok(())
}
