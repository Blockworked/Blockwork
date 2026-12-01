//! Saved-runner proof for Blockstitch's opt-in trace API.

use super::*;
use blockstitch_core::diagnostics::{BlockEvent, BlockTrace, CallSite, RunStrand};
use serde_json::json;
use std::cell::RefCell;
use std::collections::BTreeMap;

type History = Arc<Mutex<BlockTrace>>;

thread_local! {
    static REQUEST: RefCell<Option<(String, History)>> = const { RefCell::new(None) };
    static CAPTURE: RefCell<Option<Capture>> = const { RefCell::new(None) };
}

pub(super) struct Capture {
    history: History,
    at: RunStrand,
    callers: Vec<CallSite>,
}

pub(super) fn capture_for(document_id: &str, strand_id: &str) -> Option<Capture> {
    REQUEST.with_borrow(|request| {
        let (requested_id, history) = request.as_ref()?;
        (requested_id == document_id).then(|| Capture {
            history: Arc::clone(history),
            at: RunStrand::new(document_id, strand_id),
            callers: Vec::new(),
        })
    })
}

pub(super) fn install(capture: Option<Capture>) {
    CAPTURE.replace(capture);
}

pub(super) struct CallGuard;

pub(super) fn enter_call(block_id: &str) -> Option<CallGuard> {
    CAPTURE.with_borrow_mut(|capture| {
        let capture = capture.as_mut()?;
        capture.callers.push(CallSite {
            document_id: capture.at.document_id.clone(),
            block_id: block_id.into(),
        });
        Some(CallGuard)
    })
}

impl Drop for CallGuard {
    fn drop(&mut self) {
        CAPTURE.with_borrow_mut(|capture| capture.as_mut().unwrap().callers.pop());
    }
}

pub(super) fn record_throw(block_id: &str, message: &str, params: &HashMap<String, Evaluated>) {
    CAPTURE.with_borrow(|capture| {
        let Some(capture) = capture else { return };
        let mut values = BTreeMap::new();
        // The fixture supplies this scalar as an authored number literal.
        if let Some(Evaluated::Number(count)) = params.get("count") {
            values.insert("count".into(), Evaluated::Number(*count));
        }
        let message = if crate::secrets::contains_secret(message) {
            "Throw error (redacted)"
        } else {
            "Throw error"
        };
        let event = BlockEvent::Error {
            at: capture.at.clone(),
            block_id: block_id.into(),
            message: message.into(),
        };
        capture
            .history
            .lock()
            .unwrap()
            .record(&event, &capture.callers, &values)
            .unwrap();
    });
}

fn command(target: &str, args: Vec<Value>) -> Instruction {
    Instruction::new(InstructionKind::CallBlock {
        block_id: target.into(),
        args,
        branches: vec![],
    })
}

fn define(mac: &mut Macro, id: &str, inputs: &[&str], body: Instruction) {
    use crate::macros::{BlockDef, BlockPiece, BlockShape, InputValueType, default_block_color};
    mac.graph.block_defs.push(BlockDef {
        id: id.into(),
        pieces: inputs
            .iter()
            .map(|name| BlockPiece::Input {
                component: false,
                id: (*name).into(),
                name: (*name).into(),
                value_type: InputValueType::Any,
                default_value: None,
                multiline: false,
                ui: None,
            })
            .collect(),
        shape: BlockShape::Normal,
        color: default_block_color(),
        icon: String::new(),
        identifier: String::new(),
        description: String::new(),
    });
    mac.graph.strands.push(Strand::with_instructions(
        0,
        0,
        vec![
            Instruction::new(InstructionKind::BlockHeader(id.into())),
            body,
        ],
    ));
}

#[test]
fn nested_throw_trace_keeps_authored_ids_after_reopen() {
    let _log = crate::run_log::TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let outer = command("outer", vec![]);
    let inner = command(
        "inner",
        vec![
            Value::number(14.0),
            Value::Var {
                name: "sample".into(),
            },
        ],
    );
    let failure = Instruction::new(InstructionKind::ThrowError(Value::Param {
        name: "detail".into(),
    }));
    let (outer_id, inner_id, failure_id) = (outer.id.clone(), inner.id.clone(), failure.id.clone());
    let mut mac = Macro::new(
        "Trace proof".into(),
        String::new(),
        vec![
            outer,
            Instruction::new(InstructionKind::SetVariable(
                "after".into(),
                Value::number(1.0),
            )),
        ],
    );
    define(&mut mac, "outer", &[], inner);
    define(&mut mac, "inner", &["count", "detail"], failure);

    let dir = std::env::temp_dir().join(format!("bw-nested-trace-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("trace.json");
    crate::config::write_macro_file(&path, &mac).unwrap();
    let reopened = crate::config::read_macro_file(&path).unwrap();
    std::fs::remove_dir_all(dir).unwrap();

    let secret_name = "nested-trace-fixture-secret";
    let secret_value = "trace-fixture-fake-secret";
    crate::secrets::set(secret_name, secret_value).unwrap();
    let macro_id = mac.id.clone();
    let expected = json!({
        "event": "error",
        "at": { "document_id": macro_id, "strand": mac.graph.strands[0].id },
        "block_id": failure_id,
        "message": "Throw error (redacted)",
        "callers": [
            { "document_id": macro_id, "block_id": outer_id },
            { "document_id": macro_id, "block_id": inner_id }
        ],
        "values": { "count": { "kind": "Number", "value": 14.0 } }
    });
    for document in [mac, reopened] {
        let history = Arc::new(Mutex::new(BlockTrace::new(4, 1024)));
        REQUEST.replace(Some((macro_id.clone(), Arc::clone(&history))));
        let vars = document.variable_store();
        vars.lock()
            .unwrap()
            .insert("sample".into(), Evaluated::Text(secret_value.into()));
        document.run_with(RunOptions::new(
            super::tests::noop_emulator(),
            Arc::clone(&vars),
        ));
        REQUEST.replace(None);

        assert!(!vars.lock().unwrap().contains_key("after"));
        let history = history.lock().unwrap();
        let mut entries = history.entries();
        let entry = entries.next().unwrap();
        assert!(!entry.contains(secret_value));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(entry).unwrap(),
            expected
        );
        assert_eq!(entries.next(), None);
    }

    let log = crate::run_log::snapshot();
    let failures: Vec<_> = log
        .iter()
        .filter(|entry| entry.macro_id == macro_id)
        .collect();
    assert_eq!(failures.len(), 2);
    assert!(
        failures
            .iter()
            .all(|entry| entry.block_id == failure_id && entry.message == crate::secrets::MASK)
    );
    crate::secrets::delete(secret_name).unwrap();
}
