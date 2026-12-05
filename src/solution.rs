use std::collections::VecDeque;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use crate::client::policy::{Capacity, Policy, WaitingTask};
use crate::client::recording::{Counters, TaskRecord};
use crate::client::workload::{CPU_BUDGET, NUM_WORKERS, Task};
use crate::engine::Pool;

#[derive(Default)]
pub(crate) struct Solution {
    big: VecDeque<WaitingTask>,
    small: VecDeque<WaitingTask>,
}

impl Policy for Solution {
    fn push(&mut self, job: WaitingTask) {
        if Solution::is_big(&job) {
            self.big.push_back(job);
        } else {
            self.small.push_back(job);
        }
    }

    fn pop(&mut self, free: Capacity, _now: Duration) -> Option<WaitingTask> {
        if let Some(job) = self.big.front() {
            if free.fits(job) {
                return self.big.pop_front();
            }
        }

        let small_fits = match self.small.front() {
            Some(job) => free.fits(job),
            None => false,
        };
        if !small_fits {
            return None;
        }
        if self.room_for_another_big(free) {
            return None;
        }
        self.small.pop_front()
    }

    fn len(&self) -> usize {
        self.big.len() + self.small.len()
    }
}

impl Solution {
    fn is_big(job: &WaitingTask) -> bool {
        job.task.cpu_cost > CPU_BUDGET / NUM_WORKERS as u32
    }

    fn room_for_another_big(&self, free: Capacity) -> bool {
        let big_cost = match self.big.front() {
            Some(job) => job.task.cpu_cost,
            None => return false,
        };
        let small_cost = match self.small.front() {
            Some(job) => job.task.cpu_cost,
            None => return false,
        };

        let used_slots = (NUM_WORKERS - free.slots) as u32;
        let used_budget = CPU_BUDGET - free.budget;
        let extra_budget = used_budget.saturating_sub(used_slots * small_cost);
        let big_running = extra_budget / (big_cost - small_cost);

        (big_running + 1) * big_cost <= CPU_BUDGET
    }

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

    pub(crate) fn should_stop(_c: &Counters, nothing_waiting: bool, arrivals_closed: bool) -> bool {
        nothing_waiting && arrivals_closed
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
