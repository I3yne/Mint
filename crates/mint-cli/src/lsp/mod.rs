//! `mint lsp`: a language server over stdio.
//!
//! stdout carries protocol frames and nothing else; logs go to stderr.
//! `docs/LSP.md` describes what the server does; D135 to D138 in
//! `docs/DECISIONS.md` say why it is built this way.
mod actions;
#[cfg(feature = "internal-luau")]
pub mod analysis;
mod body;
mod complete;
mod convert;
mod features;
mod format;
mod hints;
mod luau;
mod map;
mod rpc;
mod semantic;
mod server;
mod syntax;
mod text;
mod trace;

use server::{Event, Outbox, Server};
use std::io::BufReader;
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::time::Instant;

/// How many events may wait for the main loop. When the editor sends faster
/// than the server handles, the reader thread waits here instead of
/// buffering without limit.
const QUEUE: usize = 256;

/// Run the server on stdin and stdout until the editor ends the session.
/// Returns the process exit code: 0 after `shutdown` then `exit`, 1 otherwise.
pub fn run() -> u8 {
    trace::start_from_environment();
    let (sender, receiver) = sync_channel(QUEUE);
    let reader = sender.clone();
    let spawned = std::thread::Builder::new()
        .name("mint-lsp-read".to_owned())
        .spawn(move || {
            let mut input = BufReader::new(std::io::stdin().lock());
            loop {
                let frame = rpc::read_frame(&mut input);
                let end = matches!(frame, rpc::Frame::End(_));
                if reader.send(Event::Frame(frame)).is_err() || end {
                    return;
                }
            }
        });
    if let Err(error) = spawned {
        eprintln!("mint lsp: cannot start the reader thread: {error}");
        return 1;
    }
    let mut server = Server::new(Outbox::new(Box::new(std::io::stdout())), sender);
    serve(&mut server, &receiver)
}

fn serve(server: &mut Server, events: &Receiver<Event>) -> u8 {
    loop {
        let event = match server.next_deadline() {
            None => events.recv().ok(),
            Some(deadline) => {
                match events.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok(event) => Some(event),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return server.stop(1),
                }
            }
        };
        if let Some(event) = event {
            server.handle(event);
        }
        server.run_due();
        if let Some(code) = server.exit {
            return server.stop(code);
        }
    }
}
