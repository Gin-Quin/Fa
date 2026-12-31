declare ptr @fa_allocate(i64) nounwind
declare ptr @fa_environment_create(i64, ptr) nounwind
declare void @fa_environment_release(ptr) nounwind
define linkonce_odr hidden void @"short fa_environment_release"(ptr %0) alwaysinline nounwind {
	%skips = icmp eq ptr %0, null
	br i1 %skips, label %end, label %call
end:
	ret void
call:
	call void @fa_environment_release(ptr %0)
	ret void
}
declare void @fa_open_tasks() nounwind
declare void @fa_print_integer(i64) nounwind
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
declare void @fa_task_await(ptr) nounwind
declare void @fa_task_return(ptr) nounwind
declare ptr @fa_task_status() nounwind
declare zeroext i1 @fa_task_yield(ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden void @"return Int53 | String as Int53"(ptr %.first, ptr %.second) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	%.7 = load i64, ptr %.2
	store i64 %.7, ptr %.second
	br label %.3
.5:
	unreachable
.3:
	ret void
}

define linkonce_odr hidden ptr @"closure 1 of (place of Int53)"(ptr %.environment, ptr %.result, ptr %.error, i64 %.argument0) #1 {
	%".caller" = alloca ptr, align 8
	%.answer = alloca ptr, align 8, !coro.outside.frame !0
	%".5" = alloca { i8, [1 x i64] }, align 8
	%".10" = alloca ptr, align 8
	%.id = call token @llvm.coro.id(i32 0, ptr %".caller", ptr null, ptr null)
	%.1 = call i64 @llvm.coro.size.i64()
	%.2 = call ptr @fa_allocate(i64 %.1)
	%.frame = call noalias ptr @llvm.coro.begin(token %.id, ptr %.2)
	store ptr null, ptr %".caller"
	store ptr inttoptr (i64 1 to ptr), ptr %.answer
	%.3 = getelementptr inbounds i8, ptr %.environment, i64 16
	%.4 = load ptr, ptr %.3
	%.6 = load i64, ptr %.4
	store i8 0, ptr %".5"
	%.7 = getelementptr inbounds i8, ptr %".5", i64 8
	store i64 %.6, ptr %.7
	%.8 = call ptr @"fa.change"(ptr %.result, ptr %.error, ptr %".5", i64 %.argument0)
	store ptr %.8, ptr %".10"
	%.13 = icmp eq ptr %.8, inttoptr (i64 1 to ptr)
	br i1 %.13, label %.11, label %.12
.11:
	call void @fa_task_await(ptr %.frame)
	%.14 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.14, label %.suspended [ i8 0, label %.15 i8 1, label %.9 ]
.15:
	%.16 = call ptr @fa_task_status()
	store ptr %.16, ptr %".10"
	br label %.12
.12:
	%.17 = load ptr, ptr %".10"
	call void @"return Int53 | String as Int53"(ptr %".5", ptr %.4)
	store ptr %.17, ptr %.answer
	br label %.return
.9:
	call void @"return Int53 | String as Int53"(ptr %".5", ptr %.4)
	br label %.free
.return:
	%.18 = load ptr, ptr %.answer
	call void @fa_task_return(ptr %.18)
	br label %.free
.free:
	%.19 = call ptr @llvm.coro.free(token %.id, ptr %.frame)
	call void @"short fa_release"(ptr %.19)
	br label %.suspended
.suspended:
	call void @llvm.coro.end(ptr %.frame, i1 false, token none)
	%.20 = load ptr, ptr %.answer
	ret ptr %.20
}

define linkonce_odr hidden void @"release Function<async (Int53): Void>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	%.3 = load ptr, ptr %.2
	call void @"short fa_environment_release"(ptr %.3)
	ret void
}

define hidden ptr @"fa.main"(ptr %.result, ptr %.error) #1 {
	%".caller" = alloca ptr, align 8
	%.answer = alloca ptr, align 8, !coro.outside.frame !0
	%"count" = alloca i64, align 8
	%"set" = alloca { ptr, ptr }, align 8
	%".12" = alloca ptr, align 8
	%.id = call token @llvm.coro.id(i32 0, ptr %".caller", ptr null, ptr null)
	%.1 = call i64 @llvm.coro.size.i64()
	%.2 = call ptr @fa_allocate(i64 %.1)
	%.frame = call noalias ptr @llvm.coro.begin(token %.id, ptr %.2)
	store ptr null, ptr %".caller"
	store ptr inttoptr (i64 1 to ptr), ptr %.answer
	store i64 1, ptr %"count"
	%.3 = call ptr @fa_environment_create(i64 8, ptr null)
	%.4 = getelementptr inbounds i8, ptr %.3, i64 16
	store ptr %"count", ptr %.4
	store ptr @"closure 1 of (place of Int53)", ptr %"set"
	%.5 = getelementptr inbounds i8, ptr %"set", i64 8
	store ptr %.3, ptr %.5
	%.6 = load ptr, ptr %"set"
	%.7 = getelementptr inbounds i8, ptr %"set", i64 8
	%.8 = load ptr, ptr %.7
	%.9 = call ptr %.6(ptr %.8, ptr null, ptr null, i64 3)
	store ptr %.9, ptr %".12"
	%.15 = icmp eq ptr %.9, inttoptr (i64 1 to ptr)
	br i1 %.15, label %.13, label %.14
.13:
	call void @fa_task_await(ptr %.frame)
	%.16 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.16, label %.suspended [ i8 0, label %.17 i8 1, label %.10 ]
.17:
	%.18 = call ptr @fa_task_status()
	store ptr %.18, ptr %".12"
	br label %.14
.14:
	%.19 = load ptr, ptr %".12"
	br label %.11
.10:
	call void @"release Function<async (Int53): Void>"(ptr %"set")
	br label %.free
.11:
	%.20 = load i64, ptr %"count"
	call void @fa_print_integer(i64 %.20)
	call void @fa_write_line(i1 zeroext false)
	call void @"release Function<async (Int53): Void>"(ptr %"set")
	store ptr null, ptr %.answer
	br label %.return
.return:
	%.21 = load ptr, ptr %.answer
	call void @fa_task_return(ptr %.21)
	br label %.free
.free:
	%.22 = call ptr @llvm.coro.free(token %.id, ptr %.frame)
	call void @"short fa_release"(ptr %.22)
	br label %.suspended
.suspended:
	call void @llvm.coro.end(ptr %.frame, i1 false, token none)
	%.23 = load ptr, ptr %.answer
	ret ptr %.23
}

define linkonce_odr hidden void @"release Int53 | String"(ptr %.first) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	br label %.3
.5:
	%.7 = load ptr, ptr %.2
	call void @fa_text_release(ptr %.7)
	br label %.3
.3:
	ret void
}

define hidden ptr @"fa.change"(ptr %.result, ptr %.error, ptr %.argument0, i64 %.argument1) #1 {
	%".caller" = alloca ptr, align 8
	%.answer = alloca ptr, align 8, !coro.outside.frame !0
	%"value" = alloca i64, align 8
	%".9" = alloca { i8, [1 x i64] }, align 8
	%.id = call token @llvm.coro.id(i32 0, ptr %".caller", ptr null, ptr null)
	%.1 = call i64 @llvm.coro.size.i64()
	%.2 = call ptr @fa_allocate(i64 %.1)
	%.frame = call noalias ptr @llvm.coro.begin(token %.id, ptr %.2)
	store ptr null, ptr %".caller"
	store ptr inttoptr (i64 1 to ptr), ptr %.answer
	store i64 %.argument1, ptr %"value"
	%.3 = call zeroext i1 @fa_task_yield(ptr %.frame)
	br i1 %.3, label %.4, label %.5
.4:
	%.7 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.7, label %.suspended [ i8 0, label %.8 i8 1, label %.6 ]
.8:
	br label %.5
.6:
	br label %.free
.5:
	%.10 = load i64, ptr %"value"
	store i8 0, ptr %".9"
	%.11 = getelementptr inbounds i8, ptr %".9", i64 8
	store i64 %.10, ptr %.11
	call void @"release Int53 | String"(ptr %.argument0)
	call void @llvm.memcpy.p0.p0.i64(ptr %.argument0, ptr %".9", i64 16, i1 false)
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
