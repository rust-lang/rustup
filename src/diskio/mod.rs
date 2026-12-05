/// Disk IO abstraction for rustup.
///
/// This exists to facilitate high performance extraction even though OS's are
/// imperfect beasts. For detailed design notes see the module source.
//
// When performing IO we have a choice:
// - perform some IO in this thread
// - dispatch some or all IO to another thread
// known tradeoffs:
// NFS: network latency incurred on create, chmod, close calls
// WSLv1: Defender latency incurred on close calls; mutex shared with create calls
// Windows: Defender latency incurred on close calls
// Unix: limited open file count
// Defender : CPU limited, so more service points than cores brings no gain.
// Some machines: IO limited, more service points than cores brings more efficient
// Hello world footprint ~350MB, so around 400MB to install is considered ok.
// IO utilisation.
// All systems: dispatching to a thread has some overhead.
// Basic idea then is a locally measured congestion control problem.
// Underlying system has two
// dimensions - how much work we have queued, and how much work we execute
// at once. Queued work is both memory footprint, and unless each executor
// is performing complex logic, potentially concurrent work.
// Single core machines - thread anyway, they probably don't have SSDs?
// How many service points? Blocking latency due to networks and disks
// is independent of CPU: more threads will garner more throughput up
// to actual resource service capability.
// so:
// a) measure time around each IO op from dispatch to completion.
// b) create more threads than CPUs - 2x for now (because threadpool
//    doesn't allow creating dynamically), with very shallow stacks
//    (say 1MB)
// c) keep adding work while the P95? P80? of completion stays the same
//    when pNN starts to increase either (i) we've saturated the system
//    or (ii) other work coming in has saturated the system or (iii) this
//    sort of work is a lot harder to complete. We use NN<100 to avoid
//    having jitter throttle us inappropriately. We use a high NN to
//    avoid making the system perform poorly for the user / other users
//    on shared components. Perhaps time-to-completion should be scaled by size.
// d) if we have a lot of (iii) we should respond to it the same as (i), so
//    lets reduce this to (i) and (ii). Being unable to tell the difference
//    between load we created and others, we have to throttle back when
//    the system saturates. Our most throttled position will be one service
//    worker: dispatch IO, extract the next text, wait for IO completion,
//    repeat.
// e) scaling up and down: TCP's lessons here are pretty good. So exponential
//    up - single thread and measure. two, 4 etc. When Pnn goes bad back off
//    for a time and then try again with linear increase (it could be case (ii)
//    - lots of room to experiment here; working with a time based approach is important
//    as that is the only way we can detect saturation: we are not facing
//    loss or errors in this model.
// f) data gathering: record (name, bytes, start, duration)
//    write to disk afterwards as a csv file?
use std::{
    fmt::Debug,
    fs::OpenOptions,
    io::{self, Write},
    ops::{Deref, DerefMut},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

use anyhow::anyhow;
use tracing::{debug, error, trace, warn};

use crate::{
    diskio::immediate::{FileState, IncrementalFileWriter},
    process::IoThreadCount,
    utils::units::Size,
};

mod immediate;
#[cfg(test)]
mod test;
mod threaded;
use threaded::PoolReference;

/// Carries the implementation specific data for complete file transfers into the executor.
#[derive(Debug)]
pub(crate) enum FileBuffer {
    Immediate(Vec<u8>),
    // A reference to the object in the pool, and a handle to write to it
    Threaded(PoolReference),
}

impl FileBuffer {
    /// Allows the buffer's space to be reused when the last reference to it is dropped.
    fn clear(&mut self) {
        if let Self::Threaded(contents) = self {
            contents.clear()
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Immediate(vec) => vec.len(),
            Self::Threaded(PoolReference::Owned(owned, _)) => owned.len(),
            Self::Threaded(PoolReference::Mut(mutable, _)) => mutable.len(),
        }
    }

    pub(super) fn finished(self) -> Self {
        match self {
            Self::Threaded(PoolReference::Mut(mutable, pool)) => {
                Self::Threaded(PoolReference::Owned(mutable.downgrade(), pool))
            }
            _ => self,
        }
    }
}

impl Deref for FileBuffer {
    type Target = Vec<u8>;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Immediate(vec) => vec,
            Self::Threaded(PoolReference::Owned(owned, _)) => owned,
            Self::Threaded(PoolReference::Mut(mutable, _)) => mutable,
        }
    }
}

impl DerefMut for FileBuffer {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            Self::Immediate(vec) => vec,
            Self::Threaded(PoolReference::Owned(_, _)) => {
                unimplemented!()
            }
            Self::Threaded(PoolReference::Mut(mutable, _)) => mutable,
        }
    }
}

pub(super) const IO_CHUNK_SIZE: usize = 16_777_216;

/// Carries the implementation specific channel data into the executor.
#[derive(Debug)]
pub(crate) enum IncrementalFile {
    ImmediateReceiver,
    ThreadedReceiver(Receiver<FileBuffer>),
}

// The basic idea is that in single threaded mode we get this pattern:
// package budget io-layer
// +<-claim->
// +-submit--------+ | write
// +-complete------+
// +<reclaim>
// .. loop ..
// In thread mode with lots of memory we want the following:
// +<-claim->
// +-submit--------+
// +<-claim->
// +-submit--------+
// .. loop .. | writes
// +-complete------+
// +<reclaim>
// +-complete------+
// +<reclaim>
// In thread mode with limited memory we want the following:
// +<-claim->
// +-submit--------+
// +<-claim->
// +-submit--------+
// .. loop up to budget .. | writes
// +-complete------+
// +<reclaim>
// +<-claim->
// +-submit--------+
// .. loop etc ..
//
// lastly we want pending IOs such as directory creation to be able to complete in the same way, so a chunk completion
// needs to be able to report back in the same fashion; folding it into the same enum will make the driver code easier to write.
//
// The implementation is done via a pair of MPSC channels. One to send data to write. In
// the immediate model, acknowledgements are sent after doing the write immediately. In the threaded model,
// acknowledgements are sent after the write completes in the thread pool handler. In the packages code the inner that
// handles iops and continues processing incremental mode files handles the connection between the acks and the budget.
// Error reporting is passed through the regular completion port, to avoid creating a new special case.

/// What kind of IO operation to perform
#[derive(Debug)]
pub(crate) enum Kind {
    Directory,
    File(FileBuffer),
    IncrementalFile(IncrementalFile),
}

/// The details of the IO operation
#[derive(Debug)]
pub(super) struct Item {
    /// The path to operate on
    pub(super) full_path: PathBuf,
    /// The operation to perform
    pub(super) kind: Kind,
    /// When the operation started
    start: Option<Instant>,
    /// Amount of time the operation took to finish
    finish: Option<Duration>,
    /// The result of the operation (could now be factored into CompletedIO...)
    pub(super) result: io::Result<()>,
    /// The mode to apply
    mode: u32,
}

#[derive(Debug)]
pub(super) enum CompletedIo {
    /// A submitted Item has completed
    Item(Item),
    /// An IncrementalFile has completed a single chunk
    #[allow(dead_code)] // chunk size only used in test code
    Chunk(usize),
}

impl Item {
    pub(super) fn make_dir(full_path: PathBuf, mode: u32) -> Self {
        Self {
            full_path,
            kind: Kind::Directory,
            start: None,
            finish: None,
            result: Ok(()),
            mode,
        }
    }

    pub(super) fn write_file(full_path: PathBuf, mode: u32, content: FileBuffer) -> Self {
        Self {
            full_path,
            kind: Kind::File(content),
            start: None,
            finish: None,
            result: Ok(()),
            mode,
        }
    }

    pub(super) fn write_file_segmented(
        full_path: PathBuf,
        mode: u32,
        state: IncrementalFileState,
    ) -> anyhow::Result<(Self, Box<dyn ChunkWriter>)> {
        let (chunk_submit, content_callback) = state.incremental_file_channel(&full_path, mode)?;
        let result = Self {
            full_path,
            kind: Kind::IncrementalFile(content_callback),
            start: None,
            finish: None,
            result: Ok(()),
            mode,
        };
        Ok((result, chunk_submit))
    }
}

// This could be a boxed trait object perhaps... but since we're looking at
// rewriting this all into an aio layer anyway, and not looking at plugging
// different backends in at this time, it can keep.
/// Implementation specific state for incremental file writes. This effectively
/// just allows the immediate codepath to get access to the Arc referenced state
/// without holding a lifetime reference to the executor, as the threaded code
/// path is all message passing.
pub(super) enum IncrementalFileState {
    Threaded,
    Immediate(Arc<Mutex<Option<FileState>>>),
}

impl IncrementalFileState {
    /// Get a channel for submitting incremental file chunks to the executor
    fn incremental_file_channel(
        &self,
        path: &Path,
        mode: u32,
    ) -> anyhow::Result<(Box<dyn ChunkWriter>, IncrementalFile)> {
        match self {
            Self::Threaded => {
                let (tx, rx) = mpsc::channel::<FileBuffer>();
                Ok((Box::new(tx), IncrementalFile::ThreadedReceiver(rx)))
            }
            Self::Immediate(state) => Ok((
                Box::new(IncrementalFileWriter::new(path, mode, state.clone())?),
                IncrementalFile::ImmediateReceiver,
            )),
        }
    }
}

impl ChunkWriter for IncrementalFileWriter {
    fn submit(&mut self, chunk: FileBuffer) -> bool {
        self.chunk_submit(chunk)
    }
}

impl ChunkWriter for mpsc::Sender<FileBuffer> {
    fn submit(&mut self, chunk: FileBuffer) -> bool {
        self.send(chunk).is_ok()
    }
}

pub(crate) trait ChunkWriter {
    fn submit(&mut self, chunk: FileBuffer) -> bool;
}

/// Trait object for performing IO. At this point the overhead
/// of trait invocation is not a bottleneck, but if it becomes
/// one we could consider an enum variant based approach instead.
pub(super) trait Executor: Send {
    /// Perform a single operation.
    /// During overload situations previously queued items may
    /// need to be completed before the item is accepted:
    /// consume the returned iterator.
    fn execute(&self, mut item: Item) -> Box<dyn Iterator<Item = CompletedIo> + '_> {
        item.start = Some(Instant::now());
        self.dispatch(item)
    }

    /// Actually dispatch an operation.
    /// This is called by the default execute() implementation and
    /// should not be called directly.
    fn dispatch(&self, item: Item) -> Box<dyn Iterator<Item = CompletedIo> + '_>;

    /// Wrap up any pending operations and iterate over them.
    /// All operations submitted before the join will have been
    /// returned either through ready/complete or join once join
    /// returns.
    fn join(&mut self) -> Box<dyn Iterator<Item = CompletedIo> + '_>;

    /// Iterate over completed items.
    fn completed(&self) -> Box<dyn Iterator<Item = CompletedIo> + '_>;

    /// Get any state needed for incremental file processing
    fn incremental_file_state(&self) -> IncrementalFileState;

    /// Get a disk buffer E.g. this gets the right sized pool object for
    /// optimized situations, or just a malloc when optimisations are off etc
    /// etc.
    fn get_buffer(&mut self, len: usize) -> FileBuffer;

    /// Query the memory budget to see if a particular size buffer is available
    fn buffer_available(&self, len: usize) -> bool;

    #[cfg(test)]
    /// Query the memory budget to see how much of the buffer pool is in use
    fn buffer_used(&self) -> usize;
}

/// Trivial single threaded IO to be used from executors.
/// (Crazy sophisticated ones can obviously ignore this)
fn perform<F: Fn(usize)>(item: &mut Item, chunk_complete_callback: F) {
    // directories: make them, TODO: register with the dir existence cache.
    // Files, write them.
    item.result = match &mut item.kind {
        Kind::Directory => create_dir(&item.full_path),
        Kind::File(contents) => {
            contents.clear();
            match contents {
                FileBuffer::Immediate(contents) => write_file(&item.full_path, contents, item.mode),
                FileBuffer::Threaded(contents) => write_file(&item.full_path, contents, item.mode),
            }
        }
        Kind::IncrementalFile(incremental_file) => write_file_incremental(
            &item.full_path,
            incremental_file,
            item.mode,
            chunk_complete_callback,
        ),
    };
    item.finish = item
        .start
        .map(|s| Instant::now().saturating_duration_since(s));
}

#[allow(unused_variables)]
fn write_file<P: AsRef<Path>, C: AsRef<[u8]>>(path: P, contents: C, mode: u32) -> io::Result<()> {
    let mut opts = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(mode);
    }
    let path = path.as_ref();
    let path_display = format!("{}", path.display());
    let mut f = {
        trace_scoped!("creat", "name": path_display);
        opts.write(true).create(true).truncate(true).open(path)?
    };
    let contents = contents.as_ref();
    let len = contents.len();
    {
        trace_scoped!("write", "name": path_display, "len": len);
        f.write_all(contents)?;
    }
    {
        trace_scoped!("close", "name:": path_display);
        drop(f);
    }
    Ok(())
}

#[allow(unused_variables)]
fn write_file_incremental<P: AsRef<Path>, F: Fn(usize)>(
    path: P,
    content_callback: &mut IncrementalFile,
    mode: u32,
    chunk_complete_callback: F,
) -> io::Result<()> {
    let mut opts = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(mode);
    }
    let path = path.as_ref();
    let path_display = format!("{}", path.display());
    let mut f = {
        trace_scoped!("creat", "name": path_display);
        opts.write(true).create(true).truncate(true).open(path)?
    };
    if let IncrementalFile::ThreadedReceiver(recv) = content_callback {
        loop {
            // We unwrap here because the documented only reason for recv to fail is a close by the sender, which is reading
            // from the tar file: a failed read there will propagate the error in the main thread directly.
            let contents = recv.recv().unwrap();
            let len = contents.len();
            // Length 0 vector is used for clean EOF signalling.
            if len == 0 {
                trace_scoped!("EOF_chunk", "name": path_display, "len": len);
                drop(contents);
                chunk_complete_callback(len);
                break;
            } else {
                trace_scoped!("write_segment", "name": path_display, "len": len);
                f.write_all(&contents)?;
                drop(contents);
                chunk_complete_callback(len);
            }
        }
    } else {
        unreachable!();
    }
    {
        trace_scoped!("close", "name:": path_display);
        drop(f);
    }
    Ok(())
}

fn create_dir<P: AsRef<Path>>(path: P) -> io::Result<()> {
    let path = path.as_ref();
    let path_display = format!("{}", path.display());
    trace_scoped!("create_dir", "name": path_display);
    std::fs::create_dir(path)
}

/// Get the executor for disk IO.
pub(super) fn get_executor<'a>(
    ram_budget: usize,
    thread_count: IoThreadCount,
) -> Box<dyn Executor + 'a> {
    // If this gets lots of use, consider exposing via the config file.
    let threads = effective_thread_count(ram_budget, thread_count);
    match threads {
        0 | 1 => Box::new(immediate::ImmediateUnpacker::default()),
        n => Box::new(threaded::Threaded::new(n, ram_budget)),
    }
}

fn effective_thread_count(ram_budget: usize, thread_count: IoThreadCount) -> usize {
    match thread_count {
        IoThreadCount::Default(n) if n > 1 && ram_budget < LOW_MEMORY_THRESHOLD => {
            debug!(
                "using single-threaded unpacking due to low memory (ram budget: {} < {} threshold), set RUSTUP_IO_THREADS to override",
                Size::new(ram_budget),
                Size::new(LOW_MEMORY_THRESHOLD),
            );
            1
        }
        IoThreadCount::Default(n) | IoThreadCount::UserSpecified(n) => n,
    }
}

pub(super) fn unpack_ram(io_chunk_size: usize, budget: Option<usize>) -> usize {
    const RAM_ALLOWANCE_FOR_RUSTUP_AND_BUFFERS: usize = 200 * 1024 * 1024;
    let minimum_ram = io_chunk_size * 2;

    let default_max_unpack_ram = match memory_limit() {
        Ok(effective)
            if effective as usize > minimum_ram + RAM_ALLOWANCE_FOR_RUSTUP_AND_BUFFERS =>
        {
            effective as usize - RAM_ALLOWANCE_FOR_RUSTUP_AND_BUFFERS
        }
        Ok(_) => minimum_ram,
        Err(e) => {
            error!("{:#}", anyhow!(e).context("can't determine memory limit"));
            minimum_ram
        }
    };

    let unpack_ram = match budget {
        Some(budget) => {
            if budget < minimum_ram {
                warn!(
                    "Ignoring RUSTUP_UNPACK_RAM ({}) less than minimum of {}.",
                    budget, minimum_ram
                );
                minimum_ram
            } else if budget > default_max_unpack_ram {
                warn!(
                    "Ignoring RUSTUP_UNPACK_RAM ({}) greater than detected available RAM of {}.",
                    budget, default_max_unpack_ram
                );
                default_max_unpack_ram
            } else {
                budget
            }
        }
        None => {
            if RAM_NOTICE_SHOWN.set(()).is_ok() {
                trace!(size = %Size::new(default_max_unpack_ram), "unpacking components in memory");
            }
            default_max_unpack_ram
        }
    };

    if minimum_ram > unpack_ram {
        panic!("RUSTUP_UNPACK_RAM must be larger than {minimum_ram}");
    } else {
        unpack_ram
    }
}

static RAM_NOTICE_SHOWN: OnceLock<()> = OnceLock::new();

/// Returns how much memory this process can use, in bytes.
///
/// This is the physical memory of the machine, capped by the memory limit of this process. On
/// Linux, only the memory that is available counts, as other processes are using the rest.
fn memory_limit() -> io::Result<u64> {
    cfg_select! {
        any(
            windows,
            target_os = "macos",
            target_os = "linux",
            target_os = "freebsd",
            target_os = "illumos",
            target_os = "solaris",
            target_os = "netbsd",
            target_os = "openbsd",
        ) => {
            let info = sys_info::mem_info().map_err(io::Error::other)?;
            let memory = cfg_select! {
                // `MemAvailable`, which `sys_info` has no equivalent of on most other targets.
                target_os = "linux" => info.avail,
                _ => info.total,
            } * 1024;
            Ok(match process_memory_limit()? {
                Some(limit) => Ord::min(memory, limit),
                None => memory,
            })
        }
        // `sys_info` does not support other targets.
        _ => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no system information on this platform",
        )),
    }
}

/// Returns the limit that the OS enforces on the memory of this process, in bytes.
///
/// This is the smaller of `RLIMIT_AS` and `RLIMIT_DATA` on Unix, and the per-process memory limit
/// of the job that this process is in on Windows.
#[allow(dead_code)] // not called on targets that `sys_info` does not support
fn process_memory_limit() -> io::Result<Option<u64>> {
    cfg_select! {
        // OpenBSD has no `RLIMIT_AS`.
        target_os = "openbsd" => Ok(None),
        unix => {
            let mut limit = None;
            for resource in [libc::RLIMIT_AS, libc::RLIMIT_DATA] {
                let mut rlimit = libc::rlimit {
                    rlim_cur: 0,
                    rlim_max: 0,
                };
                // SAFETY: `rlimit` is valid for `getrlimit()` to write to.
                if unsafe { libc::getrlimit(resource, &mut rlimit) } != 0 {
                    return Err(io::Error::last_os_error());
                }
                if rlimit.rlim_cur != libc::RLIM_INFINITY {
                    // `rlim_t` is not `u64` on every target.
                    #[allow(clippy::unnecessary_cast)]
                    let current = rlimit.rlim_cur as u64;
                    limit = Some(match limit {
                        Some(limit) => Ord::min(limit, current),
                        None => current,
                    });
                }
            }
            Ok(limit)
        }
        windows => {
            use std::ptr;

            use crate::bindings::{
                GetCurrentProcess, IsProcessInJob, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
                JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
                QueryInformationJobObject,
            };

            let mut in_job = 0;
            // SAFETY: A null job handle tests against any job, and `in_job` is writable.
            if unsafe { IsProcessInJob(GetCurrentProcess(), ptr::null_mut(), &mut in_job) } == 0 {
                return Err(io::Error::last_os_error());
            }
            if in_job == 0 {
                return Ok(None);
            }

            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            // SAFETY: A null job handle queries the job of this process, and `info` is writable
            // for the size that is passed along with it.
            if unsafe {
                QueryInformationJobObject(
                    ptr::null_mut(),
                    JobObjectExtendedLimitInformation,
                    (&raw mut info).cast(),
                    size_of_val(&info) as u32,
                    ptr::null_mut(),
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }

            let flags = info.BasicLimitInformation.LimitFlags;
            Ok(match flags & JOB_OBJECT_LIMIT_PROCESS_MEMORY as u32 {
                0 => None,
                _ => Some(info.ProcessMemoryLimit as u64),
            })
        }
    }
}

/// The Threaded executor uses substantially more memory than its ram_budget
/// accounts for (pool overhead, sharded_slab metadata, multiple in-flight
/// operations, thread stacks, allocator fragmentation). On systems where the
/// ram_budget is under this threshold, fall back to single-threaded unpacking
/// which peaks at ~110MB.
/// See https://github.com/rust-lang/rustup/issues/3125
const LOW_MEMORY_THRESHOLD: usize = 512 * 1024 * 1024;
