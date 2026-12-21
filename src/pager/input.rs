use std::io::Result;
use std::sync::mpsc::{Receiver, Sender};
use std::thread;

use anyhow::Context;
use crossterm::event::{self, Event};

pub enum Msg {
  Input(Result<Event>),
  Data,
}

pub fn spawn_event_reader() -> anyhow::Result<(Sender<Msg>, Receiver<Msg>)> {
  let (tx, rx) = std::sync::mpsc::channel();
  let events = tx.clone();
  thread::Builder::new()
    .name("event thread".into())
    .spawn(move || {
      loop {
        let event = event::read();
        let failed = event.is_err();
        if events.send(Msg::Input(event)).is_err() || failed {
          break;
        }
      }
    })
    .context("failed to spawn event thread")?;

  Ok((tx, rx))
}
