use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use agent_desktop_core::{
    ActionResult, ActionStep, AdapterError, BackgroundMenuOptions, Deadline, DeliverySemantics,
    ErrorCode, OperationReport, OperationTarget, WindowInfo,
};

use super::menu_pointer::MenuPointer;
use super::mouse_op_match::TextMask;
use super::mouse_op_observe::{Observation, ObservationFrame, ObservationState};
use super::mouse_op_target::MenuTarget;

const HOVER_STEP: Duration = Duration::from_millis(12);
const PREWARM: Duration = Duration::from_millis(230);
const CLICK_HOLD: Duration = Duration::from_millis(105);
const SETTLE: Duration = Duration::from_millis(380);
const MAX_MATCH_AGE: Duration = Duration::from_millis(60);
const MATCH_THRESHOLD: f64 = 0.87;

#[derive(Default)]
struct ActionFlags {
    hover_started: bool,
    down_attempted: bool,
}

struct MenuSession<'a> {
    window: &'a WindowInfo,
    options: &'a BackgroundMenuOptions,
    target: &'a MenuTarget,
    hover: MenuPointer,
    deadline: Deadline,
}

pub(crate) fn hover_click_background(
    window: &WindowInfo,
    options: &BackgroundMenuOptions,
    deadline: Deadline,
) -> Result<OperationReport, AdapterError> {
    let template = TextMask::decode(&options.template_png, deadline)?;
    let target = MenuTarget::resolve(window, options, deadline)?;
    let bounds = target.capture_bounds(template.width, template.height)?;
    let hover = MenuPointer::new(target.root)?;
    target.verify(window, deadline)?;
    let observation = Observation {
        root: target.root as isize,
        bounds,
        deadline: Deadline::after(deadline.remaining_ms().saturating_add(700))?,
    };
    let state = Mutex::new(ObservationState::default());
    let stop = AtomicBool::new(false);
    let mut flags = ActionFlags::default();
    let mut session = MenuSession {
        window,
        options,
        target: &target,
        hover,
        deadline,
    };
    let (action, away_delivered) = std::thread::scope(|scope| {
        scope.spawn(|| observation.run(&template, &state, &stop));
        let action = session.run_action(&state, &mut flags);
        let away = if flags.hover_started {
            target.move_away(window, &mut session.hover)
        } else {
            None
        };
        stop.store(true, Ordering::Release);
        (action, away)
    });
    let score = action.map_err(|error: AdapterError| {
        if flags.down_attempted || (flags.hover_started && away_delivered != Some(true)) {
            error.with_disposition(DeliverySemantics::uncertain())
        } else {
            error.with_disposition(DeliverySemantics::not_delivered())
        }
    })?;
    Ok(OperationReport::new(
        ActionResult::delivered_unverified("hover-click")
            .with_steps(vec![
                ActionStep::succeeded("background_menu_click").with_verified(false),
            ])
            .with_details(serde_json::json!({
                "method": "SendMessageTimeoutW + window capture",
                "background": true,
                "cursor_fallback": false,
                "target_hwnd": crate::system::window::window_ops::window_id(target.receiver),
                "button_client_x": target.item.x,
                "button_client_y": target.item.y,
                "template_iou_before_click": score,
                "away_move_delivered": away_delivered,
                "button_hold_ms": CLICK_HOLD.as_millis(),
                "settle_ms": SETTLE.as_millis(),
                "application_navigation_verified": false,
            })),
        OperationTarget::for_window(window)?,
    ))
}

impl MenuSession<'_> {
    fn run_action(
        &mut self,
        state: &Mutex<ObservationState>,
        flags: &mut ActionFlags,
    ) -> Result<f64, AdapterError> {
        self.wait_ready(state)?;
        flags.hover_started = true;
        self.target.verify(self.window, self.deadline)?;
        self.hover
            .move_to(self.target.receiver, self.target.away, self.deadline)?;
        let away_started_at = Instant::now();
        std::thread::sleep(PREWARM);
        self.wait_absent(state, away_started_at)?;
        let hover_started_at = Instant::now();
        let score = self.hover_until_match(state, hover_started_at)?;
        flags.down_attempted = true;
        self.target
            .click_at(self.window, self.target.item, CLICK_HOLD, self.deadline)?;
        std::thread::sleep(SETTLE);
        Ok(score)
    }

    fn wait_ready(&self, state: &Mutex<ObservationState>) -> Result<(), AdapterError> {
        loop {
            if latest_frame(state)?.is_some() {
                return Ok(());
            }
            std::thread::sleep(self.deadline.remaining_slice(Duration::from_millis(4))?);
        }
    }

    fn wait_absent(
        &self,
        state: &Mutex<ObservationState>,
        started_at: Instant,
    ) -> Result<(), AdapterError> {
        loop {
            if let Some(frame) = latest_frame(state)?
                && frame.started_at >= started_at
                && frame.captured_at.elapsed() <= MAX_MATCH_AGE
            {
                if frame.score < MATCH_THRESHOLD {
                    return Ok(());
                }
                self.deadline.ensure_remaining()?;
            }
            std::thread::sleep(self.deadline.remaining_slice(Duration::from_millis(4))?);
        }
    }

    fn hover_until_match(
        &mut self,
        state: &Mutex<ObservationState>,
        hover_started_at: Instant,
    ) -> Result<f64, AdapterError> {
        let mut index = 0usize;
        loop {
            self.target.verify(self.window, self.deadline)?;
            let dx = [0, -1, 0, 1][index % 4];
            let point = self.target.anchor_offset(dx)?;
            self.hover
                .move_to(self.target.receiver, point, self.deadline)?;
            index += 1;
            if let Some(frame) = latest_frame(state)?
                && frame.score >= MATCH_THRESHOLD
                && frame.started_at >= hover_started_at
                && frame.started_at.elapsed() <= MAX_MATCH_AGE
            {
                self.flags_before_down()?;
                self.target.verify(self.window, self.deadline)?;
                self.target
                    .verify_item_hit(&self.options.item, self.deadline)?;
                if let Some(fresh) = latest_frame(state)?
                    && fresh.score >= MATCH_THRESHOLD
                    && fresh.started_at >= hover_started_at
                    && fresh.started_at.elapsed() <= MAX_MATCH_AGE
                {
                    return Ok(fresh.score);
                }
            }
            std::thread::sleep(self.deadline.remaining_slice(HOVER_STEP)?);
        }
    }

    fn flags_before_down(&self) -> Result<(), AdapterError> {
        if self.deadline.remaining() < CLICK_HOLD + Duration::from_millis(60) {
            return Err(AdapterError::new(
                ErrorCode::Timeout,
                "Insufficient time to deliver the menu click",
            ));
        }
        Ok(())
    }
}

fn latest_frame(state: &Mutex<ObservationState>) -> Result<Option<ObservationFrame>, AdapterError> {
    let mut current = state
        .lock()
        .map_err(|_| failure("The menu observer state is unavailable"))?;
    if let Some(error) = current.error.take() {
        return Err(error);
    }
    Ok(current.latest.as_ref().copied())
}

fn failure(message: &str) -> AdapterError {
    AdapterError::new(ErrorCode::ActionFailed, message)
        .with_disposition(DeliverySemantics::not_delivered())
}
