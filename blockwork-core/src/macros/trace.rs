//! Which block each running strand is on, so the editor can highlight it
//! live. Hosts poll [`revision`] and show [`snapshot`].

#[cfg(blockwork_run_trace)]
mod history;
#[cfg(blockwork_run_trace)]
pub(crate) use history::RunHistory;
#[cfg(blockwork_run_trace)]
use history::StrandHistory;

use blockstitch_core::diagnostics::{BlockEvent, BlockMarks, CanvasMarks, RunStrand};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveBlock {
    pub macro_id: String,
    pub block_id: String,
}

/// (strand key, block) for every strand that is running right now.
static ACTIVE: Mutex<Vec<(u64, ActiveBlock)>> = Mutex::new(Vec::new());
static NEXT_KEY: AtomicU64 = AtomicU64::new(0);
/// Bumped whenever a strand moves to another block, starts or ends.
static REVISION: AtomicU64 = AtomicU64::new(0);
/// Every macro's canvas marks, folded from the runner's block events.
static MARKS: Mutex<BlockMarks> = Mutex::new(BlockMarks::new());

/// Folds one block event into the canvas marks.
pub(crate) fn note(event: BlockEvent) {
    if let Ok(mut marks) = MARKS.lock()
        && marks.apply(event)
    {
        REVISION.fetch_add(1, Ordering::Relaxed);
    }
}

/// Each macro's canvas marks: where its strands are, paused or failed.
pub fn canvas_marks() -> BTreeMap<String, CanvasMarks> {
    MARKS.lock().map(|marks| marks.all()).unwrap_or_default()
}

/// The most recent block durations, newest last, so a slow capture or a
/// timeout can be found without the macro logging every step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BlockTiming {
    pub block_id: String,
    pub ms: u64,
}

/// How many block durations are kept; older ones fall off the front.
const TIMINGS: usize = 200;

static RECENT: Mutex<Vec<BlockTiming>> = Mutex::new(Vec::new());

pub(crate) fn note_duration(block_id: &str, ms: u64) {
    let Ok(mut recent) = RECENT.lock() else {
        return;
    };
    recent.push(BlockTiming {
        block_id: block_id.to_string(),
        ms,
    });
    let extra = recent.len().saturating_sub(TIMINGS);
    if extra > 0 {
        recent.drain(0..extra);
    }
}

/// The kept block durations, oldest first.
pub fn recent_timings() -> Vec<BlockTiming> {
    RECENT.lock().map(|r| r.clone()).unwrap_or_default()
}

/// One strand's slot in the trace; removed again when dropped.
pub(crate) struct Tracker {
    key: u64,
    macro_id: String,
    #[cfg(blockwork_run_trace)]
    history: Option<StrandHistory>,
}

impl Tracker {
    /// `None` for runs that don't belong to a macro (nothing to highlight).
    pub(crate) fn new(macro_id: &str) -> Option<Tracker> {
        if macro_id.is_empty() {
            return None;
        }
        let key = NEXT_KEY.fetch_add(1, Ordering::Relaxed);
        let block = ActiveBlock {
            macro_id: macro_id.to_string(),
            block_id: String::new(),
        };
        ACTIVE.lock().ok()?.push((key, block));
        Some(Tracker {
            key,
            macro_id: macro_id.to_string(),
            #[cfg(blockwork_run_trace)]
            history: None,
        })
    }

    fn strand(&self) -> RunStrand {
        RunStrand::new(self.macro_id.clone(), self.key.to_string())
    }

    /// The strand is now running `block_id`.
    pub(crate) fn at(&self, block_id: &str) {
        let Ok(mut active) = ACTIVE.lock() else {
            return;
        };
        self.at_locked(&mut active, block_id);
        drop(active);
        self.publish(BlockEvent::Active {
            at: self.strand(),
            block_id: block_id.to_string(),
        });
    }

    /// The debugger holds the strand at `block_id`, or lets it go.
    pub(crate) fn held(&self, block_id: &str, held: bool) {
        self.publish(match held {
            true => BlockEvent::Paused {
                at: self.strand(),
                block_id: block_id.to_string(),
            },
            false => BlockEvent::Resumed { at: self.strand() },
        });
    }

    fn publish(&self, event: BlockEvent) {
        #[cfg(blockwork_run_trace)]
        if let Some(history) = &self.history {
            history.record(&event);
        }
        note(event);
    }

    #[cfg(blockwork_run_trace)]
    pub(crate) fn capture(&mut self, history: RunHistory) {
        self.history = Some(StrandHistory::new(history));
    }

    #[cfg(blockwork_run_trace)]
    pub(crate) fn push_caller(&mut self, block_id: &str) {
        if let Some(history) = &mut self.history {
            history.push_caller(&self.macro_id, block_id);
        }
    }

    #[cfg(blockwork_run_trace)]
    pub(crate) fn pop_caller(&mut self) {
        if let Some(history) = &mut self.history {
            history.pop_caller();
        }
    }

    #[cfg(blockwork_run_trace)]
    pub(crate) fn thrown(&self, block_id: &str, detail: &str) {
        if let Some(history) = &self.history {
            let message = if crate::secrets::contains_secret(detail) {
                "Throw error (redacted)"
            } else {
                "Throw error"
            };
            history.record(&BlockEvent::Error {
                at: self.strand(),
                block_id: block_id.to_string(),
                message: message.into(),
            });
        }
    }

    fn at_locked(&self, active: &mut [(u64, ActiveBlock)], block_id: &str) {
        if let Some((_, block)) = active.iter_mut().find(|(k, _)| *k == self.key)
            && block.block_id != block_id
        {
            block.block_id.clear();
            block.block_id.push_str(block_id);
            REVISION.fetch_add(1, Ordering::Relaxed);
        }
    }
}

impl Drop for Tracker {
    fn drop(&mut self) {
        let Ok(mut active) = ACTIVE.lock() else {
            return;
        };
        let Some(pos) = active.iter().position(|(k, _)| *k == self.key) else {
            return;
        };
        let (_, block) = active.remove(pos);
        REVISION.fetch_add(1, Ordering::Relaxed);
        self.publish(BlockEvent::Ended { at: self.strand() });
        let last = !active.iter().any(|(_, b)| b.macro_id == block.macro_id);
        drop(active);
        if last {
            crate::macros::debug::run_ended(&block.macro_id);
            crate::permissions::run_ended(&block.macro_id);
        }
    }
}

pub fn revision() -> u64 {
    REVISION.load(Ordering::Relaxed)
}

/// Every block some strand is on, without duplicates.
pub fn snapshot() -> Vec<ActiveBlock> {
    let Ok(active) = ACTIVE.lock() else {
        return Vec::new();
    };
    let mut out: Vec<ActiveBlock> = Vec::new();
    for (_, block) in active.iter() {
        if !block.block_id.is_empty() && !out.contains(block) {
            out.push(block.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_blocks_until_the_strand_ends() {
        let tracker = Tracker::new("trace-test").unwrap();
        tracker.at("b1");
        {
            // Other runner tests also bump the revision, so hold the trace lock.
            let mut active = ACTIVE.lock().unwrap();
            let before = revision();
            tracker.at_locked(&mut active, "b1");
            assert_eq!(revision(), before, "staying on a block isn't a change");
            tracker.at_locked(&mut active, "b2");
            assert_eq!(
                revision(),
                before.wrapping_add(1),
                "moving to another block is a change"
            );
        }
        let mine = |s: Vec<ActiveBlock>| {
            s.into_iter()
                .filter(|b| b.macro_id == "trace-test")
                .collect::<Vec<_>>()
        };
        assert_eq!(
            mine(snapshot()),
            vec![ActiveBlock {
                macro_id: "trace-test".into(),
                block_id: "b2".into()
            }]
        );
        drop(tracker);
        assert!(mine(snapshot()).is_empty());
        assert!(Tracker::new("").is_none());
    }

    #[test]
    fn durations_are_kept_bounded_and_newest_last() {
        // Other tests share the ring, so only invariants that always hold.
        for n in 0..250 {
            note_duration(&format!("timing-test-{n}"), n);
        }
        let kept = recent_timings();
        assert!(kept.len() <= 200, "ring stays bounded, got {}", kept.len());
        assert!(
            kept.iter().any(|t| t.block_id == "timing-test-249"),
            "the newest entry survives"
        );
        assert!(
            !kept.iter().any(|t| t.block_id == "timing-test-0"),
            "the oldest entries fall off"
        );
        // Other tests share the ring, so run order isn't an invariant here.
        assert!(
            kept.iter()
                .filter(|t| t.block_id.starts_with("timing-test-"))
                .count()
                <= 200
        );
    }
}
