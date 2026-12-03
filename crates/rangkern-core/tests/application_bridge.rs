//! Experimental application bridge. This integration test is its only Rust entry point.
#![cfg(unix)]

#[cfg(target_os = "macos")]
#[path = "application/blender.rs"]
mod blender;
#[path = "../../../sdk/rust/application.rs"]
mod bridge;
#[path = "application/document.rs"]
mod document;
#[path = "application/verify.rs"]
mod verify;
