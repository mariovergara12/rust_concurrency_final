# CSCI 3334 - Final::Cycles

## Step 0: Perplexity

Okay, so after reading through the readme and the client requirements, I noticed that even though the developer claims that the current program is working, there seems to be some issues with how the jobs are being processed according to other coworkers and a senior dev wants it checked before the program is shipped. The original dev seems to have implemented a FIFO queue and uses eight worker threads to process jobs. The main complaints are that the the workers are not running concurrently, the budget is exceeding its limit, and that the program is terminating prematurely. I'm not entirely sure how the issues are occuring yet, but I want to make sure I understand how the threads are interacting with one another and whether the way the jobs are being queued and dispatched is contributing to the problems mentioned.

## Step 1: Understand the Problem

From my understanding of the problem, there appears to be a producer that generates 1,000 jobs at different time intervals and there is a pool of 8 different workers that are responsible for executing all those jobs. There are also two types of jobs, I/O and CPU jobs which have a cost of 10 and 35 units respectively. The total budget for the program is 100 units, which means that even if there are workers available, a job cannot be dispatched if there is not sufficient budget.

The current implementation from the previous dev uses a FIFO queue to store the incoming jobs. A manager checks whether or not there are enough resources to dispatch the job at the front of the queue, and if there are, then it sends it through a channel shared by the worker threads. Once the worker finished a job, the resources it was taking up are released and become available for use again.

The objective is to fix the concurrency issues people are complaining about like:
1. Workers not running concurrently
2. The budget is exceeding its limit
3. The program is terminating prematurely

## Step 2: Engage with the Problem and Attempt to Solve it

### Initial Investigation:

To begin trying to solve the problem, I first wanted to see how the program behaved before making any changes, so I ran `cargo test --all-targets`. Out of the 18 tests, 10 passed, 7 failed, and 1 was ignored.

Looking through the output of the failed tests, I noticed the following three things:

The manager dispatched seven jobs that each had a cost of 35, even though it has a total budget of only 100. The budget remained at 0 when the jobs were dispatched.

In that same test, Worker 1 executed all seven jobs sequentially even though there were eight workers available. This confirms that jobs aren't being done concurrently.

In the test where jobs arrive slower than they are processed, the program only completed one of the three expected jobs before terminating.

The three observations lead me to believe that there are some issues with how the budget is being managed, how the workers are receiving and executing jobs, and how the program determines when it should terminate. I am thinking that now I want to investigate these issues individually before attempting to try and improve the general scheduling algorithm.

### Subcycle 1: Worker Concurrency

#### Attempt: 

So as I mentioned, I decided to investigate the issues separately. I first investigated why the workes appear to execute jobs sequentially instead of concurrently. My initial suspicion is that the mutex that is being used by the workers to receive the jobs is preventing other workers from receiving their own jobs while a job is being executed.

To test this, I will try to create a workload of eight jobs that arrive at the same time and have a comvined cost below the budget. So maybe I'll try a cost of 80. Since the cost is below the budget, there should be nothing preventing the eight jobs from being executed concurrently. Then, I will compare their start and finish times to determine whether they are or not.

After running the test, I noticed that Worker 1 actually executed all eight jobs sequentially. This confirmed my initial suspicion that the workers are not executing in a concurrent manner in this specific test.

#### Consultation:

After reviewing the tests, I researched online to try and understand how Rust handles the scope of a mutex guard, and specifically this line:

`while let Ok(x) = rx.lock().unwrap().recv()`

I learned that the mutex guard that is created in the condition actually remains alive throughout the body of the loop. So this would imply that the lock is held not only while receiving the job, but also while executing it. This could be what prevents the other workers from accessing the receiver until the current worker finishes its job.

One potential solution would be to separate receiving the job from executing it by creating a smaller scope for the mutex guard.

#### Implementation:

To address the issue, I plan on replacing `while let` loop with just a regular loop and receive the job within a separate scope. Once that scope ends, the mutex guard should be dropped and allows other workers to receive a job while the current worker executes its own. I'll rerun the test I created to see whether anything changes.

After implementing the idea above and rerunning the test, I noticed that all eight workers are now executing jobs concurrently. The test passed and the total completion time also decreased from 161 ms to 34 ms. This confirmed that the scope of the mutex guard was responsible for the jobs being executed sequentially.

### Subcycle 2: Budget Reservation

#### Attempt:

After fixing the worker concurrency issue, I ran all the tests again and even though my new test did pass, the seven previously failing tests still failed. This confirms that fixing the Worker concurrency issue is not the only one.

Something odd I noticed was that the budget issue is even more apparent now that the workers are actually executing concurrently. In the `cpu_budget_limits_expensive_tasks` test, seven jobs were dispatched with a cost of 35 each. This resulted in a combined cost of 245 which is obviously well above the budget of 100.

I also noticed that the budget rematined at 0 during dispatch. My suspicion is that the budget is being updated too late, which allows the manager to dispatch more jobs that the total available budget should actually allow.

I created another test which was eight jobs with cost of 35 each that arrive at the same time. Instead of checking the number of reserved workers, I directly checked whether the peak budget exceeded 100. The test failed with a peak budget of 280. So all eight jobs were dispatched before the budget was updated, even though only two of the jobs should be allowed to hold the resources at once.

#### Consultation:

After researching a bit online, I decided to take a close look at the `on_dispatch()` and `on_start()` functions. I noticed that the worker slot is reserved when a job is dispatched, but the budget is not reserved until the worker starts executing the job. This potentially creates a window of time where the manager can continue dispatching jobs without actually accounting for the cost of the jobs it has already dispatched.

A potential solution I found was to reserve both the worker slot and the budget at dispatch time instead of reserving them at separate times. This should allow the manager to accurately determing how much budget is actually available before dispatching another job.

#### Implementation:

I went ahead and moved the budget reservation from `on_start()` to `on_dispatch()` so that both the worker slot and the budget are reserved at the same time.

After rerunning my test, the overall peak budget decreased from 280 to 70, which is below that total limit. I also noticed that the manager now actually waits whenever there is not enough budget available to dispatch another job.

So now consequently, all eight jobs were completed successfully. The test passed and confirms that reserving the budget at dispatch time did address the issue.

### Subcycle 3: Premature Termination

#### Attempt:

After fixing the budget reservation issue, I ran the tests again and found that onle three tests were still failing. While looking through the output, I noticed that the manager shuts down after completing the first job even though the producer has not finished submitting all the jobs.

I suspect that the `should_stop()` function just assumes that all jobs have been submitted whenever the number of completed jobs equals the number of arrived jobs. However, there could also simply be a gap between job arrivals. I want to test whether the manager can remain active during a longer period without any incoming jobs. I'll create purposeful idle periods of like 150 ms between the arrivals and run the test.

After having created the test and running it, it actually failed because the manager stopped after completing the first job. Only one of four jobs was completed, which does confirm that the function assumes all jobs have been submitted. 

#### Consultation: 

After researching, I realized that the number of completed jobs being equal to the number of arrived jobs does not necessarily mean that the producer is done submitting jobs.

The manager actuall should only ever stop when two conditions are met: the queue is empty and the producer has finished submitting jobs.

The current `should_stop()` function already receives both of these conditions, so an additional check that compares completed and arrived jobs is unnecessary. 

#### Implementation: 
So I simplified the `should_stop()` function so that the manager only stops when the queue is empty and the producer is done submitting jobs.

After rerunning my test, all four jobs were now completed in ~475 ms. The manager remained active during the idle periods and continued dispatching jobs as they arrive.

I also then ran all the tests again, and all 20 tests passed now. So, at this point, the three issues I originally investigated have been fixed. Now all that is left to do is to try and improve the time it takes to complete the jobs. I'm not quite sure on how to approach optimizing the algorithm, but will do more research as to how to do so.

### Subsycle 4: Schedule Optimization: Min-Heap approach

#### Attempt:

Now that all the issues were fixed and their relative tests passed, I will try to investigate whether or not there is a way to improve the scheduling algorithm itself.

I ran the full benchmark using the 1000 jobs. The baseline completed in 41.270 seconds and my solution completed in 41.268 seconds. This does make sense since both are still using the same FIFO scheduling approach and share the previous fixes.

After looking at the whole benchmark output, I also noticed that at 40909 ms, there were five free worker slots and 20 units of available budget, but the manager was still waiting. 

Since I/O jobs only cost 10, I wonder if allowing smaller jobs to move ahead of jobs that cannot actually fit would improve the resource utilization and reduce the overall completion time.

My first thought was to used a min-priority queue as both insertion and removal would be O(log n) and O(1) to access the cheapest job. This would avoid searching through the entire queue. If the cheapest job cannot fit within the availaible budget, then no other job in the queue can fit either.

#### Consultation:

I will attempt to implement the min-heap so I can measure how much of a performance difference this approach will make compared to the standard FIFO method.

#### Implementation:

I implemented the min-priority queue using Rust's BinaryHeap and reversed the ordering so that jobs with smaller costs have higher priority. Jobs with the same cost are prioritized based on their arrival order.

I ran the benchmark again and got the following results:

- FIFO: 39.212 seconds
- Min-Heap: 44.997 seconds
- Total Time Saved: -14.75%

So, contrary to what I expected, the min-heap actually performed worse than the FIFO implementation. My current suspicion is that if I prioritize cheaper jobs, then cheaper jobs will cause more expensive jobs to stack up and accumulate, which would still result in poor performance towards the end of the workload anyways. This makes me realize that trying to maximize resource utilization at a given moment does not necessarily minimize the total time it takes to complete all the jobs.

### Subcycle 5: Hybrid Scheduling

#### Attempt:

So, since the min-heap performed worse than FIFO, I started thinking about combining the two approaches.

My initial idea was to use a regular FIFO queue until the first job could no longer fit within the available budget. At that point, I would switch to a min-heap to prioritize smaller jobs while continuing to check whether the larger jobs could fit. Once enough budget became available, I would switch back to FIFO.

The idea was to take advantage of both scheduling approaches without constantly prioritizing smaller jobs. The only issue I can see with this is the complexity of having to manage both data structures.

#### Consultation:

After researching this idea further, I found a simpler way to implement similar behavior without having to maintain two separate data structures.

Instead of switching between a FIFO queue and a min-heap, I could keep the FIFO queue and search for the first job that fits whenever the job at the front cannot fit.

This approach is apparently known as backfilling. The way it works is it preserves arrival order whenever possible while allowing smaller jobs to utilize budget that would otherwise go unused.

Although searching the queue has a worst-case O(n), I don't expect this overhead to be significant compared to the time it takes to execute the jobs themselves.

#### Implementation:

I replaced the min-heap with a VecDeque and used the position method to find the first job that fits within the available capacity. I then removed that job while preserving the order of the remaining jobs.

All 20 correctness tests passed just fine. However, the benchmark gave me the following results:

- FIFO: 38.686 seconds
- Hybrid: 40.538 seconds
- Time saved: -4.79%

Although the hybrid approach performed better relative to its baseline than the min-heap did, it still didn't outperform FIFO.

At this point, I suspect that allowing smaller jobs to continuously move ahead of larger jobs may be contributing to the problem. Both of my attempted optimizations allow this behavior so I will think of a way to prioritze larger jobs while reducing the time.

### Subcycle 6: Largest-Fit Scheduling

#### Attempt:

After experimenting with both the min-heap and hybrid FIFO approaches, I noticed that both allowed smaller jobs to move ahead of larger jobs.

I started wondering if I was approaching the problem backwards. So, instead of prioritizing smaller jobs to fill the available budget, I instead prioritiz larger jobs and use smaller jobs to fill the remaining budget? It seems a bit counter-intuitive, but ChatGPT says it's a good idea so I will try xD.

#### Consultation:

After researching on the best way to implement this largest-fit scheduling, I decided to keep the VecDeque from the previous implementation but just change how jobs are selected.

So, instead of selecting the first job that fits, I would search for the largest job that fits within the available capacity. If multiple jobs have the same cost, the one that arrived first should be selected.

This still has a worst-case time complexity of O(n) per dispatch, but it does not require maintaining any additional data structures. I will try and hope for the best. If this does not work, I will try the two data-structure approach.

#### Implementation:

This time, I modified the previous scheduling algorithm to search for the largest job that fits within the available capacity. In this case, if a job's cost is exactly equal to the available budget, the search stops early since there cannot be a better fit.

All 20 correctness tests passed fine again, and the benchmark gave me the following results:

- FIFO: 40.099 seconds
- Largest-fit: 36.387 seconds
- Time saved: +9.26%

So, finally, a better result. This was the first scheduling optimization that actually outperformed FIFO.

Interestingly, doing the opposite of my original min-heap approach ended up producing better results. I suspect that prioritizing larger jobs allows smaller jobs to fill the remaining budget while preventing expensive jobs from accumulating towards the end. Which does make sense now that I think about it.

But unfortunately, after running a few more tests, using a largest-fit approach is not consistently faster. I ran the test 4 separate times and underperformed twice so I cannot say this method guarantees perfomance.

### Subcycle 7: Duration-Aware Scheduling

#### Attempt

Alright, so after running additional benchmark tests, I found that the largest-fit approach was not consistently better than FIFO. It performed better in two runs and worse in two runs, with an overall improvement of approximately 1.73%.

So now, I started reconsidering my original idea of using multiple data structures to improve scheduling. There actually might just not be like a universally optimal algorithm, but I will consult with the AI gods :( and see if they can think of a clever solution.

#### Consultation

So, after my discussion and looking back at the client documentation, I realized that my previous implementations only considered the cost of each job and ignored its duration.

I was advised to try and use a BTreeMap containing priority queues. The map organizes jobs by their cost, while each priority queue prioritizes jobs with longer durations.

This should in theory allow me to find the largest affordable job cost without having to search through the entire queue. Prioritizing longer jobs may also help prevent them from being left until the end of the workload.

#### Implementation

Here, I implemented the BTreeMap with a BinaryHeap for each distinct job cost. This map allows me to find the largest cost that fits within the available budget, while the heap allows me to prioritize the longest job of that cost.

All 20 correctness tests passed as usual, and the benchmark produced the following results:

- FIFO: 41.924 seconds
- Duration-aware scheduling: 38.159 seconds
- Time saved: +8.98%

Aside from the measured improvement, this implementation reduces the worst-case time complexity of selecting a job from O(n) to O(log n).

I decided to keep this implementation as my final solution since it considers both the cost and duration of each job and improves the efficiency of the scheduling operations themselves. This is still simple enough for me to understand and I still got some performance boosts, so I'll take it.

Surprisingly, I reran all 4 tests I previously ran at the end of Subcycle 6 and got improvements on all 4 runs. So now we FINALLY have consecutive improvements. I'll attach the table below:

| Run | Baseline | Solution | Time Saved |
| --- | --- | --- | --- |
| 1 | 41.924 s | 38.159 s | 8.98% |
| 2 | 40.166 s | 35.952 s | 10.49% |
| 3 | 40.290 s | 36.891 s | 8.44% |
| 4 | 39.004 s | 35.659 s | 8.57% |
| Average | 40.346 s | 36.665 s | 9.12% |

So, unlike my previous implementations, this approach outperformed FIFO in every benchmark I ran.

I think one of my biggest mistakes throughout this process was only considering the cost of a job and not its duration. Taking both into consideration ended up producing more consistent results.

Although four benchmarks are probably not enough to prove that this approach will always outperform FIFO in the worst-case, I am satisfied with the results and will keep this as my final implementation.

## Step 3: Share with class peers

### Friend 1: Emilio Lopez

His repository: https://github.com/Elopez0217/rust_concurrency_final

So, after looking through his implementation, I noticed that we pretty much fixed all three of the original issues in the same way. However, our approaches to optimizing the scheduling algorithm were different.

He kept the original VecDeque but modified how jobs are selected from it. His approach takes into consideration the ratio of CPU to I/O jobs that are currently waiting in the queue and the available budget to determine which type of job should be prioritized. He then prioritizes longer jobs within that category.

I thought this was interesting because we both eventually realized that job duration was important, but I had not really considered dynamically changing the priority of jobs based on the queue itself.

My approach instead uses a BTreeMap and BinaryHeap to always prioritize the largest affordable job cost and then the longest job of that cost. And although my approach has a better worst-case time complexity for selecting a job, his approach is more adaptive to the current workload and probably simpler to implement.

He reported an improvement of approximately 9%, which is surprisingly close to my own average improvement of9.12%. 

### Friend 2: Dayanne Ramos

Repository: https://github.com/dayjobs/rust_concurrency_final

After looking through Dayanne's solution, I noticed that we also identified the same three major concurrency issues and addressed them in similar ways.

Something interesting about her scheduling approach is that she uses two separate VecDeque structures, one for CPU jobs and another for I/O jobs. She first checks whether a CPU job fits within the available resources and otherwise checks the I/O queue.

This is somewhat similar to my largest-fit approach, except that she maintains FIFO ordering within each queue rather than prioritizing jobs based on duration.

I thought this was pretty interesting because her approach allows for constant time job selection without having to search through the queue or maintain a priority queue like I did. It is also a simpler implementation than mine, although it does not consider job duration.

Another small difference I noticed was that her should_stop function also checks that there are no reserved workers before terminating the manager.

I think comparing these approaches helped me realize that there is a tradeoff between how efficiently an algorithm selects a job and how good the actual scheduling decision is. Having a better time complexity for selecting jobs does not necessarily mean that all the jobs will be completed sooner.

## Step 4: Relflect on Your Understanding

I think the most interesting part of this assignment was that the correctness issues were relatively straightforward to fix once I understood what was causing them and going through standard Rust documentation, but improving the performance was much more difficult than I initially expected.

My first instinct was to prioritize cheaper jobs because I thought that making use of any available budget would naturally improve the overall completion time. However, after implementing and testing several different scheduling algorithms, I realized that making what seems like the best decision at a given moment does not necessarily lead to the best overall result.

I also learned the importance of running multiple benchmarks. When my largest-fit algorithm initially showed a 9.26% improvement, I thought I had found my solution. Running additional benchmarks showed that the improvement was actually not consistent. If I had stopped after the first benchmark, I would have come to a semi-misleading conclusion.

My final implementation ended up incorporating both the cost and duration of each job, as well as using multiple data structures to make the scheduling operations more efficient. This approach did end up reducing the completion time by approximately 9.12% across four benchmarks while passing all of the correctness tests.

I did rely on AI at times throughout the consultation stages to help me understand some of the concurrency issues (not super well versed in concurrency yet), explore the different scheduling approaches, and implement them in Rust. If I were to continue working on this problem, I would primarily be interested in finding like an actual lower bound for each generated workload and comparing my algorithm against it rather than only comparing it against FIFO. 

Overall, I think this assignment really helped me better understand the relationship between concurrency, data structures, some algorithm design, and actual performance. 
