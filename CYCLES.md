# Step 0

The first thing that felt off was the README. It says "it works!!" and that everything finished on their laptop, but right under that there's a list of people complaining, only 1 worker running even though there are 8 threads, the budget going over 100 even though the manager checks the budget first, and jobs stopping after a pause. Each excuse kind of made sense but not really. Like if it spawns 8 workers, why would it feel like only 1 is running? They even said "if there was a real bug it would crash or fail tests right??" which made me think the tests just weren't catching it. Also first come first served being "obviously the fastest" didn't sound right to me. So the problem I wanted to look closer at was the program finishes, but is it actually following the rules, and is it actually fast?

# Step 1

Basically this project is a job manager. Jobs show up over time and the manager has to send them to workers to get done. There are 1000 jobs, 8 workers and a budget of 100. Each job needs 1 worker and some of the budget while it's running. There are 2 kinds of jobs. Io jobs are about 70% of them and cost 10. Cpu jobs are about 30% and cost 35. Each job takes around 200 ms on average and a new one shows up about every 20 ms.

The client wrote most of the code (src/client, engine.rs and main.rs) and we are not supposed to touch that. Our part is in solution.rs. The main thing is the Policy with push and pop. push is called when a job shows up and pop is when the manager asks which job should go next. pop can only give back a job that fits in the free workers and budget, or None to wait. solution.rs also had some functions the engine uses, like counting the budget, deciding when the manager stops, and the worker loop.

The README said the program "works" but people were complaining about 3 things:
- it feels like only 1 worker is running
- the budget goes over 100 when a lot of jobs show up
- jobs stop running if there's a quiet pause

So the problem statement is to fix those 3 bugs so the manager follows the rules in CLIENT.md (never more than 8 workers or 100 budget, every job gets done, and it keeps going until all the jobs have arrived), and then make all 1000 jobs finish faster than the client's Baseline, which just runs jobs in the order they came in. I can only change solution.rs and tests.rs, and I have to add my own tests.

# Step 2

## Cycle 1

Attempt:
Before changing anything I ran the tests to see what was wrong. 10 passed, 7 failed and 1 was ignored. I also read the README and CLIENT.md to understand what the program is supposed to do.

Consultation:
The README talked about 3 problems: only 1 worker running, the budget going over 100, and jobs stopping after a pause. I started with the 1 worker problem. In run_worker the loop was while let Ok(x) = rx.lock().unwrap().recv(). I found out the lock stays on for the whole loop, so a worker kept the lock while it was running its job and the other 7 workers were just waiting.

Implementation:
I changed it to a normal loop and got the job on its own line so the lock is let go right away. Then I added a test where 8 jobs of 100 ms show up at the same time and they have to finish in under 400 ms. I wasn't really sure how to write a test for something like this, so I used AI for some guidance on the testing part and then looked at the tests that were already there to make mine. I got 11 passed, 7 failed, 1 ignored. My test passed, but the other failures were still there.

## Cycle 2

Attempt:
Next was the budget going over 100. I didn't get how that could happen since the manager checks the free budget before sending a job.

Consultation:
The budget was only being added in on_start, not on_dispatch. So jobs waiting in the channel didn't count, the manager thought there was still budget left, and it kept sending jobs. Then when they all started, the total went over 100. CLIENT.md says a job holds its cost from when it's dispatched until it finishes. Also free_cap had `.min(100)`, which was kind of hiding the problem.

Implementation:
I moved the budget to on_dispatch, made on_start only count started jobs, and made free_cap use CPU_BUDGET. I added a test with 40 jobs at once (mix of cost 10 and 35) that checks the budget never goes over 100. I got 16 passed, 3 failed, 1 ignored.

## Cycle 3

Attempt:
The last bug was jobs stopping after a quiet pause.

Consultation:
should_stop was also stopping when completed == arrived. But if there's a gap between jobs, everything that arrived so far is done, so the manager quit even though more jobs were still coming. It should only stop when the producer is done and nothing is waiting.

Implementation:
I changed should_stop to only return true when nothing is waiting and arrivals are closed. I added a test with one job at 0 ms and another at 300 ms, and both have to finish. I got 20 passed, 0 failed, 1 ignored. Then I ran the comparison with Baseline: 42.566 s vs 42.560 s, basically the same, which makes sense because it was still first come first served.

## Cycle 4

Attempt:
Now that everything worked, I wanted it to be faster.

Consultation:
Cpu jobs cost 35, so only 2 of them fit in the budget at once. With first come first served, if a Cpu job is at the front and doesn't fit, everyone behind it waits, even the small Io jobs that would fit. I thought about it and the budget is really the limit, so the best thing is to keep 2 Cpu jobs and 3 Io jobs running (70 + 30 = 100). The problem is that if small jobs grab every bit of budget that frees up, the big jobs get stuck until the end.

Implementation:
I split the jobs into 2 lines, big and small. pop sends a big job first if it fits. If not, a small job only goes if there are already 2 big jobs running. Otherwise it waits a little so a big job can get in. I added 4 tests for the new pop. I got 24 passed. In the comparison I got 6.70% faster the first time and 7.28% faster the second time.

## Cycle 5

Attempt:
I tried one more idea which was running the longest jobs first inside each line so short ones are left for the end.

Consultation / Implementation:
It came out 6.39% faster, which isn't really better than before. The jobs are random every run, so the difference was just noise. It also made the code more complicated, so I went back to the cycle 4 version.

# Step 3

## Jaime Carrizales

Jaime Carrizales fixed the same 3 bugs as me but in a different order. He did the budget first, then the stopping early, and the lock last. I started with the lock because the 1 worker thing seemed like the biggest problem. Something interesting is that Jaime got all 17 tests passing before fixing the lock, so the original tests didn't really catch the 1 worker bug. That's why we both wrote our own test to check that the workers actually run at the same time.

For speed, we both tried running the longest jobs first and it didn't help either of us. Jaime also tried running the cost 35 jobs first, which is close to my idea, but his was still slower than Baseline. I think the difference is that in mine the small jobs wait when there's room for another big job, so the big jobs don't get stuck at the end. Jaime ended up using backfilling, where he keeps track of when each running job should finish and uses that to decide if a smaller job can go without delaying the first one. His was 7.82% faster and mine was 6.70% and 7.28%, so we ended up pretty close using different ideas. His uses the job durations and mine only uses the cost of the jobs, so mine is simpler, but his is smarter about timing.

## Jayden Rosillo

Jayden Rosillo did the lock first like me, then the budget and should_stop together. His fixes for the 3 bugs were basically the same as mine. For speed, he changed pop to pick the first job in the line that fits instead of only checking the front, and got a 1.68% improvement. That's a good simple fix, but it can make the cost 35 jobs wait a long time because the small jobs keep taking the budget. That's the problem I tried to fix by holding the small jobs when a big job needs room. Jaime also tried first fit and his was actually slower than Baseline, so the results kind of jump around since the jobs are random every run. Jayden added 2 tests and I added 7, but we both tested the workers running at the same time and the new pop.

## Step 4 What I learned

All three of us found the same 3 bugs, but we went in different orders and made different choices for speed. I struggled a bit because I am still a beginner trying Rust, so every run made it a bit time consuming. The biggest thing I noticed is that the jobs are random every run, so one run doesn't really prove something is faster. You have to run it a few times to know the actual value. Also I did have a bit of difficulty forking the github file because I accidentally tried to commit to the original file. I decided to run it on VScode so it could help me commit to my own repository.
