use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use agent_desktop_core::{AdapterError, Deadline};

use super::mouse_op_capture::read_patch;
use super::mouse_op_match::TextMask;

pub(super) struct Observation {
    pub(super) root: isize,
    pub(super) bounds: [i32; 4],
    pub(super) deadline: Deadline,
}

#[derive(Clone, Copy)]
pub(super) struct ObservationFrame {
    pub(super) score: f64,
    pub(super) started_at: Instant,
    pub(super) captured_at: Instant,
}

#[derive(Default)]
pub(super) struct ObservationState {
    pub(super) latest: Option<ObservationFrame>,
    pub(super) error: Option<AdapterError>,
}

impl Observation {
    pub(super) fn run(
        &self,
        template: &TextMask,
        state: &Mutex<ObservationState>,
        stop: &AtomicBool,
    ) {
        let outcome = (|| {
            while !stop.load(Ordering::Acquire) {
                let started_at = Instant::now();
                let pixels = read_patch(self.root, self.bounds, self.deadline)?;
                let score = template.iou(&pixels)?;
                if let Ok(mut current) = state.lock() {
                    current.latest = Some(ObservationFrame {
                        score,
                        started_at,
                        captured_at: Instant::now(),
                    });
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            Ok(())
        })();
        if let Err(error) = outcome
            && let Ok(mut current) = state.lock()
        {
            current.error = Some(error);
        }
    }
}
