//! What checkpoints, undo and edits on a copy cost on a 3,000-block macro,
//! and how much a full undo history keeps alive (study 089).
//!
//! `cargo test -p blockwork-model --test history_cost` checks that the
//! workload still produces byte-identical macros. Timings and heap:
//! `cargo test --release -p blockwork-model --test history_cost -- --ignored --nocapture`

use blockstitch_core::editor::{History, PathStep, ValueBuffers};
use blockstitch_core::sources::{Seeded, with_sources};
use blockwork_model::editing::{
    Document, Parts, add_instruction, dispatch, edit_instruction, push_undo,
};
use blockwork_model::input::value::Value;
use blockwork_model::macros::{
    Instruction, InstructionKind, Macro, Strand, UNDO_LIMIT, UndoSnapshot, migrate,
};
use serde_json::json;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

// Counts live and peak heap bytes for the whole test binary.
struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            let now = LIVE.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
            PEAK.fetch_max(now, Ordering::Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            if new_size >= layout.size() {
                let grow = new_size - layout.size();
                let now = LIVE.fetch_add(grow, Ordering::Relaxed) + grow;
                PEAK.fetch_max(now, Ordering::Relaxed);
            } else {
                LIVE.fetch_sub(layout.size() - new_size, Ordering::Relaxed);
            }
        }
        p
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

struct Doc {
    mac: Macro,
    history: History<UndoSnapshot>,
    buffers: ValueBuffers,
}

impl Document for Doc {
    fn parts(&mut self) -> Parts<'_> {
        Parts {
            open: Some(&mut self.mac),
            history: &mut self.history,
            buffers: &mut self.buffers,
        }
    }
}

fn wait(ms: usize) -> Instruction {
    Instruction::new(InstructionKind::Wait(Value::number(ms as f64)))
}

/// Wait, then `if { 3 waits, repeat { 4 waits } }`: ten blocks.
fn group(n: usize) -> Vec<Instruction> {
    let repeat = Instruction::new(InstructionKind::Repeat {
        count: Value::number(3.0),
        body: (0..4).map(|i| wait(n + i)).collect(),
    });
    let mut body: Vec<_> = (0..3).map(|i| wait(n + 10 + i)).collect();
    body.push(repeat);
    vec![
        wait(n),
        Instruction::new(InstructionKind::If {
            condition: Value::Bool,
            body,
        }),
    ]
}

/// Twelve strands of 250 blocks, two deep: the study's large macro.
fn build() -> Macro {
    let mut first = Vec::new();
    for g in 0..24 {
        first.extend(group(g));
    }
    first.extend((0..9).map(wait));
    let mut mac = Macro::new("Bench".into(), String::new(), first);
    mac.id = "bench".into();
    for s in 1..12 {
        let mut code = Vec::new();
        for g in 0..25 {
            code.extend(group(s * 100 + g));
        }
        mac.graph
            .strands
            .push(Strand::with_instructions(0, s as i32 * 600, code).into());
    }
    mac
}

fn count_blocks(mac: &Macro) -> usize {
    let mut n = 0;
    for strand in &mac.graph.strands {
        for ins in &strand.instructions {
            ins.walk(&mut |_| n += 1);
        }
    }
    n
}

/// Every Wait block's address.
fn waits(mac: &Macro) -> Vec<(String, Vec<PathStep>)> {
    fn walk(
        out: &mut Vec<(String, Vec<PathStep>)>,
        strand: &str,
        list: &[Instruction],
        at: &[PathStep],
    ) {
        for (i, ins) in list.iter().enumerate() {
            let mut path = at.to_vec();
            if matches!(ins.kind, InstructionKind::Wait(_)) {
                path.push(PathStep::at(i));
                out.push((strand.to_string(), path));
                continue;
            }
            if let Some(body) = ins.body(0) {
                path.push(PathStep::into_body(i, 0));
                walk(out, strand, body, &path);
            }
        }
    }
    let mut out = Vec::new();
    for strand in &mac.graph.strands {
        walk(&mut out, &strand.id, &strand.instructions, &[]);
    }
    out
}

// splitmix64, so the workload is the same on every build.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
}

enum Gesture {
    Type(serde_json::Value),
    Insert(String, Vec<PathStep>, usize),
    Remove(serde_json::Value),
    Replace(String, Vec<PathStep>, usize),
}

/// One seeded gesture, picked outside the timed part.
fn pick(rng: &mut Rng, mac: &Macro) -> Gesture {
    let all = waits(mac);
    let (strand, path) = all[rng.below(all.len())].clone();
    match rng.below(10) {
        0..=4 => {
            let location = json!({
                "kind": "Field",
                "strand_id": strand,
                "index": path,
                "field_id": "WaitDuration",
                "path": [],
            });
            Gesture::Type(json!({ "location": location, "text": rng.below(5000).to_string() }))
        }
        5 | 6 => Gesture::Insert(strand, path, rng.below(5000)),
        7 | 8 => Gesture::Remove(json!({ "strandId": strand, "path": path, "count": 1 })),
        _ => Gesture::Replace(strand, path, rng.below(5000)),
    }
}

/// Runs a gesture the way the canvas sends it.
fn apply(doc: &mut Doc, gesture: Gesture) {
    match gesture {
        Gesture::Type(args) => {
            dispatch(doc, "edit_value_field", &args).unwrap().unwrap();
        }
        Gesture::Insert(strand, path, ms) => {
            add_instruction(doc, &strand, &path, wait(ms), None, None).unwrap();
        }
        Gesture::Remove(args) => {
            dispatch(doc, "remove_instruction", &args).unwrap().unwrap();
        }
        Gesture::Replace(strand, path, ms) => edit_instruction(doc, strand, path, wait(ms)),
    }
}

/// FNV-1a over each step's saved macro: the oracle that sharing changes nothing.
struct Digest(u64);

impl Digest {
    fn add(&mut self, mac: &Macro) {
        let saved = serde_json::to_string(&migrate::to_value(mac).unwrap()).unwrap();
        for b in saved.bytes() {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x100_0000_01b3);
        }
    }
}

#[derive(Default)]
struct Samples {
    gesture: Vec<Duration>,
    undo: Vec<Duration>,
    redo: Vec<Duration>,
    on_copy: Vec<Duration>,
    retained: Vec<usize>,
    edits_retained: Vec<usize>,
}

const GESTURES: usize = 200;
const STEPS: usize = 50;

/// 200 gestures, each checkpointed by the editing layer, then 50 undos, 50
/// redos and 50 edits made on a copy of the graph the way reporter bodies are.
fn run(mut digest: Option<&mut Digest>, samples: &mut Samples) {
    let clock = chrono::NaiveDate::from_ymd_opt(2026, 12, 16)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap();
    with_sources(Seeded::new(89, clock), || {
        blockwork_model::init();
        let mut doc = Doc {
            mac: build(),
            history: History::new(UNDO_LIMIT),
            buffers: ValueBuffers::default(),
        };
        let mut rng = Rng(0x0089);
        let mut step = |doc: &mut Doc, samples: &mut Vec<Duration>, f: &mut dyn FnMut(&mut Doc)| {
            let t = Instant::now();
            f(doc);
            samples.push(t.elapsed());
            if let Some(d) = digest.as_deref_mut() {
                d.add(&doc.mac);
            }
        };
        for _ in 0..GESTURES {
            let mut next = Some(pick(&mut rng, &doc.mac));
            step(&mut doc, &mut samples.gesture, &mut |doc| {
                apply(doc, next.take().unwrap())
            });
        }
        for _ in 0..STEPS {
            step(&mut doc, &mut samples.undo, &mut |doc| {
                dispatch(doc, "undo", &json!({})).unwrap().unwrap();
            });
        }
        for _ in 0..STEPS {
            step(&mut doc, &mut samples.redo, &mut |doc| {
                dispatch(doc, "redo", &json!({})).unwrap().unwrap();
            });
        }
        // The 50 snapshots the edits left, measured apart from the copies below.
        let before = LIVE.load(Ordering::Relaxed);
        drop(std::mem::replace(
            &mut doc.history,
            History::new(UNDO_LIMIT),
        ));
        samples
            .edits_retained
            .push(before.saturating_sub(LIVE.load(Ordering::Relaxed)));
        for _ in 0..STEPS {
            // What editing.rs does for a reporter body: copy, checkpoint, swap in.
            step(&mut doc, &mut samples.on_copy, &mut |doc| {
                let graph = doc.mac.graph.clone();
                push_undo(doc);
                doc.mac.graph = graph;
            });
        }
        let with_history = LIVE.load(Ordering::Relaxed);
        doc.history.clear();
        samples
            .retained
            .push(with_history.saturating_sub(LIVE.load(Ordering::Relaxed)));
    });
}

/// Digest recorded from the unshared control (blockstitch `0fa4207`).
const EXPECTED: u64 = 0x3835_ce8c_6521_2cc5;

#[test]
fn macro_is_the_size_the_study_names() {
    with_sources(Seeded::new(1, chrono::NaiveDateTime::default()), || {
        assert_eq!(count_blocks(&build()), 3000);
    });
}

#[test]
fn workload_macros_match_the_control_byte_for_byte() {
    let mut digest = Digest(0xcbf2_9ce4_8422_2325);
    run(Some(&mut digest), &mut Samples::default());
    println!("digest {:#018x}", digest.0);
    assert_eq!(digest.0, EXPECTED, "the workload drifted from the control");
}

fn pct(sorted: &[Duration], p: f64) -> f64 {
    let i = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[i].as_secs_f64() * 1e3
}

fn report(name: &str, mut d: Vec<Duration>) {
    d.sort();
    println!(
        "  {name:<12} median {:>8.3} ms   p95 {:>8.3} ms",
        pct(&d, 0.5),
        pct(&d, 0.95)
    );
}

#[test]
#[ignore = "timing run; use --release --ignored --nocapture"]
fn history_cost() {
    let mut samples = Samples::default();
    for _ in 0..5 {
        run(None, &mut samples);
    }
    let mb = |mut v: Vec<usize>| {
        v.sort();
        v[v.len() / 2] as f64 / (1024.0 * 1024.0)
    };
    println!("3,000-block macro (5 runs)");
    report("gesture", samples.gesture);
    report("undo", samples.undo);
    report("redo", samples.redo);
    report("edit on copy", samples.on_copy);
    println!(
        "  history after the edits {:.1} MB, after the copies {:.1} MB",
        mb(samples.edits_retained),
        mb(samples.retained)
    );
}
