# CYCLES

Each cycle: what was wrong (or slow), why, what changed, how it was checked.
All changes are in `src/solution.rs` and `src/tests.rs`.

## Cycle 1: only one worker was running

**Symptom.** Jobs ran one after another even with 8 worker threads.

**Cause.** In `run_worker` the loop was `while let Ok(x) = rx.lock().unwrap().recv() { ... }`.
The lock guard made in the `while let` line lives until the end of the loop body,
so a worker kept the channel lock while it ran the whole job. The other 7 workers
were stuck waiting for the lock.

**Fix.** Take the job in its own statement, `let next = rx.lock().unwrap().recv();`,
so the lock is released right away, and then run the job without the lock.

**Test.** `workers_really_run_at_the_same_time`: 8 jobs of 100 ms that arrive together
must finish in under 400 ms (one at a time they would take 800 ms).

**Commit.** Release the channel lock before running a job so workers run in parallel

## Cycle 2: budget went over 100

**Symptom.** With many jobs at once, more than 100 budget units were in use.

**Cause.** `on_dispatch` reserved the worker slot but not the budget; the budget was
only added in `on_start`. Jobs waiting in the channel used no budget, so `free_cap`
said there was budget left and the manager kept sending jobs. When they started,
the total went over 100. `free_cap` also used `.min(100)`, which hid the problem.
CLIENT.md says a job reserves its cost from dispatch until it finishes.

**Fix.** Reserve the cost (and update `peak_cpu`) in `on_dispatch`. `on_start` only
counts started jobs. `free_cap` uses `CPU_BUDGET - cpu_reserved`.

**Test.** `budget_stays_under_limit_with_mixed_burst`: 40 mixed jobs (cost 10 and 35)
at once. Checks `peak_cpu`, every monitor sample, and the real overlap of the run
times from the task records. The client tests `cpu_budget_limits_expensive_tasks`
also pass now.

**Commit.** Reserve a job's budget when it is dispatched, not when it starts

## Cycle 3: jobs stopped after a quiet pause

**Symptom.** If there was a gap between arrivals, jobs that came after the gap never ran.

**Cause.** `should_stop` also stopped when `completed == arrived`. During a pause
everything that arrived so far is done, so the manager quit early, and the producer
was stopped too. CLIENT.md says the manager stops only when arrivals are closed and
nothing is waiting.

**Fix.** `should_stop` returns `nothing_waiting && arrivals_closed`.

**Test.** `keeps_working_after_a_quiet_pause`: one job at 0 ms and one at 300 ms;
both must finish. The client tests `producer_follows_a_scheduled_arrival_time` and
`workers_accept_tasks_when_arrivals_are_slower_than_processing` pass now.

**Commit.** Keep the manager running through quiet pauses until arrivals close

After cycles 1 to 3, `cargo test --all-targets` passes. With the same
first come first served policy the run is the same speed as `Baseline`:

| Run | Baseline | Solution | Time saved |
| --- | --- | --- | --- |
| FIFO after fixes | 42.566 s | 42.560 s | +0.01% |

## Cycle 4: faster policy

**Problem.** First come first served blocks everyone when the front job does not fit.
Cpu jobs cost 35, so only 2 fit in the budget of 100 at once. With FIFO, when a Cpu job
is at the front and there is less than 35 free, all the Io jobs behind it wait even if
they fit, so workers and budget sit unused.

**Idea.** The budget is the real limit. Cpu jobs are the hard ones to fit, so start them
first and use the Io jobs to fill what is left:

- Jobs go into two lines: `big` (cost more than `CPU_BUDGET / NUM_WORKERS`, so the Cpu
  jobs) and `small` (the Io jobs). Each line is first come first served.
- `pop` sends the oldest big job if it fits.
- If not, it sends the oldest small job, but only when there is no room for another big
  job anyway (2 big jobs running). If only 0 or 1 big jobs are running, small jobs wait a
  moment so the budget frees up for the next big job. Without this, Io jobs keep taking
  every 10 units that free up and the Cpu jobs wait until the end, when only 2 can run.
- The number of big jobs running is worked out from the free slots and free budget.

The best case is about 2 Cpu + 3 Io jobs running (70 + 30 = 100 budget) the whole time.

**Tests.**
- `big_job_goes_first_when_it_fits`
- `small_job_fills_the_gap_when_two_big_jobs_run`
- `small_jobs_wait_so_a_big_job_can_start`
- `jobs_of_the_same_size_keep_their_order`

**Results** (`cargo test --release compare_solution_with_baseline -- --ignored --nocapture`,
each run makes a new random workload):

| Run | Baseline | Solution | Time saved |
| --- | --- | --- | --- |
| 1 | 39.736 s | 37.073 s | +6.70% |
| 2 | 38.963 s | 36.128 s | +7.28% |

**Commit.** Dispatch big jobs first and let small jobs fill the leftover budget

## Cycle 5: tried and dropped

**Idea.** Inside each line, send the longest job first so short jobs are left for the end.

**Result.** 38.064 s vs 35.632 s, +6.39%. Not better than cycle 4 (the workload is
random each run, so the difference is noise) and the code is more complicated, so it was
not kept.
