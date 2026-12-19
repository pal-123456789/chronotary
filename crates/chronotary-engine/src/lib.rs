//! Engine boundary joining core and the independent oracle.

#![forbid(unsafe_code)]

pub mod bridge;
pub mod textcheck;

pub use bridge::{OracleCertifier, to_oracle};
pub use textcheck::{CrossParse, cross_parse};
