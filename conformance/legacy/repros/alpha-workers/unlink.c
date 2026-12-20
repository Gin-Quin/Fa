#define main executor_test_main
#include "test/executor_test.c"
#undef main

static void *send_one(void *channel) {
    int64_t value = 42;
    CHECK(fa_channel_send(channel, &value, 1) == 1);
    return 0;
}

int main(int argc, char **argv) {
    FaExecutor *e = executor();
    Frame *waiting;
    void *channel = 0;
    int blocking_job = argc > 1 && argv[1][0] == 'b';
    if (blocking_job) {
        waiting = new_frame(pool_task, 7);
        waiting->destroy = destroy_pool_task;
        pool_task(waiting);
        while (__atomic_load_n(&e->sources, __ATOMIC_ACQUIRE)) sched_yield();
    } else {
        channel = fa_channel_new(1, sizeof(int64_t), 0);
        waiting = new_frame(receiver, 0);
        waiting->channel = channel;
        receiver(waiting);
        unsigned long thread;
        CHECK(pthread_create(&thread, 0, send_one, channel) == 0);
        pthread_join(thread, 0);
    }
    CHECK(task_state(&waiting->task) == TASK_REMOTE);
    if (argc > 2) drain_remote(e);
    Frame *root = new_frame(finish, 1);
    ready_push(e, &root->task);
    fa_task_drop(waiting);
    int ok = e->ready == 1 && e->woken == 1 && e->head == &root->task;
    printf("ready=%ld, woken=%ld, root still queued=%d\n", (long)e->ready,
           (long)e->woken, e->head == &root->task);
    if (channel) fa_shared_release(channel);
    if (!ok) finish(root);
    fa_run_main(root, 0);
    return ok ? 0 : 1;
}
