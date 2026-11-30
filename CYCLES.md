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

## Step 3: Share with class peers

## Step 4: Relflect on Your Understanding
