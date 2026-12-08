//! Collection, persistence and application business services. Desktop adapters
//! lend buffers only for synchronous calls; owned models retain Rust state.
#![recursion_limit = "512"]
mod campus;
mod capture_gate;
#[cfg(all(windows, feature = "sqlite"))]
mod cloud_archive;
#[cfg(all(windows, feature = "sqlite"))]
mod cloud_crypto;
#[cfg(all(windows, feature = "sqlite"))]
mod cloud_service;
#[cfg(all(windows, feature = "sqlite"))]
mod core_logic;
mod core_view;
#[cfg(all(windows, feature = "sqlite"))]
mod core_worker;
#[cfg(feature = "sqlite")]
mod database;
mod ffi;
mod input_snapshot;
pub mod keyboard;
mod models;
#[cfg(feature = "sqlite")]
mod monthly;
pub mod mouse;
mod native_files;
mod ndis_data;
#[cfg(all(windows, feature = "native-windows"))]
mod ndis_native;
mod network_model;
#[cfg(all(windows, feature = "native-windows"))]
mod network_native;
pub mod packet;
mod pending;
mod process_data;
#[cfg(all(windows, feature = "native-windows"))]
mod process_native;
mod protocol;
mod rankings;
mod settings;
#[cfg(feature = "sqlite")]
mod sqlite;
pub mod statistics;
mod update;
