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

### Initial Investigation
To begin trying to solve the problem, I first wanted to see how the program behaved before making any changes, so I ran cargo test --all-targets. Out of the 18 tests, 10 passed, 7 failed, and 1 was ignored.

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

## Step 3: Share with class peers

## Step 4: Relflect on Your Understanding
