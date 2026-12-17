//! Generated Protobuf and ConnectRPC v1 contracts for Suyori.
//!
//! Built directly from a precompiled `FileDescriptorSet` of
//! `suyori-project/contracts`—no `protoc` or `buf` installation required.

#![allow(clippy::all, missing_docs)]

pub use buffa;
pub use buffa_types;
pub use connectrpc;

/// Contract major version matching `contracts.lock`.
pub const CONTRACT_VERSION: &str = "v1";

/// Raw `FileDescriptorSet` bytes for gRPC server reflection or runtime inspection.
pub const FILE_DESCRIPTOR_SET: &[u8] = include_bytes!("../descriptor.bin");

connectrpc::include_generated!();
