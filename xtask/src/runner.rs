//! Runs the QEMU cases: up to N at a time, then the timing-sensitive ones
//! alone (so CPU load from other cases can't make them flaky).
//!
//! Each case is a `Job` prepared up front (images built, arguments fixed).
//! Cases that use a fixed host port (compiled into a guest program) name it
//! as a lock; two cases holding the same lock never run at the same time.
//! Ports the harness chooses itself come from `port()`.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::CaseResult;

pub struct Job {
    pub name: String,
    /// Runs alone, after the parallel part.
    pub serial: bool,
    /// Named resources (fixed host ports) the case holds while it runs.
    pub locks: Vec<&'static str>,
    /// Image files the case boots; deleted once every case using one passed.
    pub images: Vec<PathBuf>,
    pub run: Box<dyn FnOnce() -> CaseResult + Send>,
}

/// A finished case: its result and how long it took.
pub struct Done {
    pub result: CaseResult,
    pub wall: Duration,
}

thread_local! {
    static CURRENT: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// The case the calling thread runs (timing labels).
pub fn current() -> String {
    CURRENT.with(|c| c.borrow().clone())
}

/// A free TCP and UDP port on 127.0.0.1, never handed out twice in a run.
pub fn port() -> u16 {
    static GIVEN: Mutex<Option<HashSet<u16>>> = Mutex::new(None);
    let mut given = GIVEN.lock().unwrap();
    let given = given.get_or_insert_with(HashSet::new);
    for _ in 0..200 {
        let Ok(l) = std::net::TcpListener::bind("127.0.0.1:0") else { continue };
        let Ok(p) = l.local_addr().map(|a| a.port()) else { continue };
        if given.contains(&p) || std::net::UdpSocket::bind(("127.0.0.1", p)).is_err() {
            continue;
        }
        given.insert(p);
        return p;
    }
    panic!("no free port on 127.0.0.1");
}

struct State {
    queue: Vec<Option<Job>>,
    held: HashSet<&'static str>,
    done: Vec<Option<Done>>,
    images: HashMap<PathBuf, (usize, bool)>,
    finished: usize,
    total: usize,
}

fn run_one(job: Job, n: usize, st: &Mutex<State>) -> (usize, Done, Vec<PathBuf>, Vec<&'static str>) {
    let Job { name, run, images, locks, .. } = job;
    CURRENT.with(|c| *c.borrow_mut() = name.clone());
    let t0 = Instant::now();
    // A panicking case is a failed case, not a dead runner.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
        .unwrap_or_else(|p| CaseResult { suite: "qemu", name: name.clone(), ok: false, detail: format!("harness panic: {}", p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()) });
    let wall = t0.elapsed();
    CURRENT.with(|c| c.borrow_mut().clear());
    let mut s = st.lock().unwrap();
    s.finished += 1;
    eprintln!("xtask: [{}/{}] {} {} ({:.1} s)", s.finished, s.total, if result.ok { "PASS" } else { "FAIL" }, result.name, wall.as_secs_f64());
    drop(s);
    (n, Done { result, wall }, images, locks)
}

fn finish(st: &mut State, n: usize, d: Done, images: Vec<PathBuf>, locks: Vec<&'static str>) {
    for l in locks {
        st.held.remove(l);
    }
    let ok = d.result.ok;
    for img in images {
        if let Some(e) = st.images.get_mut(&img) {
            e.0 -= 1;
            e.1 &= ok;
            if e.0 == 0 && e.1 {
                let _ = std::fs::remove_file(&img);
            }
        }
    }
    st.done[n] = Some(d);
}

/// Runs all jobs; results in the order of `jobs`. `parallel`: how many
/// non-serial jobs at once; of the jobs that may start, the one that took
/// longest last time (`durations`, seconds; unknown: 30) starts first.
/// Returns (results, wall time of the parallel part, of the serial part).
pub fn run(jobs: Vec<Job>, parallel: usize, durations: &HashMap<String, f64>) -> (Vec<Done>, Duration, Duration) {
    let est: Vec<f64> = jobs.iter().map(|j| durations.get(&j.name).copied().unwrap_or(30.0)).collect();
    let est = Arc::new(est);
    let total = jobs.len();
    let mut images: HashMap<PathBuf, (usize, bool)> = HashMap::new();
    for j in &jobs {
        for i in &j.images {
            images.entry(i.clone()).or_insert((0, true)).0 += 1;
        }
    }
    let serial: Vec<usize> = jobs.iter().enumerate().filter(|(_, j)| j.serial).map(|(i, _)| i).collect();
    let st = Arc::new((
        Mutex::new(State { queue: jobs.into_iter().map(Some).collect(), held: HashSet::new(), done: (0..total).map(|_| None).collect(), images, finished: 0, total }),
        Condvar::new(),
    ));

    let t_par = Instant::now();
    let workers: Vec<_> = (0..parallel.max(1))
        .map(|_| {
            let st = st.clone();
            let est = est.clone();
            std::thread::spawn(move || loop {
                let (lock, cv) = &*st;
                let job = {
                    let mut s = lock.lock().unwrap();
                    loop {
                        let pending = s.queue.iter().any(|j| j.as_ref().is_some_and(|j| !j.serial));
                        if !pending {
                            break None;
                        }
                        let pick = s
                            .queue
                            .iter()
                            .enumerate()
                            .filter(|(_, j)| j.as_ref().is_some_and(|j| !j.serial && j.locks.iter().all(|l| !s.held.contains(l))))
                            .max_by(|a, b| est[a.0].total_cmp(&est[b.0]).then(b.0.cmp(&a.0)))
                            .map(|(n, _)| n);
                        if let Some(n) = pick {
                            let job = s.queue[n].take().unwrap();
                            for l in &job.locks {
                                s.held.insert(l);
                            }
                            break Some((n, job));
                        }
                        s = cv.wait(s).unwrap();
                    }
                };
                let Some((n, job)) = job else { return };
                let (n, d, imgs, locks) = run_one(job, n, lock);
                finish(&mut lock.lock().unwrap(), n, d, imgs, locks);
                cv.notify_all();
            })
        })
        .collect();
    for w in workers {
        let _ = w.join();
    }
    let par = t_par.elapsed();

    let t_ser = Instant::now();
    for n in serial {
        let (lock, _) = &*st;
        let job = lock.lock().unwrap().queue[n].take().unwrap();
        let (n, d, imgs, locks) = run_one(job, n, lock);
        finish(&mut lock.lock().unwrap(), n, d, imgs, locks);
    }
    let ser = t_ser.elapsed();

    let (lock, _) = &*st;
    let done = std::mem::take(&mut lock.lock().unwrap().done);
    (done.into_iter().map(|d| d.expect("every job ran")).collect(), par, ser)
}
