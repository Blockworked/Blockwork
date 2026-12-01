use super::*;
use serde_json::{Value as Json, json};

fn command(definition_id: &str) -> Instruction {
    Instruction::new(InstructionKind::CallBlock {
        block_id: definition_id.into(),
        args: vec![],
        branches: vec![],
    })
}

fn define(mac: &mut Macro, id: &str, body: Instruction) {
    mac.graph.block_defs.push(BlockDef {
        id: id.into(),
        pieces: vec![BlockPiece::Label {
            id: format!("{id}-label"),
            text: id.into(),
        }],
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
fn reopened_manual_run_traces_nested_throws_only_when_requested() {
    let _log = crate::run_log::TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let outer = command("outer");
    let other_outer = command("outer");
    let inner = command("inner");
    let failure = Instruction::new(InstructionKind::ThrowError(Value::Var {
        name: "detail".into(),
    }));
    let outer_ids = [outer.id.clone(), other_outer.id.clone()];
    let inner_id = inner.id.clone();
    let failure_id = failure.id.clone();
    let mut mac = Macro::new(
        "Trace nested calls".into(),
        String::new(),
        vec![
            outer,
            Instruction::new(InstructionKind::SetVariable(
                "after".into(),
                Value::number(1.0),
            )),
        ],
    );
    mac.graph.strands.push(Strand::with_instructions(
        0,
        0,
        vec![Instruction::new(InstructionKind::WhenRan), other_outer],
    ));
    define(&mut mac, "outer", inner);
    define(&mut mac, "inner", failure);

    let path = std::env::temp_dir().join(format!("bw-opt-in-trace-{}.json", uuid::Uuid::new_v4()));
    crate::config::write_macro_file(&path, &mac).unwrap();
    let reopened = crate::config::read_macro_file(&path).unwrap();
    std::fs::remove_file(path).unwrap();

    let fake_secret = "fake-opt-in-run-trace-secret";
    let secret_name = "opt-in-run-trace-fixture";
    crate::secrets::set(secret_name, fake_secret).unwrap();
    let traced_vars = reopened.variable_store();
    let ordinary_vars = reopened.variable_store();
    for vars in [&traced_vars, &ordinary_vars] {
        vars.lock()
            .unwrap()
            .insert("detail".into(), Evaluated::Text(fake_secret.into()));
    }
    let rows = std::thread::scope(|scope| {
        let ordinary = reopened.clone();
        let ordinary_options = RunOptions::new(noop_emulator(), Arc::clone(&ordinary_vars));
        scope.spawn(move || ordinary.run_with(ordinary_options));
        run_with_trace(
            reopened,
            RunOptions::new(noop_emulator(), Arc::clone(&traced_vars)),
        )
    });
    crate::secrets::delete(secret_name).unwrap();

    for vars in [&traced_vars, &ordinary_vars] {
        assert!(!vars.lock().unwrap().contains_key("after"));
    }
    assert!(rows.iter().all(|row| !row.contains(fake_secret)));
    let rows: Vec<Json> = rows
        .iter()
        .map(|row| serde_json::from_str(row).unwrap())
        .collect();
    assert_eq!(
        rows.first(),
        Some(&json!({
            "event": "started",
            "document_id": mac.id,
            "callers": [],
            "values": {}
        }))
    );
    let errors: Vec<_> = rows.iter().filter(|row| row["event"] == "error").collect();
    // The two ordinary strands execute but contribute no events to this run.
    assert_eq!(errors.len(), 2);
    assert_ne!(errors[0]["at"]["strand"], errors[1]["at"]["strand"]);
    for outer_id in outer_ids {
        let error = errors
            .iter()
            .find(|row| row["callers"][0]["block_id"] == outer_id)
            .unwrap();
        assert_eq!(error["at"]["document_id"], mac.id);
        assert_eq!(error["block_id"], failure_id);
        assert_eq!(error["message"], "Throw error (redacted)");
        assert_eq!(
            error["callers"],
            json!([
                {"document_id": mac.id, "block_id": outer_id},
                {"document_id": mac.id, "block_id": inner_id}
            ])
        );
        assert_eq!(error["values"], json!({}));
        let strand_rows: Vec<_> = rows.iter().filter(|row| row["at"] == error["at"]).collect();
        assert_eq!(
            strand_rows
                .iter()
                .map(|row| &row["event"])
                .collect::<Vec<_>>(),
            vec!["active", "active", "active", "error", "ended"]
        );
        assert_eq!(strand_rows[2]["callers"], error["callers"]);
        assert_eq!(strand_rows[4]["callers"], json!([]));
    }

    let log = crate::run_log::snapshot();
    assert_eq!(
        log.iter()
            .filter(|entry| entry.macro_id == mac.id
                && entry.block_id == failure_id
                && entry.message == crate::secrets::MASK)
            .count(),
        4
    );
}

#[test]
fn traced_manual_run_retains_recent_rows_within_limits() {
    let mut instructions: Vec<_> = (0..520)
        .map(|_| {
            Instruction::new(InstructionKind::SetVariable(
                "count".into(),
                Value::number(1.0),
            ))
        })
        .collect();
    let first_id = instructions[0].id.clone();
    let last_id = instructions.last().unwrap().id.clone();
    let mut oversized = instructions[0].clone();
    oversized.id = "x".repeat(8192);
    instructions.push(oversized);
    let mac = Macro::new("Bounded trace".into(), String::new(), instructions);
    let vars = mac.variable_store();
    let rows = run_with_trace(mac, RunOptions::new(noop_emulator(), Arc::clone(&vars)));
    assert_eq!(rows.len(), 512);
    assert!(rows.iter().all(|row| row.len() <= 8192));
    assert!(rows.iter().all(|row| !row.contains(&first_id)));
    assert!(rows[rows.len() - 2].contains(&last_id));
    assert!(rows.last().unwrap().contains("\"event\":\"ended\""));
    assert!(vars.lock().unwrap().contains_key("count"));
}
