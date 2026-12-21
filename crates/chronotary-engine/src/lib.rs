//! Engine boundary joining core and the independent oracle.

#![forbid(unsafe_code)]

pub mod ask;
pub mod bridge;
pub mod fix;
pub mod textcheck;

pub use ask::{
    CertifiedFrom, DecideOut, PairQuestion, PinOut, PinQuestion, Question, SideOut, SideReq,
    WitnessOut, decide, oracle_dialect, pin,
};
pub use bridge::{OracleCertifier, to_oracle};
pub use fix::{ProofOutcome, ProveReq, RuntimeProof, prove_fix};
pub use jiff::Timestamp;
pub use textcheck::{CrossParse, cross_parse};
