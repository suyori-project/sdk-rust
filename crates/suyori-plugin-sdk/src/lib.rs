//! Ergonomic runtime helpers and contract conformance harness for Suyori Rust plugins.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod conformance;
pub mod error;
pub mod handler;
pub mod manifest;
pub mod secrets;
pub mod server;

pub use error::SdkError;
pub use handler::{ConfigValidation, HealthReport, LifecycleService, PluginLifecycle};
pub use manifest::ManifestBuilder;
pub use secrets::{SecretString, read_secret_file};
pub use server::{BoundPluginServer, PluginServer};
pub use suyori_contracts;
