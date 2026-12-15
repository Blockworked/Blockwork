use super::*;
use crate::dialogs;

// Same paths as the Qt Input07 fixture. The canvas carries the label, not the frame JSON.
pub(super) fn fixture() -> (Value, InstructionAt) {
    let paths = json!({"version":1,"frames":[
        {"at_ms":0, "contacts":[{"id":0,"x":200000,"y":300000}]},
        {"at_ms":100, "contacts":[{"id":0,"x":700000,"y":300000}]},
        {"at_ms":101, "contacts":[]}
    ]});
    let block = json!({"type":"TouchSequence","id":"touch","normalized":true,"monitor":0,
        "sequence":{"kind":"Text","value":paths.to_string()}});
    let record = json!({"id":"macro","strands":[{"id":"s","instructions":[block]}]});
    let at = InstructionAt {
        strand: "s".into(),
        path: vec![Step {
            index: 0,
            slot: None,
        }],
        instruction: json!({"id":"touch","sequence":{"kind":"Text","value":"Edit paths"}}),
    };
    (record, at)
}

fn reply(key: &str, error: Option<&str>) -> Reply {
    Reply {
        key: key.into(),
        data: None,
        error: error.map(String::from),
    }
}

#[test]
fn multiple_contacts_validate_then_write_a_single_edit() {
    let (mut record, at) = fixture();
    let mut paths = Editor::open(&record, &at, "").unwrap();
    paths.action("add");
    paths.change("x:1", "60");
    paths.action("append");
    let frames = &paths.sequence.frames;
    assert_eq!(frames.len(), 4);
    assert_eq!(frames[0].contacts[1].x, 600_000);
    assert_eq!(frames[0].contacts[1].y, 500_000);
    assert_eq!(frames[2].contacts, frames[1].contacts);
    assert_eq!(frames[2].at_ms, 200);
    assert_eq!(frames[3].at_ms, 201);
    assert!(frames[3].contacts.is_empty());
    let sequence = paths.serialize().unwrap();
    paths.pending = Some(Pending::Validate("validate".into(), sequence.clone()));
    let kind = Kind::TouchPaths(Rc::new(paths.clone()));
    assert!(dialogs::busy(&kind));
    assert!(!dialogs::button_enabled(&kind, 0, ""));
    assert!(!dialogs::closes(&kind, 1, ""));
    paths.action("append");
    paths.change("x:0", "12");
    assert_eq!(paths.serialize().unwrap(), sequence);
    assert_eq!(paths.reply(&reply("old", None), &record, false, ""), None);
    assert!(paths.busy());
    record["strands"][0]["instructions"][0]["monitor"] = json!(2);
    let mut expected = record["strands"][0]["instructions"][0].clone();
    expected["sequence"]["value"] = json!(sequence);
    assert_eq!(
        paths.reply(&reply("validate", None), &record, false, ""),
        Some(Outcome::Edit(
            json!({"strandId":"s","path":[{"index":0}],"instruction":expected})
        ))
    );
    assert_eq!(
        paths.reply(&reply("validate", None), &record, false, ""),
        None
    );
    paths.pending = Some(Pending::Write("write".into()));
    assert_eq!(
        paths.reply(&reply("write", None), &record, false, ""),
        Some(Outcome::Close)
    );
}

#[test]
fn cancellation_and_stale_targets_preserve_saved_paths() {
    let (record, at) = fixture();
    let mut paths = Editor::open(&record, &at, "").unwrap();
    paths.change("x:0", "55");
    let kind = Kind::TouchPaths(Rc::new(paths.clone()));
    assert!(dialogs::closes(&kind, 1, ""));
    assert!(!dialogs::closes(&kind, 0, ""));
    assert!(dialogs::dismissed(&kind, Some(1)).is_none());
    assert_eq!(
        Editor::open(&record, &at, "").unwrap().sequence.frames[0].contacts[0].x,
        200_000
    );

    for (field, value) in [
        ("/id", json!("other")),
        ("/strands/0/id", json!("different")),
        ("/strands/0/instructions/0/id", json!("replacement")),
        ("/strands/0/instructions/0/normalized", json!(false)),
        (
            "/strands/0/instructions/0/sequence/value",
            json!("other paths"),
        ),
    ] {
        let mut changed = record.clone();
        *changed.pointer_mut(field).unwrap() = value;
        paths.pending = Some(Pending::Validate(
            "check".into(),
            paths.serialize().unwrap(),
        ));
        assert_eq!(
            paths.reply(&reply("check", None), &changed, false, ""),
            Some(Outcome::Retry)
        );
        assert!(paths.error.is_some());
        assert!(!paths.busy());
    }
    assert!(
        paths
            .edit(&record, true, &paths.serialize().unwrap(), "")
            .is_err()
    );
}

#[test]
fn daemon_failures_allow_retry_without_losing_drafts() {
    let (record, at) = fixture();
    let mut paths = Editor::open(&record, &at, "").unwrap();
    paths.change("x:0", "0.1234");
    let sequence = paths.serialize().unwrap();
    for pending in [
        Pending::Validate("send".into(), sequence),
        Pending::Write("send".into()),
    ] {
        paths.pending = Some(pending);
        assert_eq!(
            paths.reply(&reply("send", Some("failed")), &record, false, ""),
            Some(Outcome::Retry)
        );
        assert_eq!(paths.error.as_deref(), Some("failed"));
        assert!(!paths.busy());
        assert_eq!(paths.drafts["x:0"], "0.1234");
        assert_eq!(paths.sequence.frames[0].contacts[0].x, 1234);
    }
}

#[test]
fn invalid_drafts_block_apply_and_selection_until_corrected() {
    let (record, at) = fixture();
    let mut paths = Editor::open(&record, &at, "").unwrap();
    for text in ["", "  ", "not a number", "NaN", "inf", "3e6"] {
        paths.change("x:0", text);
        assert!(!paths.valid());
        let kind = Kind::TouchPaths(Rc::new(paths.clone()));
        assert!(!dialogs::button_enabled(&kind, 0, ""));
        assert!(dialogs::button_enabled(&kind, 1, ""));
        paths.action("add");
        paths.select(1);
        assert_eq!(paths.selected, 0);
        assert_eq!(paths.sequence.frames[0].contacts.len(), 1);
        assert_eq!(paths.sequence.frames[0].contacts[0].x, 200_000);
    }
    paths.change("x:0", "50");
    paths.select(1);
    for time in ["0.5", "-1", "600001"] {
        paths.change("time", time);
        assert!(!paths.valid());
    }
    paths.change("time", "101");
    assert!(paths.serialize().is_err());
    paths.change("time", "90");
    assert!(paths.valid());
    assert!(paths.serialize().is_ok());
}

#[test]
fn absolute_contacts_reuse_ids_and_keep_first_and_release_frames_valid() {
    let (mut record, at) = fixture();
    record["strands"][0]["instructions"][0]["normalized"] = json!(false);
    let mut paths = Editor::open(&record, &at, "").unwrap();
    paths.action("remove:0");
    assert_eq!(paths.sequence.frames[0].contacts.len(), 1);
    for _ in 0..MAX_CONTACTS {
        paths.action("add");
    }
    paths.action("remove:2");
    paths.action("add");
    let contacts = &paths.sequence.frames[0].contacts;
    assert_eq!(contacts.len(), MAX_CONTACTS);
    assert_eq!(
        contacts.last(),
        Some(&TouchContact {
            id: 2,
            x: 500,
            y: 500
        })
    );
    paths.change("x:2", "-10.5");
    assert_eq!(paths.sequence.frames[0].contacts.last().unwrap().x, -10);
    paths.action("delete");
    assert_eq!(paths.sequence.frames[0].at_ms, 0);
    paths.action("delete");
    paths.select(1);
    paths.action("add");
    paths.action("delete");
    assert_eq!(paths.sequence.frames.len(), 2);
    assert!(paths.sequence.frames[1].contacts.is_empty());
    assert!(paths.serialize().is_ok());
}

#[test]
fn reject_computed_and_malformed_paths_without_mutation() {
    let (mut record, at) = fixture();
    for source in [
        json!({"kind":"Variable","value":"v"}),
        json!({"kind":"Text","value":"bad"}),
        json!({"kind":"Text","value":r#"{"version":1,"frames":[]}"#}),
    ] {
        record["strands"][0]["instructions"][0]["sequence"] = source.clone();
        assert!(Editor::open(&record, &at, "").is_err());
        assert_eq!(record["strands"][0]["instructions"][0]["sequence"], source);
    }
}
