#![no_main]

use libfuzzer_sys::fuzz_target;

#[path = "../../crates/chronotary-engine/tests/support/diffkit.rs"]
mod diffkit;

fuzz_target!(|data: &[u8]| {
    if let Some(input) = diffkit::decode(data)
        && let diffkit::Outcome::Mismatch(message) = diffkit::check_parse(&input)
    {
        panic!("{message}");
    }
});