use agent_desktop_core::{AdapterError, Deadline, DeliverySemantics, ErrorCode, WindowInfo};
use uiautomation::{UIElement, UITreeWalker, types::ControlType};
use windows_sys::Win32::Foundation::POINT;

use crate::system::window::window_ops::parse_handle;
use crate::tree::automation::{automation_client, failure_of, root_from_hwnd, uia_error};
use crate::tree::element::UIAElement;

const MAX_NODES: usize = 10_000;
const MAX_DEPTH: u8 = 50;
const MAX_SIBLINGS: usize = 10_000;

pub(super) fn find_unique_link(
    window: &WindowInfo,
    screen: POINT,
    name: &str,
    deadline: Deadline,
) -> Result<UIAElement, AdapterError> {
    let root = root_from_hwnd(parse_handle(&window.id) as isize, deadline)?;
    let walker = automation_client()?
        .get_control_view_walker()
        .map_err(|error| uia_error(&error, "read the menu control view"))?;
    let mut stack = vec![(root.0, 0u8)];
    let mut match_found = None;
    let mut seen = 0usize;
    while let Some((element, depth)) = stack.pop() {
        deadline.ensure_remaining()?;
        seen += 1;
        if seen > MAX_NODES {
            return Err(incomplete("The menu control view exceeded its node budget"));
        }
        if link_matches(&element, window, screen, name)? {
            if match_found.is_some() {
                return Err(AdapterError::new(
                    ErrorCode::AmbiguousTarget,
                    "More than one visible link matches the menu name and point",
                )
                .with_disposition(DeliverySemantics::not_delivered()));
            }
            match_found = Some(element.clone());
        }
        let children = children(&walker, &element, deadline)?;
        if depth >= MAX_DEPTH && !children.is_empty() {
            return Err(incomplete(
                "The menu control view exceeded its depth budget",
            ));
        }
        stack.extend(children.into_iter().rev().map(|child| (child, depth + 1)));
    }
    let selected = match_found.ok_or_else(|| {
        AdapterError::new(
            ErrorCode::ElementNotFound,
            "No visible link matches the menu name and item point",
        )
        .with_disposition(DeliverySemantics::not_delivered())
    })?;
    let token = window
        .process_instance
        .as_ref()
        .ok_or_else(|| incomplete("The window has no process-instance evidence"))?;
    Ok(UIAElement::from(selected).with_verified_process(window.pid.get(), token.clone()))
}

pub(super) fn link_matches(
    element: &UIElement,
    window: &WindowInfo,
    screen: POINT,
    name: &str,
) -> Result<bool, AdapterError> {
    let role = element
        .get_control_type()
        .map_err(|error| uia_error(&error, "read menu link role"))?;
    if role != ControlType::Hyperlink {
        return Ok(false);
    }
    let actual_name = element
        .get_name()
        .map_err(|error| uia_error(&error, "read a menu link name"))?;
    if actual_name != name {
        return Ok(false);
    }
    let owner = element
        .get_process_id()
        .map_err(|error| uia_error(&error, "read menu link process"))?;
    if owner != window.pid.get() {
        return Ok(false);
    }
    let offscreen = element
        .is_offscreen()
        .map_err(|error| uia_error(&error, "read menu link visibility"))?;
    let enabled = element
        .is_enabled()
        .map_err(|error| uia_error(&error, "read menu link enabled state"))?;
    if offscreen || !enabled {
        return Ok(false);
    }
    let rect = element
        .get_bounding_rectangle()
        .map_err(|error| uia_error(&error, "read menu link bounds"))?;
    Ok(screen.x >= rect.get_left()
        && screen.x < rect.get_right()
        && screen.y >= rect.get_top()
        && screen.y < rect.get_bottom())
}

fn children(
    walker: &UITreeWalker,
    parent: &UIElement,
    deadline: Deadline,
) -> Result<Vec<UIElement>, AdapterError> {
    let first = match walker.get_first_child(parent) {
        Ok(first) => first,
        Err(error) if failure_of(&error).is_exhaustion() => return Ok(Vec::new()),
        Err(error) => return Err(uia_error(&error, "enumerate menu children")),
    };
    let mut children = vec![first];
    loop {
        deadline.ensure_remaining()?;
        if children.len() >= MAX_SIBLINGS {
            return Err(incomplete(
                "The menu control view exceeded its sibling budget",
            ));
        }
        match walker.get_next_sibling(
            children
                .last()
                .ok_or_else(|| incomplete("The menu child list is empty"))?,
        ) {
            Ok(next) => children.push(next),
            Err(error) if failure_of(&error).is_exhaustion() => return Ok(children),
            Err(error) => return Err(uia_error(&error, "enumerate menu siblings")),
        }
    }
}

fn incomplete(message: &str) -> AdapterError {
    AdapterError::new(ErrorCode::ActionFailed, message)
        .with_disposition(DeliverySemantics::not_delivered())
}
