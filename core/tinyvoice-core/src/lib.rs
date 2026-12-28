//! Shared, offline TinyASR model and session policy for desktop and Android adapters.
pub mod audio;
pub mod catalog;
#[cfg(feature = "download")]
pub mod download;
pub mod idle;
pub mod ipc;
pub mod mixed;
pub mod pack;
pub mod process_worker;
pub mod recognition;
pub mod worker;
