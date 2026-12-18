//! Wall-clock marks of the first GPU context's setup steps; `take` hands them over once and closes the recorder.

use std::time::SystemTime;

use parking_lot::Mutex;

static MARKS: Mutex<Option<Vec<(&'static str, SystemTime)>>> = Mutex::new(Some(Vec::new()));

/// Records `label` at the current wall-clock time, unless the marks were already taken.
pub fn record(label: &'static str) {
    let now = SystemTime::now();
    if let Some(marks) = MARKS.lock().as_mut() {
        marks.push((label, now));
    }
}

/// The marks recorded so far, oldest first. Marks recorded after this call are dropped.
pub fn take() -> Vec<(&'static str, SystemTime)> {
    MARKS.lock().take().unwrap_or_default()
}
