//! Engine boundary joining core and the independent oracle.

#![forbid(unsafe_code)]

pub mod bridge;

pub use bridge::{OracleCertifier, to_oracle};
