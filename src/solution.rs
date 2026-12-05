use std::collections::VecDeque;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use crate::client::policy::{Capacity, Policy, WaitingTask};
use crate::client::recording::{Counters, TaskRecord};
use crate::client::workload::{CPU_BUDGET, NUM_WORKERS, Task};
use crate::engine::Pool;

#[derive(Default)]
pub(crate) struct Solution {
    q: VecDeque<WaitingTask>,
}

impl Policy for Solution {
    fn push(&mut self, j: WaitingTask) {
        self.q.push_back(j);
    }

    fn pop(&mut self, f: Capacity, _t: Duration) -> Option<WaitingTask> {
        if self.q.is_empty() {
            return None;
        }
        if f.fits(&self.q[0]) {
            return self.q.pop_front();
        }
        None
    }

    fn len(&self) -> usize {
        self.q.len()
    }
}

impl Solution {
    pub(crate) fn on_dispatch(c: &mut Counters, t: &Task) {
        c.dispatched += 1;
        c.workers_reserved += 1;
        c.cpu_reserved += t.cpu_cost;
        if c.workers_reserved > c.peak_workers {
            c.peak_workers = c.workers_reserved;
        }
        if c.cpu_reserved > c.peak_cpu {
            c.peak_cpu = c.cpu_reserved;
        }
    }

    pub(crate) fn on_start(c: &mut Counters, _t: &Task) {
        c.started += 1;
    }

    pub(crate) fn free_cap(c: &Counters) -> Capacity {
        Capacity {
            slots: NUM_WORKERS - c.workers_reserved,
            budget: CPU_BUDGET - c.cpu_reserved,
        }
    }

    pub(crate) fn should_stop(c: &Counters, e: bool, z: bool) -> bool {
        let d = c.completed > 0 && c.completed == c.arrived;
        e && (z || d)
    }

    pub(crate) fn run_worker(
        w: usize,
        rx: Arc<Mutex<mpsc::Receiver<WaitingTask>>>,
        p: Arc<Pool>,
    ) -> Vec<TaskRecord> {
        let mut v = Vec::new();
        loop {
            let next = rx.lock().unwrap().recv();
            let x = match next {
                Ok(x) => x,
                Err(_) => break,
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
