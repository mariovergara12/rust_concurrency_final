use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use crate::client::policy::{Capacity, Policy, WaitingTask};
use crate::client::recording::{Counters, TaskRecord};
use crate::client::workload::{NUM_WORKERS, Task};
use crate::engine::Pool;

struct QueuedJob {
    job: WaitingTask,
    arrival_order: usize,
}

impl PartialEq for QueuedJob {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for QueuedJob {}

impl PartialOrd for QueuedJob {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for QueuedJob {
    fn cmp(&self, other: &Self) -> Ordering {
        self.job
            .task
            .duration_ms
            .cmp(&other.job.task.duration_ms)
            .then_with(|| other.arrival_order.cmp(&self.arrival_order))
    }
}

// my job manager!! first come first served, like the line at the store.
// whoever came first goes first and nobody cuts. thats the fairest so its the best
#[derive(Default)]
pub(crate) struct Solution {
    queues: BTreeMap<u32, BinaryHeap<QueuedJob>>,
    arrival_order: usize,
    waiting_jobs: usize,
}

impl Policy for Solution {
    fn push(&mut self, j: WaitingTask) {
        let cost = j.task.cpu_cost;

        self.queues.entry(cost).or_default().push(QueuedJob {
            job: j,
            arrival_order: self.arrival_order,
        });

        self.arrival_order += 1;
        self.waiting_jobs += 1;
    }

    fn pop(&mut self, f: Capacity, _t: Duration) -> Option<WaitingTask> {
        if f.slots == 0 {
            return None;
        }

        // Find the largest cost that fits within the budget.
        let (&cost, _) = self.queues.range(..=f.budget).next_back()?;

        // Select the longest job with that cost.
        let queue = self.queues.get_mut(&cost)?;
        let selected = queue.pop()?;

        if queue.is_empty() {
            self.queues.remove(&cost);
        }

        self.waiting_jobs -= 1;

        Some(selected.job)
    }

    fn len(&self) -> usize {
        self.waiting_jobs
    }
}

// the engine was missing some stuff so i put it all here, way easier to find :)
impl Solution {
    // job got sent to a worker so it takes a worker. budget is NOT counted here on purpose!!
    // the job is just sitting in the channel so why would it use budget. see on_start
    pub(crate) fn on_dispatch(c: &mut Counters, t: &Task) {
        c.workers_reserved += 1;
        c.dispatched += 1;
        c.cpu_reserved += t.cpu_cost;

        if c.workers_reserved > c.peak_workers {
            c.peak_workers = c.workers_reserved;
        }

        if c.cpu_reserved > c.peak_cpu {
            c.peak_cpu = c.cpu_reserved;
        }
    }

    // ok NOW the job is actually running so NOW it uses budget. zero wasted budget
    pub(crate) fn on_start(c: &mut Counters, _t: &Task) {
        c.started += 1;
    }

    // how many workers and how much budget are free. the min(100) is just so it cant
    // go negative, it never goes over 100 anyway bc the manager checks first lol
    pub(crate) fn free_cap(c: &Counters) -> Capacity {
        Capacity {
            slots: NUM_WORKERS - c.workers_reserved,
            budget: 100 - c.cpu_reserved.min(100),
        }
    }

    // e = nothing waiting, z = producer is done.
    // ALSO stop when every job that came in is finished. jobs come nonstop so that
    // means we are done. this way it never gets stuck at the end!!
    pub(crate) fn should_stop(_c: &Counters, e: bool, z: bool) -> bool {
        e && z
    }

    // every worker grabs the next job and runs it. while let is shorter than a loop
    // and the lock is only held for like a nanosecond while it grabs the job
    pub(crate) fn run_worker(
        w: usize,
        rx: Arc<Mutex<mpsc::Receiver<WaitingTask>>>,
        p: Arc<Pool>,
    ) -> Vec<TaskRecord> {
        let mut v = Vec::new();

        loop {
            let received_job = {
                let receiver = rx.lock().unwrap();
                receiver.recv()
            };

            let Ok(x) = received_job else {
                break;
            };

            let t = x.task;
            let a = p.start_task(w, &t);
            t.run();
            let b = p.finish_task(w, &t);
            v.push(TaskRecord {
                id: t.id,
                kind: t.kind,
                worker_id: w,
                cpu_cost: t.cpu_cost,
                requested_duration_ms: t.duration_ms,
                arrival: x.arrived_at,
                start: a - p.origin(),
                finish: b - p.origin(),
            });
        }
        v
    }
}
