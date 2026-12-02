//! Produce an offscreen Activity fixture using a saved macro and its native runner.

#[cfg(blockwork_run_trace)]
fn main() {
    preview::run();
}

#[cfg(not(blockwork_run_trace))]
fn main() {
    eprintln!("Use the local Blockstitch trace API and --cfg blockwork_run_trace.");
    std::process::exit(2);
}

#[cfg(blockwork_run_trace)]
mod preview {
    use blockstitch_core::diagnostics::{BlockEvent, CallSite};
    use blockwork_core::config::{read_macro_file, write_macro_file};
    use blockwork_core::input::value::{Evaluated, Value};
    use blockwork_core::macros::backend::UnavailableBackend;
    use blockwork_core::macros::runner::{RunOptions, run_with_trace};
    use blockwork_core::macros::{
        BlockDef, BlockPiece, BlockShape, Instruction, InstructionKind, Macro, Run, Strand,
        default_block_color,
    };
    use blockwork_model::frontend::macro_to_dto;
    use serde::Deserialize;
    use serde_json::json;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    #[derive(Deserialize)]
    struct TraceRow {
        #[serde(flatten)]
        event: BlockEvent,
        callers: Vec<CallSite>,
    }

    pub fn run() {
        let path = PathBuf::from(
            std::env::args_os()
                .nth(1)
                .expect("saved macro fixture path"),
        );
        let outer = command("Validate order");
        let inner = command("Check address");
        let failure = Instruction::new(InstructionKind::ThrowError(Value::Var {
            name: "detail".into(),
        }));
        let caller_ids = [outer.id.clone(), inner.id.clone()];
        let failure_id = failure.id.clone();

        let mut mac = Macro::new("Order validation".into(), String::new(), vec![outer]);
        define(&mut mac, "Validate order", inner, 1000);
        define(&mut mac, "Check address", failure, 2000);
        write_macro_file(&path, &mac).unwrap();
        let reopened = read_macro_file(&path).unwrap();
        assert_eq!(reopened.graph, mac.graph);

        let macro_id = reopened.id.clone();
        let document = macro_to_dto(&reopened);
        let vars = reopened.variable_store();
        let detail = "fake private address from the runner fixture";
        vars.lock()
            .unwrap()
            .insert("detail".into(), Evaluated::Text(detail.into()));
        let options = RunOptions::new(Arc::new(Mutex::new(UnavailableBackend::new())), vars);
        let trace = run_with_trace(reopened, options);

        // The view gets authored ids only, without messages or inspector values.
        let failures: Vec<_> = trace
            .iter()
            .map(|row| serde_json::from_str::<TraceRow>(row).unwrap())
            .filter_map(|row| {
                let BlockEvent::Error { at, block_id, .. } = row.event else {
                    return None;
                };
                assert_eq!(at.document_id, macro_id);
                let callers: Vec<_> = row
                    .callers
                    .into_iter()
                    .map(|caller| {
                        assert_eq!(caller.document_id, macro_id);
                        caller.block_id
                    })
                    .collect();
                Some(json!({ "callers": callers, "blockId": block_id }))
            })
            .collect();
        assert_eq!(
            failures,
            [json!({ "callers": caller_ids, "blockId": failure_id })]
        );
        let fixture = json!({
            "state": {
                "current_macro": document,
                "recording_phase": {"phase": "Idle"},
                "key_capture": null,
                "can_undo": false,
                "can_redo": false,
                "absolute_mouse_position_available": true,
                "record_mouse_movement": false,
                "record_mouse_relative": false
            },
            "trace": { "documentId": macro_id, "failures": failures },
            "callerIds": caller_ids,
            "failureId": failure_id
        })
        .to_string();
        assert!(!fixture.contains(detail));
        println!("{fixture}");
    }

    fn command(name: &str) -> Instruction {
        Instruction::new(InstructionKind::CallBlock {
            block_id: name.into(),
            args: vec![],
            branches: vec![],
        })
    }

    fn define(mac: &mut Macro, name: &str, body: Instruction, x: i32) {
        mac.graph.block_defs.push(BlockDef {
            id: name.into(),
            pieces: vec![BlockPiece::Label {
                id: format!("{name}-label"),
                text: name.into(),
            }],
            shape: BlockShape::Normal,
            color: default_block_color(),
            icon: String::new(),
            identifier: String::new(),
            description: String::new(),
        });
        mac.graph.strands.push(Strand::with_instructions(
            x,
            0,
            vec![
                Instruction::new(InstructionKind::BlockHeader(name.into())),
                body,
            ],
        ));
    }
}
