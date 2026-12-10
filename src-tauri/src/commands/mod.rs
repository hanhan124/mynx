//! Tauri command adapters. Each module wires a feature service into the
//! typed command surface the Svelte client consumes.

pub mod app;
pub mod charts;
pub mod chat;
pub mod image;
pub mod qpcr;
pub mod qpcr_run;
pub mod r_runtime;
pub mod rnaseq;
pub mod settings;
pub mod weather;
