use blockwork_core::input::ui::{UiAction, UiScope, UiSelector};
use blockwork_core::input::value::{Evaluated, Op, Value};
use blockwork_core::macros::{Instruction, InstructionKind as K, Macro, VariableDef};
use std::path::Path;

pub(super) const SOURCE_TITLE: &str = "Export source document";
pub(super) const EXPORT_TITLE: &str = "Export report";
pub(super) const BLOCKER_TITLE: &str = "Export permission notice";
pub(super) const DECOY_TITLE: &str = "Other export document";
pub(super) const SOURCE_FILE: &str = "source-report.txt";
pub(super) const OUTPUT_FILE: &str = "exported-report.txt";
pub(super) const BOUNDARY_RELEASE: &str = "replacement-ready";
pub(super) const BLOCKER_BUDGET_MS: u64 = 1500;
pub(super) const WAIT_MS: u64 = 2000;
const BINDING_LIFETIME_MS: u64 = 1200;

fn instructions<B: FromIterator<Instruction>>(kinds: Vec<K>) -> B {
    kinds.into_iter().map(Instruction::new).collect()
}

fn var(name: &str) -> Value {
    Value::Var { name: name.into() }
}

fn set(name: &str, value: Value) -> K {
    K::SetVariable(name.into(), value)
}

fn mark(message: &str) -> K {
    K::Log(Value::text(message))
}

fn reporter(name: &str, args: Vec<Value>) -> Value {
    Value::op(Op::from_name(name), args)
}

fn equals(a: Value, b: Value) -> Value {
    Value::op(Op::Eq, vec![a, b])
}

fn not(condition: Value) -> Value {
    Value::op(Op::Not, vec![condition])
}

fn when(condition: Value, body: Vec<K>) -> K {
    K::If {
        condition,
        body: instructions(body),
    }
}

fn active_title() -> Value {
    reporter("ActiveWindowTitle", vec![])
}

pub(super) fn selector(window: &str, name: &str) -> UiSelector {
    UiSelector {
        scope: UiScope::Window,
        app: "blockwork-export-target".into(),
        window: window.into(),
        name: name.into(),
        ..UiSelector::default()
    }
}

fn target(window: &str, name: &str) -> Value {
    Value::text(selector(window, name).to_text())
}

fn invoke(selector: Value) -> K {
    K::NativeUiAction {
        selector,
        action: UiAction::Invoke,
        value: Value::text(""),
    }
}

fn wait_until(condition: Value, ms: u64) -> K {
    K::WaitUntil {
        condition,
        timeout: None,
        error_timeout: Some(Value::number(ms as f64)),
    }
}

fn require_window(title: &'static str) -> Vec<K> {
    vec![
        set("observed title", active_title()),
        when(
            not(equals(var("observed title"), Value::text(title))),
            vec![K::ThrowError(Value::op(
                Op::Join,
                vec![
                    Value::text(format!("Expected foreground window '{title}', saw ")),
                    var("observed title"),
                ],
            ))],
        ),
    ]
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CommitRoute {
    Ordinary,
    AfterReplacement,
    ProbeOriginal,
    Guarded,
    GuardedAfterReplacement,
    GuardedExpired,
    RestartDispatch,
}

fn replacement_barrier(case_dir: &Path) -> [K; 2] {
    [
        mark("export_title_checked"),
        wait_until(
            reporter(
                "FileExists",
                vec![Value::text(
                    case_dir
                        .join(BOUNDARY_RELEASE)
                        .to_string_lossy()
                        .into_owned(),
                )],
            ),
            WAIT_MS,
        ),
    ]
}

fn file_value(case_dir: &Path, name: &str) -> Value {
    Value::text(case_dir.join(name).to_string_lossy().into_owned())
}

fn verify_output(case_dir: &Path) -> [K; 6] {
    let output = file_value(case_dir, OUTPUT_FILE);
    [
        set("phase", Value::text("wait output")),
        mark("wait_output"),
        wait_until(reporter("FileExists", vec![output.clone()]), WAIT_MS),
        when(
            not(equals(
                reporter("ReadFile", vec![output]),
                var("source content"),
            )),
            vec![K::ThrowError(Value::text(
                "Export does not match the source",
            ))],
        ),
        mark("file_verified"),
        set("outcome", Value::text("verified")),
    ]
}

pub(super) fn reconciliation(case_dir: &Path) -> Macro {
    let mut body = vec![set(
        "source content",
        reporter("ReadFile", vec![file_value(case_dir, SOURCE_FILE)]),
    )];
    body.extend(verify_output(case_dir));
    saved_workflow("Reconcile desktop export", body)
}

pub(super) fn document(case_dir: &Path, route: CommitRoute) -> Macro {
    let input = file_value(case_dir, SOURCE_FILE);
    let acknowledge = target(BLOCKER_TITLE, "Acknowledge");
    let mut unblock = vec![
        set("phase", Value::text("wait blocker response")),
        mark("blocker_observed"),
        wait_until(
            reporter("NativeUiEnabled", vec![acknowledge.clone()]),
            BLOCKER_BUDGET_MS,
        ),
    ];
    unblock.extend(require_window(BLOCKER_TITLE));
    unblock.extend([
        mark("request_acknowledge"),
        invoke(acknowledge),
        wait_until(equals(active_title(), Value::text(EXPORT_TITLE)), WAIT_MS),
        mark("blocker_cleared"),
    ]);

    let mut body = require_window(SOURCE_TITLE);
    body.extend([
        set("source content", reporter("ReadFile", vec![input])),
        set("phase", Value::text("open export")),
        mark("request_open"),
        invoke(target(SOURCE_TITLE, "Open export")),
        set("phase", Value::text("wait export window")),
        wait_until(
            not(equals(active_title(), Value::text(SOURCE_TITLE))),
            WAIT_MS,
        ),
        when(equals(active_title(), Value::text(BLOCKER_TITLE)), unblock),
        set("phase", Value::text("confirm export window")),
    ]);
    body.extend(require_window(EXPORT_TITLE));
    if matches!(
        route,
        CommitRoute::AfterReplacement | CommitRoute::ProbeOriginal
    ) {
        body.extend(replacement_barrier(case_dir));
    }
    if route == CommitRoute::ProbeOriginal {
        body.push(set("outcome", Value::text("probe complete")));
    } else {
        body.push(set("phase", Value::text("commit export")));
        let commit = target(EXPORT_TITLE, "Commit export");
        match route {
            CommitRoute::Guarded
            | CommitRoute::GuardedAfterReplacement
            | CommitRoute::GuardedExpired
            | CommitRoute::RestartDispatch => {
                let mut prepare = Vec::new();
                if route == CommitRoute::GuardedAfterReplacement {
                    prepare.extend(replacement_barrier(case_dir));
                }
                if route == CommitRoute::GuardedExpired {
                    prepare.push(K::Wait(Value::number((BINDING_LIFETIME_MS + 50) as f64)));
                }
                prepare.push(mark("request_commit"));
                body.push(K::InvokeBoundNativeButton {
                    selector: commit,
                    duration: Value::number(BINDING_LIFETIME_MS as f64),
                    body: instructions(prepare),
                });
            }
            _ => body.extend([mark("request_commit"), invoke(commit)]),
        }
        if route == CommitRoute::RestartDispatch {
            body.extend([
                mark("before_export_checkpoint"),
                wait_until(
                    reporter(
                        "FileExists",
                        vec![file_value(case_dir, "checkpoint-release")],
                    ),
                    WAIT_MS,
                ),
            ]);
        }
        body.extend(verify_output(case_dir));
    }
    saved_workflow("Desktop export benchmark", body)
}

fn saved_workflow(name: &str, body: Vec<K>) -> Macro {
    let mut macro_document = Macro::new(
        name.into(),
        "Run the fixture export workflow or verify its resulting file.".into(),
        instructions(vec![K::TryCatch {
            body: instructions(body),
            catch_body: instructions(vec![
                set("error", reporter("LastError", vec![])),
                set("outcome", Value::text("rejected")),
            ]),
        }]),
    );
    macro_document.variables = [
        ("phase", "bind source"),
        ("observed title", ""),
        ("source content", ""),
        ("error", ""),
        ("outcome", "running"),
    ]
    .into_iter()
    .map(|(name, value)| VariableDef {
        name: name.into(),
        value: Evaluated::Text(value.into()),
    })
    .collect();
    macro_document
}
