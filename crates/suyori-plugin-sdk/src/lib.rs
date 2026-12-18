//! Ergonomic runtime helpers and contract conformance harness for Suyori Rust plugins.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod client;
pub mod conformance;
pub mod error;
pub mod handler;
pub mod manifest;
pub mod secrets;
pub mod server;

pub use axum;
pub use client::{build_http_client, build_http_client_with_tls, default_tls_client_config};
pub use error::SdkError;
pub use handler::{ConfigValidation, HealthReport, LifecycleService, PluginLifecycle};
pub use manifest::ManifestBuilder;
pub use rustls;
pub use secrets::{SecretString, read_secret_file};
pub use server::{BoundAxumServer, BoundPluginServer, PluginServer, bind_axum};
pub use suyori_contracts;
