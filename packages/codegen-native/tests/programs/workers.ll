@.0 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"some" }
@.1 = private unnamed_addr constant { i64, i64, i64, [5 x i8] } { i64 -1, i64 5, i64 5, [5 x i8] c"block" }
@.2 = private unnamed_addr constant [1 x i8] c" "
@.3 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"none" }
@.4 = private unnamed_addr constant { i64, ptr, ptr, ptr } { i64 0, ptr null, ptr null, ptr null }
@.5 = private unnamed_addr constant { i64, i64, i64, [6 x i8] } { i64 -1, i64 6, i64 6, [6 x i8] c"before" }
@.6 = private unnamed_addr constant { i64, i64, i64, [5 x i8] } { i64 -1, i64 5, i64 5, [5 x i8] c"after" }
@.7 = private unnamed_addr constant { i64, i64, i64, [3 x i8] } { i64 -1, i64 3, i64 3, [3 x i8] c"end" }

declare ptr @fa_allocate(i64) nounwind
declare ptr @fa_environment_copy(ptr) nounwind
define linkonce_odr hidden ptr @"short fa_environment_copy"(ptr %0) alwaysinline nounwind {
	%skips = icmp eq ptr %0, null
	br i1 %skips, label %end, label %call
end:
	ret ptr %0
call:
	%result = call ptr @fa_environment_copy(ptr %0)
	ret ptr %result
}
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
declare ptr @fa_observer_create() nounwind
declare void @fa_observer_end(ptr) nounwind
declare void @fa_observer_release(ptr) nounwind
declare void @fa_observer_watch(ptr, ptr, ptr) nounwind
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
declare zeroext i1 @fa_task_drain(ptr) nounwind
declare void @fa_task_release(ptr) nounwind
declare void @fa_task_return(ptr) nounwind
declare ptr @fa_task_send(ptr, ptr, i1 zeroext, ptr, ptr) nounwind
declare zeroext i1 @fa_task_wait(ptr, ptr) nounwind
declare ptr @fa_text_copy(ptr) nounwind
declare zeroext i1 @fa_text_equal(ptr, ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_worker_close(ptr) nounwind
declare void @fa_worker_open(ptr, ptr, ptr, ptr) nounwind
declare ptr @fa_worker_read(ptr, i64) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define hidden void @"fa.put"(ptr %.argument0, i64 %.argument1) #0 {
	%"counter" = alloca ptr, align 8
	%"amount" = alloca i64, align 8
	%".1" = alloca i64, align 8
	%".6" = alloca i64, align 8
	%".10" = alloca ptr, align 8
	store ptr %.argument0, ptr %"counter"
	store i64 %.argument1, ptr %"amount"
	%.2 = load i64, ptr %"amount"
	store i64 %.2, ptr %".1"
	%.3 = load ptr, ptr %"counter"
	%.4 = getelementptr inbounds i8, ptr %.3, i64 16
	%.5 = getelementptr inbounds i8, ptr %.4, i64 16
	call void @llvm.memcpy.p0.p0.i64(ptr %.5, ptr %".1", i64 8, i1 false)
	%.7 = load i64, ptr %"amount"
	store i64 %.7, ptr %".6"
	%.8 = load ptr, ptr %"counter"
	%.9 = getelementptr inbounds i8, ptr %.8, i64 16
	call void @llvm.memcpy.p0.p0.i64(ptr %.9, ptr %".6", i64 8, i1 false)
	store ptr @.0, ptr %".10"
	%.11 = load ptr, ptr %"counter"
	%.12 = getelementptr inbounds i8, ptr %.11, i64 16
	%.13 = getelementptr inbounds i8, ptr %.12, i64 8
	%.14 = load ptr, ptr %.13
	call void @fa_text_release(ptr %.14)
	call void @llvm.memcpy.p0.p0.i64(ptr %.13, ptr %".10", i64 8, i1 false)
	%.15 = load ptr, ptr %"counter"
	call void @"short fa_environment_release"(ptr %.15)
	ret void
}

define hidden void @"discard put"(ptr %.argument0, i64 %.argument1) #0 {
	%"counter" = alloca ptr, align 8
	%"amount" = alloca i64, align 8
	store ptr %.argument0, ptr %"counter"
	store i64 %.argument1, ptr %"amount"
	%.1 = load ptr, ptr %"counter"
	call void @"short fa_environment_release"(ptr %.1)
	ret void
}

define hidden void @"fa.hide"(ptr %.argument0, i64 %.argument1) #0 {
	%"counter" = alloca ptr, align 8
	%"amount" = alloca i64, align 8
	%".1" = alloca i64, align 8
	store ptr %.argument0, ptr %"counter"
	store i64 %.argument1, ptr %"amount"
	%.2 = load i64, ptr %"amount"
	store i64 %.2, ptr %".1"
	%.3 = load ptr, ptr %"counter"
	%.4 = getelementptr inbounds i8, ptr %.3, i64 16
	%.5 = getelementptr inbounds i8, ptr %.4, i64 16
	call void @llvm.memcpy.p0.p0.i64(ptr %.5, ptr %".1", i64 8, i1 false)
	%.6 = load ptr, ptr %"counter"
	call void @"short fa_environment_release"(ptr %.6)
	ret void
}

define hidden void @"discard hide"(ptr %.argument0, i64 %.argument1) #0 {
	%"counter" = alloca ptr, align 8
	%"amount" = alloca i64, align 8
	store ptr %.argument0, ptr %"counter"
	store i64 %.argument1, ptr %"amount"
	%.1 = load ptr, ptr %"counter"
	call void @"short fa_environment_release"(ptr %.1)
	ret void
}

define hidden void @"fa.show"(ptr %.result, ptr %.argument0) #0 {
	%"counter" = alloca ptr, align 8
	%"%0" = alloca i64, align 8
	%"%1" = alloca ptr, align 8
	store ptr %.argument0, ptr %"counter"
	%.1 = load ptr, ptr %"counter"
	%.2 = getelementptr inbounds i8, ptr %.1, i64 40
	%.3 = call ptr @fa_worker_read(ptr %.2, i64 0)
	%.4 = getelementptr inbounds i8, ptr %.3, i64 16
	%.5 = load i64, ptr %.4
	store i64 %.5, ptr %"%0"
	call void @"short fa_environment_release"(ptr %.3)
	%.6 = load ptr, ptr %"counter"
	%.7 = getelementptr inbounds i8, ptr %.6, i64 40
	%.8 = call ptr @fa_worker_read(ptr %.7, i64 1)
	%.9 = getelementptr inbounds i8, ptr %.8, i64 24
	%.10 = load ptr, ptr %.9
	%.11 = call ptr @fa_text_copy(ptr %.10)
	store ptr %.11, ptr %"%1"
	call void @"short fa_environment_release"(ptr %.8)
	call void @fa_print_text(ptr @.1)
	call void @fa_print_literal(ptr @.2, i64 1)
	%.12 = load i64, ptr %"%0"
	call void @fa_print_integer(i64 %.12)
	call void @fa_print_literal(ptr @.2, i64 1)
	%.13 = load ptr, ptr %"%1"
	call void @fa_print_text(ptr %.13)
	call void @fa_write_line(i1 zeroext false)
	store ptr null, ptr %.result
	%.14 = load ptr, ptr %"%1"
	call void @fa_text_release(ptr %.14)
	ret void
}

define linkonce_odr hidden void @"release { state count: Int53, state label: String, hidden: Int53 }"(ptr %.first) #0 {
	%.1 = getelementptr inbounds i8, ptr %.first, i64 8
	%.2 = load ptr, ptr %.1
	call void @fa_text_release(ptr %.2)
	%.3 = getelementptr inbounds i8, ptr %.first, i64 16
	ret void
}

define linkonce_odr hidden void @"close Worker<\22Counter@1f\22, { state count: Int53, state label: String, hidden: Int53 }>"(ptr %.first) #0 {
	call void @"release { state count: Int53, state label: String, hidden: Int53 }"(ptr %.first)
	%.1 = getelementptr inbounds i8, ptr %.first, i64 24
	call void @fa_worker_close(ptr %.1)
	ret void
}

define linkonce_odr hidden void @"copy { state count: Int53, state label: String, hidden: Int53 } to { state count: Int53, state label: String, hidden: Int53 }"(ptr %.first, ptr %.second) #0 {
	%.1 = load i64, ptr %.first
	store i64 %.1, ptr %.second
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	%.3 = getelementptr inbounds i8, ptr %.second, i64 8
	%.4 = load ptr, ptr %.2
	%.5 = call ptr @fa_text_copy(ptr %.4)
	store ptr %.5, ptr %.3
	%.6 = getelementptr inbounds i8, ptr %.first, i64 16
	%.7 = getelementptr inbounds i8, ptr %.second, i64 16
	%.8 = load i64, ptr %.6
	store i64 %.8, ptr %.7
	ret void
}

define linkonce_odr hidden void @"release { state count: Int53, state label: String }"(ptr %.first) #0 {
	%.1 = getelementptr inbounds i8, ptr %.first, i64 8
	%.2 = load ptr, ptr %.1
	call void @fa_text_release(ptr %.2)
	ret void
}

define linkonce_odr hidden ptr @"collect Worker<\22Counter@1f\22, { state count: Int53, state label: String, hidden: Int53 }>"(ptr %.first) #0 {
	%.1 = getelementptr inbounds i8, ptr %.first, i64 16
	%.2 = call ptr @fa_environment_create(i64 16, ptr @"release { state count: Int53, state label: String }")
	%.3 = getelementptr inbounds i8, ptr %.2, i64 16
	%.4 = load i64, ptr %.1
	store i64 %.4, ptr %.3
	%.5 = getelementptr inbounds i8, ptr %.1, i64 8
	%.6 = getelementptr inbounds i8, ptr %.2, i64 24
	%.7 = load ptr, ptr %.5
	%.8 = call ptr @fa_text_copy(ptr %.7)
	store ptr %.8, ptr %.6
	ret ptr %.2
}

define linkonce_odr hidden i64 @"compare Worker<\22Counter@1f\22, { state count: Int53, state label: String, hidden: Int53 }>"(ptr %.first, ptr %.second) #0 {
	%.1 = getelementptr inbounds i8, ptr %.first, i64 16
	%.2 = getelementptr inbounds i8, ptr %.second, i64 16
	%.3 = load i64, ptr %.1
	%.4 = load i64, ptr %.2
	%.5 = icmp eq i64 %.3, %.4
	%.6 = select i1 %.5, i64 0, i64 1
	%.7 = or i64 0, %.6
	%.8 = getelementptr inbounds i8, ptr %.first, i64 24
	%.9 = getelementptr inbounds i8, ptr %.second, i64 24
	%.10 = load ptr, ptr %.8
	%.11 = load ptr, ptr %.9
	%.12 = call zeroext i1 @fa_text_equal(ptr %.10, ptr %.11)
	%.13 = select i1 %.12, i64 0, i64 2
	%.14 = or i64 %.7, %.13
	ret i64 %.14
}

define linkonce_odr hidden void @"release { counter: Worker<\22Counter@1f\22, { state count: Int53, state label: String, hidden: Int53 }> }"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @"short fa_environment_release"(ptr %.1)
	ret void
}

define linkonce_odr hidden ptr @"closure 2 of (value)"(ptr %.environment, ptr %.result, ptr %.error) #0 {
	%.1 = getelementptr inbounds i8, ptr %.environment, i64 16
	%.2 = load ptr, ptr %.1
	call void @"fa.show"(ptr %.result, ptr %.2)
	ret ptr null
}

define linkonce_odr hidden ptr @"start 0 with (value, value)"(ptr %.argument0, i64 %.argument1) #1 {
	%".caller" = alloca ptr, align 8
	%.answer = alloca ptr, align 8, !coro.outside.frame !0
	%".3" = alloca ptr, align 8
	%".4" = alloca i64, align 8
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
	call void @"fa.put"(ptr %.argument0, i64 %.argument1)
	store ptr null, ptr %.answer
	br label %.return
.5:
	call void @"discard put"(ptr %.argument0, i64 %.argument1)
	br label %.6
.6:
	br label %.free
.return:
	%.10 = load ptr, ptr %.answer
	call void @fa_task_return(ptr %.10)
	br label %.free
.free:
	%.11 = call ptr @llvm.coro.free(token %.id, ptr %.frame)
	call void @"short fa_release"(ptr %.11)
	br label %.suspended
.suspended:
	call void @llvm.coro.end(ptr %.frame, i1 false, token none)
	%.12 = load ptr, ptr %.answer
	ret ptr %.12
}

define linkonce_odr hidden void @"release Function<(): Function<(): Void>?>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	%.3 = load ptr, ptr %.2
	call void @"short fa_environment_release"(ptr %.3)
	ret void
}

define linkonce_odr hidden void @"destroy 4"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @"fa.end"(ptr %.1)
	ret void
}

define linkonce_odr hidden ptr @"start 1 with (value, value)"(ptr %.argument0, i64 %.argument1) #1 {
	%".caller" = alloca ptr, align 8
	%.answer = alloca ptr, align 8, !coro.outside.frame !0
	%".3" = alloca ptr, align 8
	%".4" = alloca i64, align 8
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
	call void @"fa.hide"(ptr %.argument0, i64 %.argument1)
	store ptr null, ptr %.answer
	br label %.return
.5:
	call void @"discard hide"(ptr %.argument0, i64 %.argument1)
	br label %.6
.6:
	br label %.free
.return:
	%.10 = load ptr, ptr %.answer
	call void @fa_task_return(ptr %.10)
	br label %.free
.free:
	%.11 = call ptr @llvm.coro.free(token %.id, ptr %.frame)
	call void @"short fa_release"(ptr %.11)
	br label %.suspended
.suspended:
	call void @llvm.coro.end(ptr %.frame, i1 false, token none)
	%.12 = load ptr, ptr %.answer
	ret ptr %.12
}

define hidden ptr @"fa.main"(ptr %.result, ptr %.error) #1 {
	%".caller" = alloca ptr, align 8
	%.answer = alloca ptr, align 8, !coro.outside.frame !0
	%"log is live" = alloca i1, align 1
	%"%0" = alloca { i64, ptr, i64 }, align 8
	%"counter" = alloca ptr, align 8
	%"log" = alloca ptr, align 8
	%"%1" = alloca { ptr, ptr }, align 8
	%".16" = alloca { ptr, ptr }, align 8
	%"first" = alloca ptr, align 8
	%"%2" = alloca i64, align 8
	%"%3" = alloca i64, align 8
	%"second" = alloca ptr, align 8
	%"third" = alloca ptr, align 8
	%.id = call token @llvm.coro.id(i32 0, ptr %".caller", ptr null, ptr null)
	%.1 = call i64 @llvm.coro.size.i64()
	%.2 = call ptr @fa_allocate(i64 %.1)
	%.frame = call noalias ptr @llvm.coro.begin(token %.id, ptr %.2)
	store ptr null, ptr %".caller"
	store ptr inttoptr (i64 1 to ptr), ptr %.answer
	store i64 1, ptr %"%0"
	%.3 = getelementptr inbounds i8, ptr %"%0", i64 8
	store ptr @.3, ptr %.3
	%.4 = getelementptr inbounds i8, ptr %"%0", i64 16
	store i64 0, ptr %.4
	%.5 = call ptr @fa_environment_create(i64 40, ptr @"close Worker<\22Counter@1f\22, { state count: Int53, state label: String, hidden: Int53 }>")
	store ptr %.5, ptr %"counter"
	%.6 = getelementptr inbounds i8, ptr %.5, i64 16
	call void @"copy { state count: Int53, state label: String, hidden: Int53 } to { state count: Int53, state label: String, hidden: Int53 }"(ptr %"%0", ptr %.6)
	%.7 = load ptr, ptr %"counter"
	%.8 = getelementptr inbounds i8, ptr %.7, i64 40
	call void @fa_worker_open(ptr %.7, ptr %.8, ptr @"collect Worker<\22Counter@1f\22, { state count: Int53, state label: String, hidden: Int53 }>", ptr @"compare Worker<\22Counter@1f\22, { state count: Int53, state label: String, hidden: Int53 }>")
	%.9 = call ptr @fa_observer_create()
	store ptr %.9, ptr %"log"
	store i1 true, ptr %"log is live"
	%.10 = call ptr @fa_environment_create(i64 8, ptr @"release { counter: Worker<\22Counter@1f\22, { state count: Int53, state label: String, hidden: Int53 }> }")
	%.11 = getelementptr inbounds i8, ptr %.10, i64 16
	%.12 = load ptr, ptr %"counter"
	%.13 = call ptr @"short fa_environment_copy"(ptr %.12)
	store ptr %.13, ptr %.11
	store ptr @"closure 2 of (value)", ptr %"%1"
	%.14 = getelementptr inbounds i8, ptr %"%1", i64 8
	store ptr %.10, ptr %.14
	%.15 = load ptr, ptr %"log"
	call void @llvm.memcpy.p0.p0.i64(ptr %".16", ptr %"%1", i64 16, i1 false)
	call void @llvm.memset.p0.i64(ptr %"%1", i8 0, i64 16, i1 false)
	%.17 = load ptr, ptr %".16"
	%.18 = getelementptr inbounds i8, ptr %".16", i64 8
	%.19 = load ptr, ptr %.18
	call void @fa_observer_watch(ptr %.15, ptr %.17, ptr %.19)
	%.20 = load ptr, ptr %"counter"
	%.21 = call ptr @"short fa_environment_copy"(ptr %.20)
	%.22 = call ptr @"start 0 with (value, value)"(ptr %.21, i64 7)
	%.23 = getelementptr inbounds i8, ptr %.21, i64 40
	%.24 = call ptr @fa_task_send(ptr %.22, ptr @.4, i1 zeroext false, ptr %.21, ptr %.23)
	store ptr %.24, ptr %"first"
	%.25 = load ptr, ptr %"counter"
	%.26 = getelementptr inbounds i8, ptr %.25, i64 40
	%.27 = call ptr @fa_worker_read(ptr %.26, i64 0)
	%.28 = getelementptr inbounds i8, ptr %.27, i64 16
	%.29 = load i64, ptr %.28
	store i64 %.29, ptr %"%2"
	call void @"short fa_environment_release"(ptr %.27)
	call void @fa_print_text(ptr @.5)
	call void @fa_print_literal(ptr @.2, i64 1)
	%.30 = load i64, ptr %"%2"
	call void @fa_print_integer(i64 %.30)
	call void @fa_write_line(i1 zeroext false)
	%.31 = load ptr, ptr %"first"
	%.32 = call zeroext i1 @fa_task_wait(ptr %.31, ptr %.frame)
	br i1 %.32, label %.33, label %.34
.33:
	%.36 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.36, label %.suspended [ i8 0, label %.37 i8 1, label %.35 ]
.37:
	br label %.34
.35:
	%.38 = load ptr, ptr %"first"
	call void @fa_task_release(ptr %.38)
	call void @"release Function<(): Function<(): Void>?>"(ptr %"%1")
	br label %.39
.39:
	%.43 = call zeroext i1 @fa_task_drain(ptr %.frame)
	br i1 %.43, label %.40, label %.41
.40:
	%.44 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.44, label %.suspended [ i8 0, label %.45 i8 1, label %.42 ]
.45:
	br label %.39
.42:
	unreachable
.41:
	%.46 = load i1, ptr %"log is live"
	br i1 %.46, label %.47, label %.48
.47:
	store i1 false, ptr %"log is live"
	call void @"destroy 4"(ptr %"log")
	br label %.49
.48:
	br label %.49
.49:
	%.50 = load ptr, ptr %"log"
	call void @fa_observer_release(ptr %.50)
	%.51 = load ptr, ptr %"counter"
	call void @"short fa_environment_release"(ptr %.51)
	call void @"release { state count: Int53, state label: String, hidden: Int53 }"(ptr %"%0")
	br label %.free
.34:
	%.52 = load ptr, ptr %"counter"
	%.53 = getelementptr inbounds i8, ptr %.52, i64 40
	%.54 = call ptr @fa_worker_read(ptr %.53, i64 0)
	%.55 = getelementptr inbounds i8, ptr %.54, i64 16
	%.56 = load i64, ptr %.55
	store i64 %.56, ptr %"%3"
	call void @"short fa_environment_release"(ptr %.54)
	call void @fa_print_text(ptr @.6)
	call void @fa_print_literal(ptr @.2, i64 1)
	%.57 = load i64, ptr %"%3"
	call void @fa_print_integer(i64 %.57)
	call void @fa_write_line(i1 zeroext false)
	%.58 = load ptr, ptr %"counter"
	%.59 = call ptr @"short fa_environment_copy"(ptr %.58)
	%.60 = call ptr @"start 1 with (value, value)"(ptr %.59, i64 9)
	%.61 = getelementptr inbounds i8, ptr %.59, i64 40
	%.62 = call ptr @fa_task_send(ptr %.60, ptr @.4, i1 zeroext false, ptr %.59, ptr %.61)
	store ptr %.62, ptr %"second"
	%.63 = load ptr, ptr %"second"
	%.64 = call zeroext i1 @fa_task_wait(ptr %.63, ptr %.frame)
	br i1 %.64, label %.65, label %.66
.65:
	%.68 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.68, label %.suspended [ i8 0, label %.69 i8 1, label %.67 ]
.69:
	br label %.66
.67:
	%.70 = load ptr, ptr %"second"
	call void @fa_task_release(ptr %.70)
	%.71 = load ptr, ptr %"first"
	call void @fa_task_release(ptr %.71)
	call void @"release Function<(): Function<(): Void>?>"(ptr %"%1")
	br label %.72
.72:
	%.76 = call zeroext i1 @fa_task_drain(ptr %.frame)
	br i1 %.76, label %.73, label %.74
.73:
	%.77 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.77, label %.suspended [ i8 0, label %.78 i8 1, label %.75 ]
.78:
	br label %.72
.75:
	unreachable
.74:
	%.79 = load i1, ptr %"log is live"
	br i1 %.79, label %.80, label %.81
.80:
	store i1 false, ptr %"log is live"
	call void @"destroy 4"(ptr %"log")
	br label %.82
.81:
	br label %.82
.82:
	%.83 = load ptr, ptr %"log"
	call void @fa_observer_release(ptr %.83)
	%.84 = load ptr, ptr %"counter"
	call void @"short fa_environment_release"(ptr %.84)
	call void @"release { state count: Int53, state label: String, hidden: Int53 }"(ptr %"%0")
	br label %.free
.66:
	%.85 = load ptr, ptr %"counter"
	%.86 = call ptr @"short fa_environment_copy"(ptr %.85)
	%.87 = call ptr @"start 0 with (value, value)"(ptr %.86, i64 7)
	%.88 = getelementptr inbounds i8, ptr %.86, i64 40
	%.89 = call ptr @fa_task_send(ptr %.87, ptr @.4, i1 zeroext false, ptr %.86, ptr %.88)
	store ptr %.89, ptr %"third"
	%.90 = load ptr, ptr %"third"
	%.91 = call zeroext i1 @fa_task_wait(ptr %.90, ptr %.frame)
	br i1 %.91, label %.92, label %.93
.92:
	%.95 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.95, label %.suspended [ i8 0, label %.96 i8 1, label %.94 ]
.96:
	br label %.93
.94:
	%.97 = load ptr, ptr %"third"
	call void @fa_task_release(ptr %.97)
	%.98 = load ptr, ptr %"second"
	call void @fa_task_release(ptr %.98)
	%.99 = load ptr, ptr %"first"
	call void @fa_task_release(ptr %.99)
	call void @"release Function<(): Function<(): Void>?>"(ptr %"%1")
	br label %.100
.100:
	%.104 = call zeroext i1 @fa_task_drain(ptr %.frame)
	br i1 %.104, label %.101, label %.102
.101:
	%.105 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.105, label %.suspended [ i8 0, label %.106 i8 1, label %.103 ]
.106:
	br label %.100
.103:
	unreachable
.102:
	%.107 = load i1, ptr %"log is live"
	br i1 %.107, label %.108, label %.109
.108:
	store i1 false, ptr %"log is live"
	call void @"destroy 4"(ptr %"log")
	br label %.110
.109:
	br label %.110
.110:
	%.111 = load ptr, ptr %"log"
	call void @fa_observer_release(ptr %.111)
	%.112 = load ptr, ptr %"counter"
	call void @"short fa_environment_release"(ptr %.112)
	call void @"release { state count: Int53, state label: String, hidden: Int53 }"(ptr %"%0")
	br label %.free
.93:
	call void @fa_print_text(ptr @.7)
	call void @fa_write_line(i1 zeroext false)
	%.113 = load ptr, ptr %"third"
	call void @fa_task_release(ptr %.113)
	%.114 = load ptr, ptr %"second"
	call void @fa_task_release(ptr %.114)
	%.115 = load ptr, ptr %"first"
	call void @fa_task_release(ptr %.115)
	call void @"release Function<(): Function<(): Void>?>"(ptr %"%1")
	br label %.116
.116:
	%.120 = call zeroext i1 @fa_task_drain(ptr %.frame)
	br i1 %.120, label %.117, label %.118
.117:
	%.121 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.121, label %.suspended [ i8 0, label %.122 i8 1, label %.119 ]
.122:
	br label %.116
.119:
	unreachable
.118:
	%.123 = load i1, ptr %"log is live"
	br i1 %.123, label %.124, label %.125
.124:
	store i1 false, ptr %"log is live"
	call void @"destroy 4"(ptr %"log")
	br label %.126
.125:
	br label %.126
.126:
	%.127 = load ptr, ptr %"log"
	call void @fa_observer_release(ptr %.127)
	%.128 = load ptr, ptr %"counter"
	call void @"short fa_environment_release"(ptr %.128)
	call void @"release { state count: Int53, state label: String, hidden: Int53 }"(ptr %"%0")
	store ptr null, ptr %.answer
	br label %.return
.return:
	%.129 = load ptr, ptr %.answer
	call void @fa_task_return(ptr %.129)
	br label %.free
.free:
	%.130 = call ptr @llvm.coro.free(token %.id, ptr %.frame)
	call void @"short fa_release"(ptr %.130)
	br label %.suspended
.suspended:
	call void @llvm.coro.end(ptr %.frame, i1 false, token none)
	%.131 = load ptr, ptr %.answer
	ret ptr %.131
}

define hidden void @"fa.end"(ptr %.argument0) #0 {
	%"value" = alloca ptr, align 8
	store ptr %.argument0, ptr %"value"
	%.1 = load ptr, ptr %"value"
	call void @fa_observer_end(ptr %.1)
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
