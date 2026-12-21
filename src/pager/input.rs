use std::io::Result;
use std::sync::mpsc::Receiver;
use std::thread;

use anyhow::Context;
use crossterm::event::{self, Event};

pub fn spawn_event_reader() -> anyhow::Result<Receiver<Result<Event>>> {
  let (tx, rx) = std::sync::mpsc::channel();
  thread::Builder::new()
    .name("event thread".into())
    .spawn(move || {
      loop {
        let event = event::read();
        let failed = event.is_err();
        if tx.send(event).is_err() || failed {
          break;
        }
      }
    })
    .context("failed to spawn event thread")?;

  Ok(rx)
}
