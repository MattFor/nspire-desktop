//! Nspire Desktop: the connectivity workspace of TI-Nspire™ Student Software (Content Explorer, screen capture,
//! OS installation, handheld information), for Linux on GTK 4. The binary is `src/main.rs`; this library holds
//! everything so the GUI tests can drive it.

pub mod backend;
pub mod cas;
pub mod config;
pub mod devices;
pub mod libraries;
pub mod lua;
pub mod model;
pub mod ui;
