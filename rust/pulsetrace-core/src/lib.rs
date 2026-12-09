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
mod cloud_http;
#[cfg(all(windows, feature = "sqlite"))]
mod cloud_service;
#[cfg(all(windows, feature = "native-windows"))]
pub mod collector;
#[cfg(all(windows, feature = "native-windows"))]
mod collector_client;
#[cfg(all(windows, feature = "native-windows"))]
mod collector_install;
#[cfg(all(windows, feature = "native-windows"))]
mod collector_io;
#[cfg(all(windows, feature = "native-windows"))]
mod collector_mapping;
#[cfg(all(windows, feature = "native-windows"))]
mod collector_protocol;
#[cfg(all(windows, feature = "native-windows"))]
mod collector_security;
#[cfg(all(windows, feature = "sqlite"))]
mod core_logic;
#[cfg(all(windows, feature = "sqlite"))]
mod core_service;
mod core_view;
#[cfg(all(windows, feature = "sqlite"))]
mod core_worker;
#[cfg(feature = "sqlite")]
mod database;
#[cfg(all(windows, feature = "sqlite"))]
pub mod desktop_app;
#[cfg(all(windows, feature = "native-windows"))]
mod desktop_campus;
#[cfg(all(windows, feature = "native-windows"))]
mod desktop_caption;
#[cfg(all(windows, feature = "native-windows"))]
mod desktop_i18n;
#[cfg(all(windows, feature = "sqlite"))]
mod desktop_maintenance;
#[cfg(all(windows, feature = "native-windows"))]
mod desktop_security;
#[cfg(all(windows, feature = "native-windows"))]
mod desktop_startup;
#[cfg(all(windows, feature = "native-windows"))]
mod desktop_webview;
mod ffi;
#[cfg(all(windows, feature = "native-windows"))]
mod icons_native;
mod input_snapshot;
mod input_state;
pub mod keyboard;
mod models;
#[cfg(feature = "sqlite")]
mod monthly;
pub mod mouse;
#[cfg(all(windows, feature = "native-windows"))]
mod music_native;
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
#[cfg(all(windows, feature = "sqlite"))]
mod rankings_native;
#[cfg(all(windows, feature = "native-windows"))]
mod raw_input_native;
mod settings;
#[cfg(feature = "sqlite")]
mod sqlite;
pub mod statistics;
mod update;
#[cfg(all(windows, feature = "native-windows"))]
mod update_native;
#[cfg(all(windows, feature = "native-windows"))]
mod update_security;
#[cfg(all(windows, feature = "sqlite"))]
mod update_service;
#[cfg(all(windows, feature = "native-windows"))]
mod update_transport;
#[cfg(all(windows, feature = "native-windows"))]
mod usage_native;
#[cfg(all(windows, feature = "native-windows"))]
mod webview2_abi;
