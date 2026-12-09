define internal fastcc ptr @fa.load.async(i64 %0, i32 %1) {
allocas:
  %local = alloca i64, align 8
  %owns_parameters = alloca i1, align 1
  %parameter = alloca i64, align 8
  %promise = alloca { { ptr, ptr, ptr, i32, i32, [4 x ptr] }, { i64, ptr } }, align 16
  br label %start

start:                                            ; preds = %allocas
  %2 = call token @llvm.coro.id(i32 16, ptr %promise, ptr null, ptr null)
  %3 = call i1 @llvm.coro.alloc(token %2)
  br i1 %3, label %coro_allocate, label %coro_begin

coro_allocate:                                    ; preds = %start
  %4 = call i64 @llvm.coro.size.i64()
  %5 = call ptr @fa_alloc(i64 %4, i64 16)
  br label %coro_begin

coro_begin:                                       ; preds = %coro_allocate, %start
  %memory = phi ptr [ null, %start ], [ %5, %coro_allocate ]
  %6 = call ptr @llvm.coro.begin(token %2, ptr %memory)
  %7 = getelementptr inbounds { { ptr, ptr, ptr, i32, i32, [4 x ptr] }, { i64, ptr } }, ptr %promise, i32 0, i32 0
  store { ptr, ptr, ptr, i32, i32, [4 x ptr] } { ptr null, ptr null, ptr null, i32 4, i32 0, [4 x ptr] zeroinitializer }, ptr %7, align 8
  store i64 %0, ptr %parameter, align 8
  %8 = and i32 %1, 2
  %9 = icmp ne i32 %8, 0
  %10 = and i32 %1, 18
  %11 = icmp ne i32 %10, 0
  store i1 %9, ptr %owns_parameters, align 1
  %12 = and i32 %1, 1
  %13 = icmp ne i32 %12, 0
  br i1 %13, label %started, label %first_turn

coro_cleanup:                                     ; preds = %coro_destroyed_after_end, %cancelled2, %cancelled
  %14 = call ptr @llvm.coro.free(token %2, ptr %6)
  %15 = icmp ne ptr %14, null
  br i1 %15, label %coro_free, label %coro_end

coro_free:                                        ; preds = %coro_cleanup
  %16 = call i64 @llvm.coro.size.i64()
  call void @fa_free(ptr %14, i64 %16, i64 16)
  br label %coro_end

coro_end:                                         ; preds = %task_finish, %await, %started, %coro_free, %coro_cleanup
  %17 = call i1 @llvm.coro.end(ptr %6, i1 false, token none)
  ret ptr %6

coro_finish:                                      ; preds = %check_passed
  %18 = and i32 %1, 9
  %19 = icmp ne i32 %18, 0
  br i1 %19, label %task_flush, label %task_finish

started:                                          ; preds = %coro_begin
  %20 = call i8 @llvm.coro.suspend(token none, i1 false)
  switch i8 %20, label %coro_end [
    i8 0, label %resumed
    i8 1, label %cancelled
  ]

first_turn:                                       ; preds = %resumed, %coro_begin
  %21 = load i64, ptr %parameter, align 8
  %task = call fastcc ptr @fa.fetch.async(i64 %21, i32 0)
  %resume = load ptr, ptr %task, align 8
  %done = icmp eq ptr %resume, null
  br i1 %done, label %awaited, label %await

resumed:                                          ; preds = %started
  br label %first_turn

cancelled:                                        ; preds = %started
  br label %coro_cleanup

await:                                            ; preds = %first_turn
  call void @fa_task_await(ptr %task, ptr %6)
  %22 = call i8 @llvm.coro.suspend(token none, i1 false)
  switch i8 %22, label %coro_end [
    i8 0, label %resumed1
    i8 1, label %cancelled2
  ]

awaited:                                          ; preds = %resumed1, %first_turn
  %promise3 = getelementptr inbounds i8, ptr %task, i64 16
  %23 = getelementptr inbounds { { ptr, ptr, ptr, i32, i32, [4 x ptr] }, { i64, ptr } }, ptr %promise3, i32 0, i32 1
  %24 = getelementptr inbounds { i64, ptr }, ptr %23, i32 0, i32 0
  %result = load i64, ptr %24, align 8
  %25 = getelementptr inbounds { ptr, ptr, ptr, i32, i32, [4 x ptr] }, ptr %promise3, i32 0, i32 4
  %26 = load i32, ptr %25, align 4
  %27 = and i32 %26, -3
  store i32 %27, ptr %25, align 4
  %28 = getelementptr inbounds ptr, ptr %task, i64 1
  %29 = load ptr, ptr %28, align 8
  call fastcc void %29(ptr %task)
  store i64 %result, ptr %local, align 8
  %30 = load i64, ptr %local, align 8
  %31 = call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %30, i64 2)
  %32 = extractvalue { i64, i1 } %31, 0
  %33 = extractvalue { i64, i1 } %31, 1
  br i1 %33, label %check_failed, label %check_passed

resumed1:                                         ; preds = %await
  br label %awaited

cancelled2:                                       ; preds = %await
  call void @fa_task_drop(ptr %task)
  br label %coro_cleanup

check_failed:                                     ; preds = %awaited
  %34 = sext i64 %30 to i128
  %35 = mul i128 %34, 2
  %36 = trunc i128 %35 to i64
  %37 = lshr i128 %35, 64
  %38 = trunc i128 %37 to i64
  call void @fa_overflow(i64 %36, i64 %38, i32 1, ptr @fa.constant.1)
  unreachable

check_passed:                                     ; preds = %awaited
  %39 = insertvalue { i64, ptr } undef, i64 %32, 0
  %40 = insertvalue { i64, ptr } %39, ptr null, 1
  %41 = getelementptr inbounds { { ptr, ptr, ptr, i32, i32, [4 x ptr] }, { i64, ptr } }, ptr %promise, i32 0, i32 1
  store { i64, ptr } %40, ptr %41, align 8
  br label %coro_finish

task_flush:                                       ; preds = %coro_finish
  call void @fa_reactive_flush()
  br label %task_finish

task_finish:                                      ; preds = %task_flush, %coro_finish
  call void @fa_task_finish(ptr %6)
  %42 = call i8 @llvm.coro.suspend(token none, i1 true)
  switch i8 %42, label %coro_end [
    i8 0, label %coro_resumed_after_end
    i8 1, label %coro_destroyed_after_end
  ]

coro_resumed_after_end:                           ; preds = %task_finish
  unreachable

coro_destroyed_after_end:                         ; preds = %task_finish
  br label %coro_cleanup
}

define internal fastcc ptr @fa.fetch.async(i64 %0, i32 %1) {
allocas:
  %owns_parameters = alloca i1, align 1
  %parameter = alloca i64, align 8
  %promise = alloca { { ptr, ptr, ptr, i32, i32, [4 x ptr] }, { i64, ptr } }, align 16
  br label %start

start:                                            ; preds = %allocas
  %2 = call token @llvm.coro.id(i32 16, ptr %promise, ptr null, ptr null)
  %3 = call i1 @llvm.coro.alloc(token %2)
  br i1 %3, label %coro_allocate, label %coro_begin

coro_allocate:                                    ; preds = %start
  %4 = call i64 @llvm.coro.size.i64()
  %5 = call ptr @fa_alloc(i64 %4, i64 16)
  br label %coro_begin

coro_begin:                                       ; preds = %coro_allocate, %start
  %memory = phi ptr [ null, %start ], [ %5, %coro_allocate ]
  %6 = call ptr @llvm.coro.begin(token %2, ptr %memory)
  %7 = getelementptr inbounds { { ptr, ptr, ptr, i32, i32, [4 x ptr] }, { i64, ptr } }, ptr %promise, i32 0, i32 0
  store { ptr, ptr, ptr, i32, i32, [4 x ptr] } { ptr null, ptr null, ptr null, i32 4, i32 0, [4 x ptr] zeroinitializer }, ptr %7, align 8
  store i64 %0, ptr %parameter, align 8
  %8 = and i32 %1, 2
  %9 = icmp ne i32 %8, 0
  %10 = and i32 %1, 18
  %11 = icmp ne i32 %10, 0
  store i1 %9, ptr %owns_parameters, align 1
  %12 = and i32 %1, 1
  %13 = icmp ne i32 %12, 0
  br i1 %13, label %started, label %first_turn

coro_cleanup:                                     ; preds = %coro_destroyed_after_end, %cancelled2, %cancelled
  %14 = call ptr @llvm.coro.free(token %2, ptr %6)
  %15 = icmp ne ptr %14, null
  br i1 %15, label %coro_free, label %coro_end

coro_free:                                        ; preds = %coro_cleanup
  %16 = call i64 @llvm.coro.size.i64()
  call void @fa_free(ptr %14, i64 %16, i64 16)
  br label %coro_end

coro_end:                                         ; preds = %task_finish, %first_turn, %started, %coro_free, %coro_cleanup
  %17 = call i1 @llvm.coro.end(ptr %6, i1 false, token none)
  ret ptr %6

coro_finish:                                      ; preds = %check_passed
  %18 = and i32 %1, 9
  %19 = icmp ne i32 %18, 0
  br i1 %19, label %task_flush, label %task_finish

started:                                          ; preds = %coro_begin
  %20 = call i8 @llvm.coro.suspend(token none, i1 false)
  switch i8 %20, label %coro_end [
    i8 0, label %resumed
    i8 1, label %cancelled
  ]

first_turn:                                       ; preds = %resumed, %coro_begin
  call void @fa_reactive_flush()
  call void @fa_task_yield(ptr %6)
  %21 = call i8 @llvm.coro.suspend(token none, i1 false)
  switch i8 %21, label %coro_end [
    i8 0, label %resumed1
    i8 1, label %cancelled2
  ]

resumed:                                          ; preds = %started
  br label %first_turn

cancelled:                                        ; preds = %started
  br label %coro_cleanup

resumed1:                                         ; preds = %first_turn
  %22 = load i64, ptr %parameter, align 8
  %23 = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %22, i64 1)
  %24 = extractvalue { i64, i1 } %23, 0
  %25 = extractvalue { i64, i1 } %23, 1
  br i1 %25, label %check_failed, label %check_passed

cancelled2:                                       ; preds = %first_turn
  br label %coro_cleanup

check_failed:                                     ; preds = %resumed1
  %26 = sext i64 %22 to i128
  %27 = add i128 %26, 1
  %28 = trunc i128 %27 to i64
  %29 = lshr i128 %27, 64
  %30 = trunc i128 %29 to i64
  call void @fa_overflow(i64 %28, i64 %30, i32 1, ptr @fa.constant)
  unreachable

check_passed:                                     ; preds = %resumed1
  %31 = insertvalue { i64, ptr } undef, i64 %24, 0
  %32 = insertvalue { i64, ptr } %31, ptr null, 1
  %33 = getelementptr inbounds { { ptr, ptr, ptr, i32, i32, [4 x ptr] }, { i64, ptr } }, ptr %promise, i32 0, i32 1
  store { i64, ptr } %32, ptr %33, align 8
  br label %coro_finish

task_flush:                                       ; preds = %coro_finish
  call void @fa_reactive_flush()
  br label %task_finish

task_finish:                                      ; preds = %task_flush, %coro_finish
  call void @fa_task_finish(ptr %6)
  %34 = call i8 @llvm.coro.suspend(token none, i1 true)
  switch i8 %34, label %coro_end [
    i8 0, label %coro_resumed_after_end
    i8 1, label %coro_destroyed_after_end
  ]

coro_resumed_after_end:                           ; preds = %task_finish
  unreachable

coro_destroyed_after_end:                         ; preds = %task_finish
  br label %coro_cleanup
}

