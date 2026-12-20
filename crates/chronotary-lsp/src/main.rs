//! The `chronotary-lsp` language server binary.

#![forbid(unsafe_code)]

mod docs;
mod server;

use anyhow::Result;
use lsp_server::Connection;

/// Runs the stdio language server until the client asks it to stop.
fn main() -> Result<()> {
    let (connection, io_threads) = Connection::stdio();
    let initialization = connection.initialize(server::capabilities())?;
    let settings = server::Settings::from_init(&initialization);
    server::run(&connection, &settings)?;
    io_threads.join()?;
    Ok(())
}
