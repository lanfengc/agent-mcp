//! Which file stems are this tool's own binary, for renderer spawn and peer checks.
//!
//! Release archives ship `agent-desktop`; the npm package ships
//! `agent-desktop-win32-<arch>`. Those exact names are accepted for Windows.

/// The stem of the CLI as a release archive ships it.
pub const RENDERER_IMAGE_STEM: &str = "agent-desktop";

const NPM_ARCHITECTURES: [&str; 2] = ["x64", "arm64"];

/// Matches the release name or a Windows npm binary stem. Callers fold case
/// before checking a stem on a case-insensitive file system.
pub fn is_renderer_image_stem(stem: &str, npm_os: &str) -> bool {
    if stem == RENDERER_IMAGE_STEM {
        return true;
    }
    if npm_os != "win32" {
        return false;
    }
    stem.strip_prefix(RENDERER_IMAGE_STEM)
        .and_then(|rest| rest.strip_prefix('-'))
        .and_then(|rest| rest.strip_prefix(npm_os))
        .and_then(|rest| rest.strip_prefix('-'))
        .is_some_and(|architecture| NPM_ARCHITECTURES.contains(&architecture))
}

#[cfg(test)]
#[path = "renderer_image_tests.rs"]
mod tests;
