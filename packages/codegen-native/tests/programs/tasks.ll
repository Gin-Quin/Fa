@.0 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"task" }
@.1 = private unnamed_addr constant { i64, ptr, ptr, ptr } { i64 8, ptr null, ptr null, ptr null }
@.2 = private unnamed_addr constant { i64, i64, i64, [6 x i8] } { i64 -1, i64 6, i64 6, [6 x i8] c"starts" }
@.3 = private unnamed_addr constant [1 x i8] c" "
@.4 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"ends" }
@.5 = private unnamed_addr constant { i64, i64, i64, [6 x i8] } { i64 -1, i64 6, i64 6, [6 x i8] c"closes" }

declare ptr @fa_allocate(i64) nounwind
declare void @fa_open_tasks() nounwind
declare void @fa_print_integer(i64) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_text(ptr) nounwind
declare void @fa_release(ptr) nounwind
define linkonce_odr hidden void @"short fa_release"(ptr %0) alwaysinline nounwind {
	%skips = icmp eq ptr %0, null
	br i1 %skips, label %end, label %call
end:
	ret void
call:
	call void @fa_release(ptr %0)
	ret void
}
declare ptr @fa_run_tasks() nounwind
declare ptr @fa_running_task_block() nounwind
declare void @fa_task_await(ptr) nounwind
declare ptr @fa_task_block(ptr) nounwind
declare void @fa_task_cancel(ptr) nounwind
declare void @fa_task_release(ptr) nounwind
declare ptr @fa_task_result(ptr) nounwind
declare void @fa_task_return(ptr) nounwind
declare zeroext i1 @fa_task_sleep(i64, ptr) nounwind
declare ptr @fa_task_start(ptr, ptr, i1 zeroext) nounwind
declare ptr @fa_task_status() nounwind
declare zeroext i1 @fa_task_wait(ptr, ptr) nounwind
declare zeroext i1 @fa_task_yield(ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden ptr @"start 1 with (value, value)"(ptr %.argument0, i64 %.argument1) #1 {
	%".caller" = alloca ptr, align 8
	%.answer = alloca ptr, align 8, !coro.outside.frame !0
	%".3" = alloca ptr, align 8
	%".4" = alloca i64, align 8
	%".11" = alloca ptr, align 8
	%.id = call token @llvm.coro.id(i32 0, ptr %".caller", ptr null, ptr null)
	%.1 = call i64 @llvm.coro.size.i64()
	%.2 = call ptr @fa_allocate(i64 %.1)
	%.frame = call noalias ptr @llvm.coro.begin(token %.id, ptr %.2)
	store ptr null, ptr %".caller"
	store ptr %.frame, ptr %.answer
	store ptr %.argument0, ptr %".3"
	store i64 %.argument1, ptr %".4"
	%.7 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.7, label %.suspended [ i8 0, label %.8 i8 1, label %.5 ]
.8:
	%.9 = call ptr @fa_running_task_block()
	%.10 = call ptr @"fa.wait_twice"(ptr %.9, ptr %.9, ptr %.argument0, i64 %.argument1)
	store ptr %.10, ptr %".11"
	%.14 = icmp eq ptr %.10, inttoptr (i64 1 to ptr)
	br i1 %.14, label %.12, label %.13
.12:
	call void @fa_task_await(ptr %.frame)
	%.15 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.15, label %.suspended [ i8 0, label %.16 i8 1, label %.6 ]
.16:
	%.17 = call ptr @fa_task_status()
	store ptr %.17, ptr %".11"
	br label %.13
.13:
	%.18 = load ptr, ptr %".11"
	store ptr %.18, ptr %.answer
	br label %.return
.5:
	call void @"discard wait_twice"(ptr %.argument0, i64 %.argument1)
	br label %.6
.6:
	br label %.free
.return:
	%.19 = load ptr, ptr %.answer
	call void @fa_task_return(ptr %.19)
	br label %.free
.free:
	%.20 = call ptr @llvm.coro.free(token %.id, ptr %.frame)
	call void @"short fa_release"(ptr %.20)
	br label %.suspended
.suspended:
	call void @llvm.coro.end(ptr %.frame, i1 false, token none)
	%.21 = load ptr, ptr %.answer
	ret ptr %.21
}

define linkonce_odr hidden void @"destroy 4"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @"fa.cancel"(ptr %.1)
	ret void
}

define hidden ptr @"fa.main"(ptr %.result, ptr %.error) #1 {
	%".caller" = alloca ptr, align 8
	%.answer = alloca ptr, align 8, !coro.outside.frame !0
	%"work is live" = alloca i1, align 1
	%"name" = alloca ptr, align 8
	%"work" = alloca ptr, align 8
	%"value" = alloca i64, align 8
	%.id = call token @llvm.coro.id(i32 0, ptr %".caller", ptr null, ptr null)
	%.1 = call i64 @llvm.coro.size.i64()
	%.2 = call ptr @fa_allocate(i64 %.1)
	%.frame = call noalias ptr @llvm.coro.begin(token %.id, ptr %.2)
	store ptr null, ptr %".caller"
	store ptr inttoptr (i64 1 to ptr), ptr %.answer
	store ptr @.0, ptr %"name"
	%.3 = load ptr, ptr %"name"
	call void @llvm.memset.p0.i64(ptr %"name", i8 0, i64 8, i1 false)
	%.4 = call ptr @"start 1 with (value, value)"(ptr %.3, i64 3)
	%.5 = call ptr @fa_task_start(ptr %.4, ptr @.1, i1 zeroext false)
	store ptr %.5, ptr %"work"
	store i1 true, ptr %"work is live"
	%.6 = load ptr, ptr %"work"
	%.7 = call zeroext i1 @fa_task_wait(ptr %.6, ptr %.frame)
	br i1 %.7, label %.8, label %.9
.8:
	%.11 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.11, label %.suspended [ i8 0, label %.12 i8 1, label %.10 ]
.12:
	br label %.9
.10:
	%.13 = load i1, ptr %"work is live"
	br i1 %.13, label %.14, label %.15
.14:
	store i1 false, ptr %"work is live"
	call void @"destroy 4"(ptr %"work")
	br label %.16
.15:
	br label %.16
.16:
	%.17 = load ptr, ptr %"work"
	call void @fa_task_release(ptr %.17)
	%.18 = load ptr, ptr %"name"
	call void @fa_text_release(ptr %.18)
	br label %.free
.9:
	%.19 = load ptr, ptr %"work"
	%.20 = call ptr @fa_task_block(ptr %.19)
	%.21 = call ptr @fa_task_result(ptr %.19)
	%.22 = load i64, ptr %.20
	store i64 %.22, ptr %"value"
	%.23 = load i64, ptr %"value"
	call void @fa_print_integer(i64 %.23)
	call void @fa_write_line(i1 zeroext false)
	%.24 = load i1, ptr %"work is live"
	br i1 %.24, label %.25, label %.26
.25:
	store i1 false, ptr %"work is live"
	call void @"destroy 4"(ptr %"work")
	br label %.27
.26:
	br label %.27
.27:
	%.28 = load ptr, ptr %"work"
	call void @fa_task_release(ptr %.28)
	%.29 = load ptr, ptr %"name"
	call void @fa_text_release(ptr %.29)
	store ptr null, ptr %.answer
	br label %.return
.return:
	%.30 = load ptr, ptr %.answer
	call void @fa_task_return(ptr %.30)
	br label %.free
.free:
	%.31 = call ptr @llvm.coro.free(token %.id, ptr %.frame)
	call void @"short fa_release"(ptr %.31)
	br label %.suspended
.suspended:
	call void @llvm.coro.end(ptr %.frame, i1 false, token none)
	%.32 = load ptr, ptr %.answer
	ret ptr %.32
}

define linkonce_odr hidden void @"destroy 3"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @"fa.close"(ptr %.1)
	ret void
}

define hidden ptr @"fa.wait_twice"(ptr %.result, ptr %.error, ptr %.argument0, i64 %.argument1) #1 {
	%".caller" = alloca ptr, align 8
	%.answer = alloca ptr, align 8, !coro.outside.frame !0
	%"name is live" = alloca i1, align 1
	%"name" = alloca ptr, align 8
	%"count" = alloca i64, align 8
	%"others" = alloca i64, align 8
	%".19" = alloca ptr, align 8
	%.id = call token @llvm.coro.id(i32 0, ptr %".caller", ptr null, ptr null)
	%.1 = call i64 @llvm.coro.size.i64()
	%.2 = call ptr @fa_allocate(i64 %.1)
	%.frame = call noalias ptr @llvm.coro.begin(token %.id, ptr %.2)
	store ptr null, ptr %".caller"
	store ptr inttoptr (i64 1 to ptr), ptr %.answer
	store ptr %.argument0, ptr %"name"
	store i1 true, ptr %"name is live"
	store i64 %.argument1, ptr %"count"
	call void @fa_print_text(ptr @.2)
	call void @fa_print_literal(ptr @.3, i64 1)
	%.3 = load ptr, ptr %"name"
	call void @fa_print_text(ptr %.3)
	call void @fa_print_literal(ptr @.3, i64 1)
	%.4 = load i64, ptr %"count"
	call void @fa_print_integer(i64 %.4)
	call void @fa_write_line(i1 zeroext false)
	%.5 = call zeroext i1 @fa_task_yield(ptr %.frame)
	br i1 %.5, label %.6, label %.7
.6:
	%.9 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.9, label %.suspended [ i8 0, label %.10 i8 1, label %.8 ]
.10:
	br label %.7
.8:
	%.11 = load i1, ptr %"name is live"
	br i1 %.11, label %.12, label %.13
.12:
	store i1 false, ptr %"name is live"
	call void @"destroy 3"(ptr %"name")
	br label %.14
.13:
	br label %.14
.14:
	%.15 = load ptr, ptr %"name"
	call void @fa_text_release(ptr %.15)
	br label %.free
.7:
	%.16 = call ptr @"fa.pause"(ptr %"others", ptr null)
	store ptr %.16, ptr %".19"
	%.22 = icmp eq ptr %.16, inttoptr (i64 1 to ptr)
	br i1 %.22, label %.20, label %.21
.20:
	call void @fa_task_await(ptr %.frame)
	%.23 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.23, label %.suspended [ i8 0, label %.24 i8 1, label %.17 ]
.24:
	%.25 = call ptr @fa_task_status()
	store ptr %.25, ptr %".19"
	br label %.21
.21:
	%.26 = load ptr, ptr %".19"
	br label %.18
.17:
	%.27 = load i1, ptr %"name is live"
	br i1 %.27, label %.28, label %.29
.28:
	store i1 false, ptr %"name is live"
	call void @"destroy 3"(ptr %"name")
	br label %.30
.29:
	br label %.30
.30:
	%.31 = load ptr, ptr %"name"
	call void @fa_text_release(ptr %.31)
	br label %.free
.18:
	call void @fa_print_text(ptr @.4)
	call void @fa_print_literal(ptr @.3, i64 1)
	%.32 = load ptr, ptr %"name"
	call void @fa_print_text(ptr %.32)
	call void @fa_print_literal(ptr @.3, i64 1)
	%.33 = load i64, ptr %"others"
	call void @fa_print_integer(i64 %.33)
	call void @fa_write_line(i1 zeroext false)
	store i64 5, ptr %.result
	%.34 = load i1, ptr %"name is live"
	br i1 %.34, label %.35, label %.36
.35:
	store i1 false, ptr %"name is live"
	call void @"destroy 3"(ptr %"name")
	br label %.37
.36:
	br label %.37
.37:
	%.38 = load ptr, ptr %"name"
	call void @fa_text_release(ptr %.38)
	store ptr null, ptr %.answer
	br label %.return
.return:
	%.39 = load ptr, ptr %.answer
	call void @fa_task_return(ptr %.39)
	br label %.free
.free:
	%.40 = call ptr @llvm.coro.free(token %.id, ptr %.frame)
	call void @"short fa_release"(ptr %.40)
	br label %.suspended
.suspended:
	call void @llvm.coro.end(ptr %.frame, i1 false, token none)
	%.41 = load ptr, ptr %.answer
	ret ptr %.41
}

define hidden void @"discard wait_twice"(ptr %.argument0, i64 %.argument1) #0 {
	%"name is live" = alloca i1, align 1
	%"name" = alloca ptr, align 8
	%"count" = alloca i64, align 8
	store ptr %.argument0, ptr %"name"
	store i1 true, ptr %"name is live"
	store i64 %.argument1, ptr %"count"
	%.1 = load i1, ptr %"name is live"
	br i1 %.1, label %.2, label %.3
.2:
	store i1 false, ptr %"name is live"
	call void @"destroy 3"(ptr %"name")
	br label %.4
.3:
	br label %.4
.4:
	%.5 = load ptr, ptr %"name"
	call void @fa_text_release(ptr %.5)
	ret void
}

define hidden ptr @"fa.pause"(ptr %.result, ptr %.error) #1 {
	%".caller" = alloca ptr, align 8
	%.answer = alloca ptr, align 8, !coro.outside.frame !0
	%.id = call token @llvm.coro.id(i32 0, ptr %".caller", ptr null, ptr null)
	%.1 = call i64 @llvm.coro.size.i64()
	%.2 = call ptr @fa_allocate(i64 %.1)
	%.frame = call noalias ptr @llvm.coro.begin(token %.id, ptr %.2)
	store ptr null, ptr %".caller"
	store ptr inttoptr (i64 1 to ptr), ptr %.answer
	%.3 = zext i8 1 to i64
	%.4 = zext i8 0 to i64
	%.5 = add i64 %.3, %.4
	%.6 = call zeroext i1 @fa_task_sleep(i64 %.5, ptr %.frame)
	br i1 %.6, label %.7, label %.8
.7:
	%.10 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.10, label %.suspended [ i8 0, label %.11 i8 1, label %.9 ]
.11:
	br label %.8
.9:
	br label %.free
.8:
	store i64 2, ptr %.result
	store ptr null, ptr %.answer
	br label %.return
.return:
	%.12 = load ptr, ptr %.answer
	call void @fa_task_return(ptr %.12)
	br label %.free
.free:
	%.13 = call ptr @llvm.coro.free(token %.id, ptr %.frame)
	call void @"short fa_release"(ptr %.13)
	br label %.suspended
.suspended:
	call void @llvm.coro.end(ptr %.frame, i1 false, token none)
	%.14 = load ptr, ptr %.answer
	ret ptr %.14
}

define hidden void @"fa.close"(ptr %.argument0) #0 {
	%"name" = alloca ptr, align 8
	store ptr %.argument0, ptr %"name"
	call void @fa_print_text(ptr @.5)
	call void @fa_print_literal(ptr @.3, i64 1)
	%.1 = load ptr, ptr %"name"
	call void @fa_print_text(ptr %.1)
	call void @fa_write_line(i1 zeroext false)
	ret void
}

define hidden void @"fa.cancel"(ptr %.argument0) #0 {
	%"value" = alloca ptr, align 8
	store ptr %.argument0, ptr %"value"
	%.1 = load ptr, ptr %"value"
	call void @fa_task_cancel(ptr %.1)
	ret void
}

define i32 @fa_entry() #0 {
	%".1" = alloca {  }, align 1
	call void @fa_open_tasks()
	%.2 = call ptr @"fa.main"(ptr %".1", ptr null)
	%.3 = call ptr @fa_run_tasks()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
attributes #1 = { nounwind "probe-stack"="inline-asm" presplitcoroutine }

!0 = !{}
