// Use the executor tests' platform and frame constructors.
#define main executor_test_main
#include "test/executor_test.c"
#undef main

// Keep storage for inspection after disposal, in place of fa_call_free.
static void *disposed;
static void record_disposal(void *frame) { disposed = frame; }

int main(int argc, char **argv) {
    FaExecutor *e = executor();
    Frame *first = new_frame(finish, 1);
    fa_remote_source_start(e);
    FaTask *previous = 0;
    if (argc > 1) {
        // Model another worker preempted inside remote_push, after the
        // tail exchange and before the release store of the forward link.
        set_task_state(&first->task, TASK_REMOTE);
        __atomic_store_n(&first->task.next, (FaTask *)0, __ATOMIC_RELAXED);
        previous = __atomic_exchange_n(&e->remote_tail, &first->task, __ATOMIC_ACQ_REL);
    } else {
        remote_push(e, &first->task);
    }

    FaWorker *second = fa_worker_new(sizeof(int64_t), 0);
    *(int64_t *)((uint8_t *)second + WORKER_STATE) = 0;
    fa_worker_start(second);
    void *args;
    void *call = new_call(3, &args);
    fa_worker_call(second, call, call_run, args, call_drop_arguments, record_disposal, 1);
    system_lock(&second->lock);
    while (call_of(call)->state != CALL_DONE)
        pthread_cond_wait(&second->changed, &second->lock);
    system_unlock(&second->lock);
    fa_task_drop(call);
    CHECK(disposed == call);
    if (previous != 0)
        __atomic_store_n(&previous->next, &first->task, __ATOMIC_RELEASE);
    fa_remote_source_end(e);
    drain_remote(e);
    int queued = e->tail == task_of(disposed);
    printf("ready=%ld, disposed call in ready queue=%d\n", (long)e->ready, queued);
    if (queued) ready_unlink(e, task_of(call));
    fa_call_free(call);
    fa_shared_release(second);
    fa_run_main(first, 0);
    return queued;
}
