use blockstitch_core::diagnostics::{BlockEvent, BlockTrace, CallSite};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const MAX_ENTRIES: usize = 512;
const MAX_ENTRY_BYTES: usize = 8192;

#[derive(Clone)]
pub(crate) struct RunHistory(Arc<Mutex<BlockTrace>>);

impl RunHistory {
    pub(crate) fn new() -> Self {
        Self(Arc::new(Mutex::new(BlockTrace::new(
            MAX_ENTRIES,
            MAX_ENTRY_BYTES,
        ))))
    }

    pub(crate) fn started(&self, document_id: &str) {
        self.record(
            &BlockEvent::Started {
                document_id: document_id.into(),
            },
            &[],
        );
    }

    pub(crate) fn snapshot(&self) -> Vec<String> {
        self.0
            .lock()
            .map(|history| history.entries().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    fn record(&self, event: &BlockEvent, callers: &[CallSite]) {
        if let Ok(mut history) = self.0.lock() {
            let _ = history.record(event, callers, &BTreeMap::new());
        }
    }
}

pub(super) struct StrandHistory {
    run: RunHistory,
    callers: Vec<CallSite>,
}

impl StrandHistory {
    pub(super) fn new(run: RunHistory) -> Self {
        Self {
            run,
            callers: Vec::new(),
        }
    }

    pub(super) fn push_caller(&mut self, document_id: &str, block_id: &str) {
        self.callers.push(CallSite {
            document_id: document_id.into(),
            block_id: block_id.into(),
        });
    }

    pub(super) fn pop_caller(&mut self) {
        self.callers.pop();
    }

    pub(super) fn record(&self, event: &BlockEvent) {
        self.run.record(event, &self.callers);
    }
}
