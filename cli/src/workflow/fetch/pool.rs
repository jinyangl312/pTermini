use super::{BATCH, BatchResult, Failure, Request, fetch_batch};
use crate::Result;
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

const WORKERS: usize = 4;
const RETRIES: u32 = 3;
const MAX_WAIT: u64 = 120;

#[derive(Clone, Copy)]
struct Job {
    index: usize,
    retries: u32,
}

struct Reply {
    slot: usize,
    job: Job,
    result: BatchResult,
}

struct Progress<'a> {
    log: &'a mut dyn Write,
    stderr: &'a mut dyn Write,
    terminal: bool,
    width: usize,
}

impl Progress<'_> {
    fn update(&mut self, completed: usize, total: usize) -> Result<()> {
        let message = format!("Fetching UniProt batch {completed}/{total} from rest.uniprot.org");
        writeln!(self.log, "{message}")?;
        if self.terminal {
            self.width = self.width.max(message.len());
            write!(self.stderr, "\r{message:<width$}", width = self.width)?;
        } else {
            writeln!(self.stderr, "{message}")?;
        }
        self.stderr.flush()?;
        Ok(())
    }
}

impl Drop for Progress<'_> {
    fn drop(&mut self) {
        if self.terminal && self.width != 0 {
            let _ = writeln!(self.stderr);
            let _ = self.stderr.flush();
        }
    }
}

pub(super) fn collect(
    ids: &[&str],
    request: &Request<'_>,
    log: &mut dyn Write,
    stderr: &mut dyn Write,
    terminal: bool,
) -> Result<Vec<u8>> {
    let total = ids.len().div_ceil(BATCH);
    let mut progress = Progress {
        log,
        stderr,
        terminal,
        width: 0,
    };
    progress.update(0, total)?;
    thread::scope(|scope| {
        let (events, replies) = mpsc::channel();
        let mut workers = Vec::new();
        for slot in 0..WORKERS.min(total) {
            let (sender, jobs) = mpsc::sync_channel::<Job>(1);
            workers.push(sender);
            let events = events.clone();
            thread::Builder::new().spawn_scoped(scope, move || {
                while let Ok(job) = jobs.recv() {
                    let result = catch_unwind(AssertUnwindSafe(|| {
                        let start = job.index * BATCH;
                        fetch_batch(&ids[start..(start + BATCH).min(ids.len())], request)
                    }))
                    .unwrap_or_else(|_| Err(Failure::Invalid("UniProt worker panicked".into())));
                    if events.send(Reply { slot, job, result }).is_err() {
                        break;
                    }
                }
            })?;
        }
        drop(events);
        dispatch(workers, replies, total, &mut progress)
    })
}

fn next_reply(
    workers: &[mpsc::SyncSender<Job>],
    replies: &mpsc::Receiver<Reply>,
    ready: &mut [Option<(Instant, Job)>],
    probe: Option<(usize, Instant)>,
) -> Result<Reply> {
    loop {
        if let Ok(reply) = replies.try_recv() {
            return Ok(reply);
        }
        let now = Instant::now();
        let mut wake = None;
        for (slot, pending) in ready.iter_mut().enumerate() {
            let Some((mut due, job)) = *pending else {
                continue;
            };
            if let Some((owner, resume)) = probe {
                if slot != owner {
                    continue;
                }
                due = due.max(resume);
            }
            if due <= now {
                workers[slot]
                    .send(job)
                    .map_err(|_| "UniProt worker stopped")?;
                *pending = None;
            } else {
                wake = Some(due.min(wake.unwrap_or(due)));
            }
        }
        let wait = wake.map_or(Duration::from_secs(90), |due| {
            due.saturating_duration_since(Instant::now())
        });
        match replies.recv_timeout(wait) {
            Ok(reply) => return Ok(reply),
            Err(RecvTimeoutError::Timeout) if wake.is_some() => continue,
            Err(RecvTimeoutError::Timeout) => return Err("UniProt worker did not respond".into()),
            Err(RecvTimeoutError::Disconnected) => return Err("UniProt workers stopped".into()),
        }
    }
}

fn dispatch(
    workers: Vec<mpsc::SyncSender<Job>>,
    replies: mpsc::Receiver<Reply>,
    total: usize,
    progress: &mut Progress<'_>,
) -> Result<Vec<u8>> {
    let mut remaining = (0..total).map(|index| Job { index, retries: 0 });
    let mut ready: Vec<_> = remaining
        .by_ref()
        .take(workers.len())
        .map(|job| Some((Instant::now(), job)))
        .collect();
    let mut probe: Option<(usize, Instant)> = None;
    let mut parts = vec![Vec::new(); total];
    let mut completed = 0;
    while completed < total {
        let Reply {
            slot,
            mut job,
            result,
        } = next_reply(&workers, &replies, &mut ready, probe)?;
        let label = format!("UniProt batch {}/{total}", job.index + 1);
        match result {
            Ok(part) => {
                if probe.is_some_and(|(owner, _)| owner == slot) {
                    probe = None;
                }
                parts[job.index] = part;
                completed += 1;
                writeln!(
                    progress.log,
                    "{label} completed on attempt {}",
                    job.retries + 1
                )?;
                progress.update(completed, total)?;
                ready[slot] = remaining.next().map(|job| (Instant::now(), job));
            }
            Err(error) => {
                let Some(seconds) = error.delay(job.retries).filter(|_| job.retries < RETRIES)
                else {
                    return Err(format!(
                        "{label} failed after {} attempt(s): {error}",
                        job.retries + 1
                    )
                    .into());
                };
                if seconds > MAX_WAIT {
                    let limit = format!("Retry-After {seconds}s exceeds {MAX_WAIT}s wait limit");
                    return Err(format!("{label} failed: {error}; {limit}").into());
                }
                job.retries += 1;
                let due = Instant::now() + Duration::from_secs(seconds);
                if matches!(error, Failure::Http(429, _)) {
                    let resume = probe.map_or(due, |(_, previous)| previous.max(due));
                    probe = Some((slot, resume));
                }
                writeln!(
                    progress.log,
                    "{label}: {error}; retry {}/{RETRIES} in {seconds}s",
                    job.retries
                )?;
                ready[slot] = Some((due, job));
            }
        }
    }
    let mut snapshot = b"{\"results\":[".to_vec();
    let mut empty = true;
    for part in parts.into_iter().filter(|part| !part.is_empty()) {
        if !empty {
            snapshot.push(b',');
        }
        snapshot.extend(part);
        empty = false;
    }
    if empty {
        return Err("UniProt returned no matching accessions; no annotations cached".into());
    }
    snapshot.extend_from_slice(b"]}");
    Ok(snapshot)
}
