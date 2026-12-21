use std::fs::File;
use std::io::{self, Read, Seek};
use std::ops::{Deref, Range};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Context;
use memchr::memchr_iter;

/// Read 64KiB when a file is opened.
const FILE_FIRST_READ: u64 = 64 * 1024;

/// Read file in chunks of 1MiB.
const FILE_CHUNK: u64 = 1024 * 1024;

/// Read stdin in chunks of 64KiB.
const STDIN_CHUNK: usize = 64 * 1024;

/// How much to stream ahead of current line before blocking the pipe.
const STDIN_QUEUE: usize = 32;

/// Bytes to bound `Buffer::wait_for_lines`.
const WAIT_BYTE_CAP: usize = 1024 * 1024;

const PAD: usize = 64;

/// File bytes, shifted to avoid slow destination offsets.
// why: glibc returns a large allocation just past a page boundary. this causes the read() call to
// slow down byt about ~2.5x on some AMD CPUs. quirky.
struct PaddedBuf(Vec<u8>);

impl PaddedBuf {
  fn new(size: usize) -> Self {
    let mut vec = vec![0; PAD];
    vec.reserve_exact(size);
    Self(vec)
  }

  fn clear(&mut self) {
    self.0.truncate(PAD);
  }
}

impl Deref for PaddedBuf {
  type Target = [u8];

  fn deref(&self) -> &Self::Target {
    self.0.get(PAD..).unwrap_or_default()
  }
}

/// The kind of input we have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
  Stdin,
  Path(PathBuf),
}

impl std::fmt::Display for Input {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Self::Stdin => write!(f, "[stdin]"),
      Self::Path(path) => write!(f, "{}", path.display()),
    }
  }
}

/// The kind of rotation we got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RotationKind {
  Truncate,
  Replace,
}

impl RotationKind {
  pub const fn label(self) -> &'static str {
    match self {
      Self::Truncate => "[file truncated]",
      Self::Replace => "[file replaced]",
    }
  }
}

pub struct Poll {
  pub got_data: bool,
  pub rotation: Option<RotationKind>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileId(Option<(u64, u64)>);

impl FileId {
  #[cfg(unix)]
  fn of(metadata: &std::fs::Metadata) -> Self {
    use std::os::unix::fs::MetadataExt;
    Self(Some((metadata.dev(), metadata.ino())))
  }
  #[cfg(not(unix))]
  fn of(_: &std::fs::Metadata) -> Self {
    Self(None)
  }
}

struct Backing {
  file: File,
  path: PathBuf,
  id: FileId,
}

struct PagedFile {
  backing: Option<Backing>,
  buf: PaddedBuf,
  at_eof: bool,
  tailing: bool,
}

impl PagedFile {
  fn read_chunk(&mut self, limit: u64) -> anyhow::Result<bool> {
    let Some(backing) = &self.backing else {
      self.at_eof = true;
      return Ok(false);
    };
    if self.at_eof {
      return Ok(false);
    }
    // bytes < limit signal EOF
    let n = (&backing.file).take(limit).read_to_end(&mut self.buf.0)?;
    self.at_eof = !self.tailing && u64::try_from(n).is_ok_and(|n| n < limit);
    Ok(n > 0)
  }

  fn check_rotation(&mut self) -> anyhow::Result<Option<RotationKind>> {
    let Some(backing) = &mut self.backing else {
      self.at_eof = true;
      return Ok(None);
    };

    if backing.file.metadata()?.len() < u64::try_from(self.buf.len())? {
      backing.file.seek(io::SeekFrom::Start(0))?;
      self.buf.clear();
      self.at_eof = false;
      return Ok(Some(RotationKind::Truncate));
    }

    let Ok(f_meta) = std::fs::metadata(&backing.path) else {
      return Ok(None);
    };
    let f_id = FileId::of(&f_meta);

    if backing.id != f_id {
      let Ok(file) = File::open(&backing.path) else {
        return Ok(None);
      };
      let new_meta = file.metadata()?;
      backing.file = file;
      backing.id = FileId::of(&new_meta);
      self.buf.clear();
      self.at_eof = false;
      return Ok(Some(RotationKind::Replace));
    }
    Ok(None)
  }
}

type WakeFn = Box<dyn Fn() + Send + Sync>;

struct StdinStream {
  data_rx: Receiver<io::Result<Vec<u8>>>,
  vec_tx: SyncSender<Vec<u8>>,
}

struct StreamBuffer {
  data: Vec<u8>,
  stream: Option<StdinStream>,
  waker: Arc<OnceLock<WakeFn>>,
}

impl StreamBuffer {
  const fn is_streaming(&self) -> bool {
    self.stream.is_some()
  }

  fn accept_chunk(data: &mut Vec<u8>, vec_tx: &SyncSender<Vec<u8>>, mut chunk: Vec<u8>) {
    data.extend_from_slice(&chunk);
    chunk.clear();
    let _ = vec_tx.try_send(chunk);
  }

  fn read_chunk(&mut self) -> anyhow::Result<bool> {
    let Some(stream) = self.stream.as_mut() else {
      return Ok(false);
    };

    let mut received = false;
    loop {
      match stream.data_rx.try_recv() {
        Ok(Ok(chunk)) => {
          Self::accept_chunk(&mut self.data, &stream.vec_tx, chunk);
          received = true;
        },
        Ok(Err(e)) => {
          self.stream = None;
          return Err(e).context("error reading from stdin");
        },
        Err(mpsc::TryRecvError::Empty) => break,
        Err(mpsc::TryRecvError::Disconnected) => {
          self.stream = None;
          received = true;
          break;
        },
      }
    }
    Ok(received)
  }
}

enum BufferSource {
  File(PagedFile),
  Stream(StreamBuffer),
}

impl Deref for BufferSource {
  type Target = [u8];

  fn deref(&self) -> &Self::Target {
    match self {
      Self::File(file) => &file.buf,
      Self::Stream(stream) => &stream.data,
    }
  }
}

pub struct Buffer {
  source: BufferSource,
  line_offsets: Vec<usize>,
  scanned: usize,
}

impl Buffer {
  /// Load a buffer from either a file path or stdin.
  ///
  /// # Errors
  ///
  /// Returns an error if reading from the file or configuring stdin fails.
  pub fn load(input: &Input) -> anyhow::Result<Self> {
    match input {
      Input::Path(path) => {
        Self::from_file(path).with_context(|| format!("failed to read file: {}", path.display()))
      },
      Input::Stdin => Self::from_stdin(),
    }
  }

  /// Load bytes from a file. Only `FIRST_FILE_READ`, the rest is read lazily.
  ///
  /// # Errors
  ///
  /// Returns an error if opening or reading the file fails.
  fn from_file(path: &Path) -> anyhow::Result<Self> {
    let file = File::open(path)?;
    let meta = file.metadata()?;
    let size =
      usize::try_from(meta.len()).context("file is too large to fit in memory address space.")?;

    // for process substitution `page <(tail -f file)` and such
    if !meta.is_file() {
      return Self::from_reader(file);
    }

    let backing = Some(Backing {
      file,
      path: path.to_path_buf(),
      id: FileId::of(&meta),
    });
    let mut buf = PaddedBuf::new(size);

    // on linux specifically, we can tell the kernel we expect HugePages. harmless for small files
    // too. we also shouldn't error if it fails.
    #[cfg(target_os = "linux")]
    hugepage_advise(&mut buf);

    let mut paged_file = PagedFile {
      backing,
      buf,
      at_eof: false,
      tailing: false,
    };
    paged_file.read_chunk(FILE_FIRST_READ)?;
    let source = BufferSource::File(paged_file);

    Ok(Self {
      source,
      line_offsets: Vec::new(),
      scanned: 0,
    })
  }

  /// Load bytes from stdin.
  ///
  /// # Errors
  ///
  /// Returns an error if spawning the stdin reader thread fails.
  fn from_stdin() -> anyhow::Result<Self> {
    Self::from_reader(io::stdin())
  }

  /// Load bytes from reader.
  ///
  /// # Errors
  ///
  /// Returns an error if spawning the reader thread fails.
  fn from_reader<R: Read + Send + 'static>(reader: R) -> anyhow::Result<Self> {
    let (data_tx, data_rx) = mpsc::sync_channel(STDIN_QUEUE);
    let (vec_tx, vec_rx) = mpsc::sync_channel(STDIN_QUEUE);
    let waker = Arc::new(OnceLock::new());
    Self::spawn_stdin_reader(reader, data_tx, vec_rx, waker.clone())?;

    let mut data = Vec::with_capacity(STDIN_CHUNK * 4);
    let mut active = true;

    match data_rx.try_recv() {
      Ok(Ok(mut chunk)) => {
        data.extend_from_slice(&chunk);
        chunk.clear();
        let _ = vec_tx.try_send(chunk);
      },
      Ok(Err(e)) => return Err(e).context("error reading from reader"),
      Err(mpsc::TryRecvError::Disconnected) => active = false,
      Err(mpsc::TryRecvError::Empty) => {},
    }

    let stream = active.then_some(StdinStream { data_rx, vec_tx });
    let mut stream_buf = StreamBuffer {
      data,
      stream,
      waker,
    };
    stream_buf.read_chunk()?;

    Ok(Self {
      source: BufferSource::Stream(stream_buf),
      line_offsets: Vec::new(),
      scanned: 0,
    })
  }

  /// Read newly arrived data on a stream.
  ///
  /// # Errors
  ///
  /// Returns an error if an I/O error occurred while reading from stream.
  pub fn read_streaming(&mut self) -> anyhow::Result<Poll> {
    match self.source {
      BufferSource::File(ref mut file) => {
        let rotation = if file.tailing
          && let Some(r) = file.check_rotation()?
        {
          self.line_offsets.clear();
          self.scanned = 0;
          Some(r)
        } else {
          None
        };
        let got_data = file.read_chunk(FILE_CHUNK)?;
        Ok(Poll { got_data, rotation })
      },
      BufferSource::Stream(ref mut stream) => Ok(Poll {
        got_data: stream.read_chunk()?,
        rotation: None,
      }),
    }
  }

  fn spawn_stdin_reader<R: Read + Send + 'static>(
    mut reader: R,
    data_tx: SyncSender<io::Result<Vec<u8>>>,
    vec_rx: Receiver<Vec<u8>>,
    waker: Arc<OnceLock<WakeFn>>,
  ) -> anyhow::Result<()> {
    thread::Builder::new()
      .name("reader thread".into())
      .spawn(move || {
        loop {
          let mut chunk = vec_rx.try_recv().unwrap_or_default();
          chunk.resize(STDIN_CHUNK, 0);
          match reader.read(&mut chunk) {
            Ok(0) => break, // EOF
            Ok(n) => {
              chunk.truncate(n);
              if data_tx.send(Ok(chunk)).is_err() {
                break;
              }
              if let Some(wake) = waker.get() {
                wake();
              }
            },
            Err(e) if matches!(e.kind(), io::ErrorKind::Interrupted) => {},
            Err(e) => {
              let _ = data_tx.send(Err(e));
              break;
            },
          }
        }
        drop(data_tx);
        if let Some(wake) = waker.get() {
          wake();
        }
      })
      .context("failed to spawn reader thread")?;

    Ok(())
  }

  /// Check if buffer is streaming data from stdin.
  #[must_use]
  pub const fn is_streaming(&self) -> bool {
    matches!(&self.source, BufferSource::Stream(stream) if stream.is_streaming())
  }

  /// Check if source is at EOF.
  pub const fn at_eof(&self) -> bool {
    match &self.source {
      BufferSource::File(file) => file.at_eof,
      BufferSource::Stream(_) => true,
    }
  }

  /// If source is a file, set whether it is being tailed.
  pub const fn set_tailing(&mut self, tailing: bool) {
    if let BufferSource::File(file) = &mut self.source {
      file.tailing = tailing;
      if tailing {
        file.at_eof = false;
      }
    }
  }

  pub fn set_waker(&self, fun: WakeFn) {
    if let BufferSource::Stream(stream) = &self.source {
      let _ = stream.waker.set(fun);
    }
  }

  /// Check if the source can still grow.
  pub const fn can_grow(&self) -> bool {
    match &self.source {
      BufferSource::File(file) => file.tailing,
      BufferSource::Stream(stream) => stream.is_streaming(),
    }
  }

  /// Whether every byte of the input has been read and scanned for newlines.
  ///
  /// Stdin is never fully indexed until its reader disconnects, even if all data received so far
  /// has been scanned. A file is not fully indexed until it has been read to its end.
  #[must_use]
  pub fn is_fully_indexed(&self) -> bool {
    !self.is_streaming() && self.at_eof() && self.scanned >= self.source.len()
  }

  /// Wait for `lines` number of lines to arrive on a streaming source.
  ///
  /// # Errors
  ///
  /// Returns an error if reading from stream fails.
  pub fn wait_for_lines(&mut self, lines: usize, limit: Option<Duration>) -> anyhow::Result<()> {
    let start = Instant::now();
    loop {
      self.index_till_line(lines.saturating_sub(1));
      if self.line_count() >= lines || !self.is_streaming() || self.source.len() > WAIT_BYTE_CAP {
        return Ok(());
      }
      let BufferSource::Stream(stream) = &mut self.source else {
        return Ok(());
      };
      let Some(inner) = stream.stream.as_mut() else {
        return Ok(());
      };
      let received = match limit {
        Some(limit) => inner
          .data_rx
          .recv_timeout(limit.saturating_sub(start.elapsed())),
        None => inner
          .data_rx
          .recv()
          .map_err(|_| RecvTimeoutError::Disconnected),
      };
      match received {
        Ok(Ok(chunk)) => StreamBuffer::accept_chunk(&mut stream.data, &inner.vec_tx, chunk),
        Ok(Err(e)) => {
          stream.stream = None;
          return Err(e).context("error reading from stdin");
        },
        Err(RecvTimeoutError::Timeout) => return Ok(()),
        Err(RecvTimeoutError::Disconnected) => {
          stream.stream = None;
          return Ok(());
        },
      }
    }
  }

  /// Read more of a file. Returns whether any bytes were added.
  fn read_from_file(&mut self) -> bool {
    let BufferSource::File(file) = &mut self.source else {
      return false;
    };
    // if indexing failed just end it
    file.read_chunk(FILE_CHUNK).unwrap_or_else(|_| {
      file.at_eof = true;
      false
    })
  }

  /// Scan newlines until `done(newline_offset, newlines_recorded)` is false. If source is a file,
  /// read more of it when the loaded bytes run out.
  fn scan_until(&mut self, done: impl Fn(usize, usize) -> bool) {
    loop {
      let start = self.scanned;
      let loaded = self.source.get(start..).unwrap_or(&[]);
      for pos in memchr_iter(b'\n', loaded) {
        self.line_offsets.push(start + pos);
        if done(start + pos, self.line_offsets.len()) {
          self.scanned = start + pos + 1;
          return;
        }
      }
      self.scanned = self.source.len();
      if !self.read_from_file() {
        return;
      }
    }
  }

  /// Index till at least the `target_line`.
  pub fn index_till_line(&mut self, target_line: usize) {
    if self.line_offsets.len() > target_line {
      return;
    }
    self.scan_until(|_, count| count > target_line);
  }

  /// Index till at least the first newline at or past `target_byte`.
  pub fn index_till_byte(&mut self, target_byte: usize) {
    if self
      .line_offsets
      .last()
      .is_some_and(|&offset| offset >= target_byte)
    {
      return;
    }
    self.scan_until(|newline, _| newline >= target_byte);
  }

  /// Get total number of lines indexed so far.
  #[must_use]
  pub fn line_count(&self) -> usize {
    let tail_start = self.line_offsets.last().map_or(0, |&newline| newline + 1);
    let unterminated_tail = self.is_fully_indexed() && tail_start < self.source.len();
    self.line_offsets.len() + usize::from(unterminated_tail)
  }

  /// Get the start and end byte offsets for `line`.
  #[must_use]
  pub fn line_range(&self, line: usize) -> Option<Range<usize>> {
    let start = match line.checked_sub(1) {
      Some(prev) => self.line_offsets.get(prev)? + 1,
      None => 0,
    };

    let len = self.source.len();
    let end = match self.line_offsets.get(line) {
      Some(&newline) => newline,
      None if self.is_fully_indexed() && start < len => len,
      None => return None,
    };

    Some(start..end)
  }

  /// Get the bytes for `line`.
  #[must_use]
  pub fn line_bytes(&self, line: usize) -> Option<&[u8]> {
    let line_range = self.line_range(line)?;
    self.source.get(line_range)
  }

  /// Indexes and returns lines starting from `from` covering about `budget` bytes.
  pub fn block_range(&mut self, from: usize, budget: usize) -> Option<Range<usize>> {
    self.index_till_line(from);
    if from >= self.line_offsets.len() {
      return None;
    }
    let start = self.line_range(from)?.start;
    self.index_till_byte(start + budget);
    let end = (self.line_offsets.partition_point(|nl| *nl < start + budget) + 1)
      .min(self.line_offsets.len());
    Some(from..end)
  }

  /// Get the bytes starting from `from` and covering about `budget` bytes.
  pub fn block_bytes(&mut self, from: usize, budget: usize) -> Option<(Range<usize>, &[u8])> {
    let lines = self.block_range(from, budget)?;
    let start = self.line_range(lines.start)?.start;
    let end = self.line_offsets.get(lines.end.checked_sub(1)?)? + 1;
    Some((lines, self.source.get(start..end)?))
  }

  #[cfg(test)]
  pub fn from_bytes(contents: &[u8]) -> Self {
    let contents = contents.to_vec();
    let mut buf = PaddedBuf::new(contents.len());
    buf.0.extend(contents);
    Self {
      source: BufferSource::File(PagedFile {
        backing: None,
        buf,
        at_eof: true,
        tailing: false,
      }),
      line_offsets: Vec::new(),
      scanned: 0,
    }
  }
}

#[cfg(target_os = "linux")]
fn hugepage_advise(buf: &mut PaddedBuf) {
  use rustix::mm::{Advice, madvise};

  let page_size = rustix::param::page_size();
  let start = buf.0.as_mut_ptr();
  let offset = start.align_offset(page_size);
  let len = buf.0.capacity().saturating_sub(offset) & !(page_size - 1);
  if len > 0 {
    // SAFETY: `len` is page-aligned and within `buf`'s capacity.
    let _ = unsafe { madvise(start.add(offset).cast(), len, Advice::LinuxHugepage) };
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn buffer_from(contents: &[u8]) -> Buffer {
    Buffer::from_bytes(contents)
  }

  #[test]
  fn indexing_through_line_makes_it_readable() {
    let mut buf = buffer_from(b"hello\nworld\n");
    buf.index_till_line(1);
    assert_eq!(buf.line_bytes(0), Some(&b"hello"[..]));
    assert_eq!(buf.line_bytes(1), Some(&b"world"[..]));
    assert_eq!(buf.line_bytes(2), None);
    assert_eq!(buf.line_count(), 2);
  }

  #[test]
  fn unterminated_last_line_readable() {
    let mut buf = buffer_from(b"a\nb\nc");
    buf.index_till_line(2);
    assert_eq!(buf.line_bytes(0), Some(&b"a"[..]));
    assert_eq!(buf.line_bytes(1), Some(&b"b"[..]));
    assert_eq!(buf.line_bytes(2), Some(&b"c"[..]));
    assert_eq!(buf.line_count(), 3);
  }

  #[test]
  fn stream_source_indexing_and_reading() {
    let (data_tx, data_rx) = mpsc::sync_channel(2);
    let (vec_tx, vec_rx) = mpsc::sync_channel(2);
    let mut buf = Buffer {
      source: BufferSource::Stream(StreamBuffer {
        data: Vec::new(),
        stream: Some(StdinStream { data_rx, vec_tx }),
        waker: Arc::default(),
      }),
      line_offsets: Vec::new(),
      scanned: 0,
    };

    assert!(buf.is_streaming());
    assert!(!buf.is_fully_indexed());

    data_tx.send(Ok(b"line 1\nline 2\n".to_vec())).unwrap();
    assert!(buf.read_streaming().unwrap().got_data);
    buf.index_till_line(1);
    assert_eq!(buf.line_bytes(0), Some(&b"line 1"[..]));
    assert_eq!(buf.line_bytes(1), Some(&b"line 2"[..]));

    // Recycled vector should be received back in vec_rx
    let recycled = vec_rx.try_recv().unwrap();
    assert_eq!(recycled.len(), 0);

    drop(data_tx);
    // EOF disconnect
    assert!(buf.read_streaming().unwrap().got_data);
    assert!(!buf.is_streaming());
    assert!(buf.is_fully_indexed());
    assert_eq!(buf.line_count(), 2);
  }

  #[test]
  fn blocks_tile_terminated_lines_without_gaps_or_overlap() {
    let long_line = [vec![b'x'; 100], b"\nshort\n".to_vec()].concat();
    let docs: [&[u8]; 6] = [
      b"",
      b"one\n",
      b"\n\n\n",
      b"a\nbb\nccc\ndddd\n",
      // the last line has no newline, so it is never part of a block
      b"one\ntwo\nthree",
      // a single line longer than any budget still has to be returned, or callers loop forever
      &long_line,
    ];

    for contents in docs {
      for budget in [0, 1, 2, 5, 64] {
        let mut buf = buffer_from(contents);
        let mut next = 0;
        let mut rebuilt = Vec::new();
        while let Some((lines, bytes)) = buf.block_bytes(next, budget) {
          assert_eq!(
            lines.start, next,
            "gap or overlap: {contents:?}, budget {budget}"
          );
          assert!(
            lines.end > lines.start,
            "no progress: {contents:?}, budget {budget}"
          );
          rebuilt.extend_from_slice(bytes);
          next = lines.end;
        }

        // together the blocks are everything up to the last newline, and nothing after it
        let terminated = contents
          .iter()
          .rposition(|&b| b == b'\n')
          .map_or(0, |at| at + 1);
        assert_eq!(
          rebuilt.as_slice(),
          contents.get(..terminated).unwrap_or_default(),
          "{contents:?}, budget {budget}"
        );
      }
    }
  }

  fn temp_file(name: &str, contents: &[u8]) -> PathBuf {
    let path = std::env::temp_dir().join(format!("page-test-{}-{name}", std::process::id()));
    std::fs::write(&path, contents).unwrap();
    path
  }

  fn numbered_lines(count: usize) -> Vec<u8> {
    (0..count).fold(Vec::new(), |mut out, n| {
      out.extend_from_slice(format!("line {n}\n").as_bytes());
      out
    })
  }

  #[test]
  fn file_read_only_as_deep_as_needed() {
    let data = numbered_lines(400_000);
    let path = temp_file("lazy", &data);
    let mut buf = Buffer::load(&Input::Path(path.clone())).unwrap();

    buf.index_till_line(0);
    assert_eq!(buf.line_bytes(0), Some(&b"line 0"[..]));
    assert!(
      buf.source.len() < data.len(),
      "read the whole file for line 0"
    );
    assert!(!buf.is_fully_indexed());

    buf.index_till_line(usize::MAX);
    assert!(buf.is_fully_indexed());
    assert_eq!(buf.source.len(), data.len());
    assert_eq!(buf.line_count(), 400_000);
    assert_eq!(buf.line_bytes(399_999), Some(&b"line 399999"[..]));
    std::fs::remove_file(path).ok();
  }

  #[test]
  fn file_tail_without_newline_is_line_across_chunks() {
    let mut data = numbered_lines(20_000);
    data.extend_from_slice(b"no newline at the end");
    let path = temp_file("tail", &data);
    let mut buf = Buffer::load(&Input::Path(path.clone())).unwrap();

    buf.index_till_line(usize::MAX);
    assert_eq!(buf.line_count(), 20_001);
    assert_eq!(buf.line_bytes(20_000), Some(&b"no newline at the end"[..]));
    std::fs::remove_file(path).ok();
  }

  #[test]
  fn small_file_complete_after_open() {
    let path = temp_file("small", b"a\nb");
    let mut buf = Buffer::load(&Input::Path(path.clone())).unwrap();
    buf.index_till_line(usize::MAX);
    assert!(buf.is_fully_indexed());
    assert_eq!(buf.line_count(), 2);
    std::fs::remove_file(path).ok();
  }

  #[test]
  fn tailed_file_gets_new_data() {
    use std::io::Write;
    let path = temp_file("tail-grow", b"a\nb");
    let mut buf = Buffer::load(&Input::Path(path.clone())).unwrap();
    buf.index_till_line(usize::MAX);
    assert!(buf.is_fully_indexed());
    assert_eq!(buf.line_count(), 2); // "b" is a line only because the file ended

    buf.set_tailing(true);
    assert!(buf.can_grow());
    assert!(!buf.is_fully_indexed());
    assert_eq!(buf.line_count(), 1); // "b" may still change

    let mut file = std::fs::OpenOptions::new()
      .append(true)
      .open(&path)
      .unwrap();
    file.write_all(b"c\nd\n").unwrap();
    assert!(buf.read_streaming().unwrap().got_data);
    buf.index_till_line(usize::MAX);
    assert_eq!(buf.line_bytes(1), Some(&b"bc"[..]));
    assert_eq!(buf.line_count(), 3);
    assert!(!buf.read_streaming().unwrap().got_data);
    assert!(!buf.at_eof());

    buf.set_tailing(false);
    assert!(!buf.read_streaming().unwrap().got_data);
    assert!(buf.at_eof());
    assert!(buf.is_fully_indexed());
    std::fs::remove_file(path).ok();
  }

  fn tailed(name: &str, contents: &[u8]) -> (Buffer, PathBuf) {
    let path = temp_file(name, contents);
    let mut buf = Buffer::load(&Input::Path(path.clone())).unwrap();
    buf.index_till_line(usize::MAX);
    buf.set_tailing(true);
    (buf, path)
  }

  #[test]
  fn tailed_file_untouched_never_reset() {
    let (mut buf, path) = tailed("rot-none", &numbered_lines(10));
    for _ in 0..3 {
      buf.read_streaming().unwrap();
    }
    assert_eq!(buf.line_count(), 10);
    std::fs::remove_file(path).ok();
  }

  #[test]
  fn truncated_file_resets_buffer() {
    let (mut buf, path) = tailed("rot-trunc", &numbered_lines(10));
    std::fs::OpenOptions::new()
      .write(true)
      .open(&path)
      .unwrap()
      .set_len(0)
      .unwrap();
    buf.read_streaming().unwrap();
    assert_eq!(buf.line_count(), 0);
    std::fs::remove_file(path).ok();
  }

  #[test]
  fn truncation_ignored_when_not_tailing() {
    let (mut buf, path) = tailed("rot-off", &numbered_lines(10));
    buf.set_tailing(false);
    std::fs::write(&path, b"").unwrap();
    buf.read_streaming().unwrap();
    std::fs::remove_file(path).ok();
  }

  #[cfg(unix)]
  #[test]
  fn replaced_file_reopened() {
    let (mut buf, path) = tailed("rot-replace", &numbered_lines(10));
    let old = path.with_extension("old");
    std::fs::rename(&path, &old).unwrap();
    std::fs::write(&path, b"fresh 0\nfresh 1\nfresh 2\nfresh 3\nfresh 4\nfresh 5\nfresh 6\nfresh 7\nfresh 8\nfresh 9\nfresh 10\n").unwrap();

    assert!(buf.read_streaming().unwrap().got_data);
    buf.index_till_line(usize::MAX);
    assert_eq!(buf.line_bytes(0), Some(&b"fresh 0"[..]));
    assert_eq!(buf.line_count(), 11);

    // and it keeps following the new file
    let mut file = std::fs::OpenOptions::new()
      .append(true)
      .open(&path)
      .unwrap();
    std::io::Write::write_all(&mut file, b"fresh 11\n").unwrap();
    assert!(buf.read_streaming().unwrap().got_data);
    buf.index_till_line(usize::MAX);
    assert_eq!(buf.line_count(), 12);
    std::fs::remove_file(path).ok();
    std::fs::remove_file(old).ok();
  }

  #[cfg(unix)]
  #[test]
  fn missing_path_keeps_old_file_until_it_returns() {
    let (mut buf, path) = tailed("rot-missing", &numbered_lines(10));
    let old = path.with_extension("old");
    std::fs::rename(&path, &old).unwrap();

    buf.read_streaming().unwrap();
    assert_eq!(buf.line_count(), 10);

    std::fs::write(&path, b"new\n").unwrap();
    buf.read_streaming().unwrap();
    buf.index_till_line(usize::MAX);
    assert_eq!(buf.line_bytes(0), Some(&b"new"[..]));
    std::fs::remove_file(path).ok();
    std::fs::remove_file(old).ok();
  }
}
