@.0 = private unnamed_addr constant { i64, i64, i64, [5 x i8] } { i64 -1, i64 5, i64 5, [5 x i8] c"items" }
@.1 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"ends" }
@.2 = private unnamed_addr constant [1 x i8] c" "
@.3 = private unnamed_addr constant { i64, i64, i64, [6 x i8] } { i64 -1, i64 6, i64 6, [6 x i8] c"cleans" }

declare ptr @fa_allocate(i64) nounwind
declare ptr @fa_allocate_items(i64, i64) nounwind
declare ptr @fa_array_open(ptr, i64, i64, i64) nounwind
declare ptr @fa_environment_create(i64, ptr) nounwind
declare void @fa_environment_release(ptr) nounwind
declare ptr @fa_observer_create() nounwind
declare void @fa_observer_end(ptr) nounwind
declare void @fa_observer_release(ptr) nounwind
declare void @fa_observer_watch(ptr, ptr, ptr) nounwind
declare void @fa_open_tasks() nounwind
declare void @fa_print_integer(i64) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_text(ptr) nounwind
declare void @fa_release(ptr) nounwind
declare ptr @fa_run_tasks() nounwind
declare void @fa_source_change(ptr, ptr, i64) nounwind
declare ptr @fa_source_part(ptr, ptr, i64) nounwind
declare void @fa_source_read(ptr, ptr, i64) nounwind
declare void @fa_source_release(ptr) nounwind
declare zeroext i1 @fa_task_drain(ptr) nounwind
declare void @fa_task_return(ptr) nounwind
declare zeroext i1 @fa_task_yield(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden void @"release Source"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @fa_source_release(ptr %.1)
	ret void
}

define linkonce_odr hidden void @"release Source?"(ptr %.first) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	call void @"release Source"(ptr %.2)
	br label %.3
.5:
	br label %.3
.3:
	ret void
}

define linkonce_odr hidden void @"release { items: Source? }"(ptr %.first) #0 {
	call void @"release Source?"(ptr %.first)
	ret void
}

define linkonce_odr hidden void @"move Source to Source?"(ptr %.first, ptr %.second) #0 {
	store i8 0, ptr %.second
	%.1 = getelementptr inbounds i8, ptr %.second, i64 8
	call void @llvm.memcpy.p0.p0.i64(ptr %.1, ptr %.first, i64 8, i1 false)
	call void @llvm.memset.p0.i64(ptr %.first, i8 0, i64 8, i1 false)
	ret void
}

define linkonce_odr hidden ptr @"closure 1 of (place of { state items: Array<Int64>, #%source: Source }, value)"(ptr %.environment, ptr %.result, ptr %.error) #0 {
	%.1 = getelementptr inbounds i8, ptr %.environment, i64 32
	%.2 = load ptr, ptr %.1
	%.3 = getelementptr inbounds i8, ptr %.environment, i64 16
	call void @"fa.show"(ptr %.result, ptr %.2, ptr %.3)
	ret ptr null
}

define linkonce_odr hidden void @"release Function<(): Function<(): Void>?>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	%.3 = load ptr, ptr %.2
	call void @fa_environment_release(ptr %.3)
	ret void
}

define linkonce_odr hidden void @"destroy 3"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @"fa.end"(ptr %.1)
	ret void
}

define linkonce_odr hidden void @"release Array<Int64>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @fa_release(ptr %.1)
	ret void
}

define linkonce_odr hidden void @"release { state items: Array<Int64>, #%source: Source }"(ptr %.first) #0 {
	call void @"release Array<Int64>"(ptr %.first)
	%.1 = getelementptr inbounds i8, ptr %.first, i64 24
	call void @"release Source"(ptr %.1)
	ret void
}

define hidden ptr @"fa.main"(ptr %.result, ptr %.error) #1 {
	%".caller" = alloca ptr, align 8
	%.answer = alloca ptr, align 8, !coro.outside.frame !0
	%"log is live" = alloca i1, align 1
	%"%0" = alloca ptr, align 8
	%"numbers" = alloca { ptr, i64, i64 }, align 8
	%"list" = alloca { { ptr, i64, i64 }, ptr }, align 8
	%"log" = alloca ptr, align 8
	%"%1" = alloca ptr, align 8
	%".11" = alloca [1 x { i64, ptr }], align 8
	%"%2" = alloca { ptr, ptr }, align 8
	%".19" = alloca { ptr, ptr }, align 8
	%".29" = alloca [2 x { i64, ptr }], align 8
	%".39" = alloca [3 x { i64, ptr }], align 8
	%".44" = alloca i256, align 16
	%".47" = alloca i64, align 8
	%.id = call token @llvm.coro.id(i32 0, ptr %".caller", ptr null, ptr null)
	%.1 = call i64 @llvm.coro.size.i64()
	%.2 = call ptr @fa_allocate(i64 %.1)
	%.frame = call noalias ptr @llvm.coro.begin(token %.id, ptr %.2)
	store ptr null, ptr %".caller"
	store ptr inttoptr (i64 1 to ptr), ptr %.answer
	store ptr null, ptr %"%0"
	%.3 = call ptr @fa_allocate_items(i64 1, i64 8)
	store ptr %.3, ptr %"numbers"
	%.4 = getelementptr inbounds i8, ptr %"numbers", i64 8
	store i64 1, ptr %.4
	%.5 = getelementptr inbounds i8, ptr %"numbers", i64 16
	store i64 1, ptr %.5
	%.6 = load ptr, ptr %"numbers"
	%.7 = getelementptr inbounds i64, ptr %.6, i64 0
	store i64 0, ptr %.7
	call void @llvm.memcpy.p0.p0.i64(ptr %"list", ptr %"numbers", i64 24, i1 false)
	call void @llvm.memset.p0.i64(ptr %"numbers", i8 0, i64 24, i1 false)
	%.8 = getelementptr inbounds i8, ptr %"list", i64 24
	call void @llvm.memcpy.p0.p0.i64(ptr %.8, ptr %"%0", i64 8, i1 false)
	call void @llvm.memset.p0.i64(ptr %"%0", i8 0, i64 8, i1 false)
	%.9 = call ptr @fa_observer_create()
	store ptr %.9, ptr %"log"
	store i1 true, ptr %"log is live"
	%.10 = getelementptr inbounds i8, ptr %"list", i64 24
	store i64 0, ptr %".11"
	%.12 = getelementptr inbounds i8, ptr %".11", i64 8
	store ptr @.0, ptr %.12
	%.13 = call ptr @fa_source_part(ptr %.10, ptr %".11", i64 1)
	store ptr %.13, ptr %"%1"
	%.14 = call ptr @fa_environment_create(i64 24, ptr @"release { items: Source? }")
	%.15 = getelementptr inbounds i8, ptr %.14, i64 32
	store ptr %"list", ptr %.15
	%.16 = getelementptr inbounds i8, ptr %.14, i64 16
	call void @"move Source to Source?"(ptr %"%1", ptr %.16)
	store ptr @"closure 1 of (place of { state items: Array<Int64>, #%source: Source }, value)", ptr %"%2"
	%.17 = getelementptr inbounds i8, ptr %"%2", i64 8
	store ptr %.14, ptr %.17
	%.18 = load ptr, ptr %"log"
	call void @llvm.memcpy.p0.p0.i64(ptr %".19", ptr %"%2", i64 16, i1 false)
	call void @llvm.memset.p0.i64(ptr %"%2", i8 0, i64 16, i1 false)
	%.20 = load ptr, ptr %".19"
	%.21 = getelementptr inbounds i8, ptr %".19", i64 8
	%.22 = load ptr, ptr %.21
	call void @fa_observer_watch(ptr %.18, ptr %.20, ptr %.22)
	%.23 = getelementptr inbounds i8, ptr %"list", i64 24
	%.24 = load ptr, ptr %.23
	%.25 = icmp ne ptr %.24, null
	br i1 %.25, label %.26, label %.27
.26:
	store i64 0, ptr %".29"
	%.30 = getelementptr inbounds i8, ptr %".29", i64 8
	store ptr @.0, ptr %.30
	%.31 = getelementptr inbounds i8, ptr %".29", i64 16
	store i64 1, ptr %.31
	%.32 = getelementptr inbounds i8, ptr %".29", i64 24
	store ptr null, ptr %.32
	call void @fa_source_change(ptr %.24, ptr %".29", i64 2)
	br label %.28
.27:
	br label %.28
.28:
	%.33 = getelementptr inbounds i8, ptr %"list", i64 24
	%.34 = load ptr, ptr %.33
	%.35 = icmp ne ptr %.34, null
	br i1 %.35, label %.36, label %.37
.36:
	store i64 0, ptr %".39"
	%.40 = getelementptr inbounds i8, ptr %".39", i64 8
	store ptr @.0, ptr %.40
	%.41 = getelementptr inbounds i8, ptr %".39", i64 16
	store i64 2, ptr %.41
	%.42 = getelementptr inbounds i8, ptr %".39", i64 24
	store ptr null, ptr %.42
	%.43 = zext i8 1 to i256
	store i256 %.43, ptr %".44"
	%.45 = getelementptr inbounds i8, ptr %".39", i64 32
	store i64 4, ptr %.45
	%.46 = getelementptr inbounds i8, ptr %".39", i64 40
	store ptr %".44", ptr %.46
	call void @fa_source_change(ptr %.34, ptr %".39", i64 3)
	br label %.38
.37:
	br label %.38
.38:
	store i64 0, ptr %".47"
	%.48 = getelementptr inbounds i8, ptr %"list", i64 8
	%.49 = load i64, ptr %.48
	%.50 = call ptr @fa_array_open(ptr %"list", i64 %.49, i64 8, i64 4)
	call void @llvm.memcpy.p0.p0.i64(ptr %.50, ptr %".47", i64 8, i1 false)
	%.51 = call zeroext i1 @fa_task_yield(ptr %.frame)
	br i1 %.51, label %.52, label %.53
.52:
	%.55 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.55, label %.suspended [ i8 0, label %.56 i8 1, label %.54 ]
.56:
	br label %.53
.54:
	call void @"release Function<(): Function<(): Void>?>"(ptr %"%2")
	call void @"release Source"(ptr %"%1")
	br label %.57
.57:
	%.61 = call zeroext i1 @fa_task_drain(ptr %.frame)
	br i1 %.61, label %.58, label %.59
.58:
	%.62 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.62, label %.suspended [ i8 0, label %.63 i8 1, label %.60 ]
.63:
	br label %.57
.60:
	unreachable
.59:
	%.64 = load i1, ptr %"log is live"
	br i1 %.64, label %.65, label %.66
.65:
	store i1 false, ptr %"log is live"
	call void @"destroy 3"(ptr %"log")
	br label %.67
.66:
	br label %.67
.67:
	%.68 = load ptr, ptr %"log"
	call void @fa_observer_release(ptr %.68)
	call void @"release { state items: Array<Int64>, #%source: Source }"(ptr %"list")
	call void @"release Array<Int64>"(ptr %"numbers")
	call void @"release Source"(ptr %"%0")
	br label %.free
.53:
	call void @fa_print_text(ptr @.1)
	call void @fa_write_line(i1 zeroext false)
	call void @"release Function<(): Function<(): Void>?>"(ptr %"%2")
	call void @"release Source"(ptr %"%1")
	br label %.69
.69:
	%.73 = call zeroext i1 @fa_task_drain(ptr %.frame)
	br i1 %.73, label %.70, label %.71
.70:
	%.74 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.74, label %.suspended [ i8 0, label %.75 i8 1, label %.72 ]
.75:
	br label %.69
.72:
	unreachable
.71:
	%.76 = load i1, ptr %"log is live"
	br i1 %.76, label %.77, label %.78
.77:
	store i1 false, ptr %"log is live"
	call void @"destroy 3"(ptr %"log")
	br label %.79
.78:
	br label %.79
.79:
	%.80 = load ptr, ptr %"log"
	call void @fa_observer_release(ptr %.80)
	call void @"release { state items: Array<Int64>, #%source: Source }"(ptr %"list")
	call void @"release Array<Int64>"(ptr %"numbers")
	call void @"release Source"(ptr %"%0")
	store ptr null, ptr %.answer
	br label %.return
.return:
	%.81 = load ptr, ptr %.answer
	call void @fa_task_return(ptr %.81)
	br label %.free
.free:
	%.82 = call ptr @llvm.coro.free(token %.id, ptr %.frame)
	call void @fa_release(ptr %.82)
	br label %.suspended
.suspended:
	call void @llvm.coro.end(ptr %.frame, i1 false, token none)
	%.83 = load ptr, ptr %.answer
	ret ptr %.83
}

define linkonce_odr hidden ptr @"closure 2 of ()"(ptr %.environment, ptr %.result, ptr %.error) #0 {
	call void @"fa.clean"()
	ret ptr null
}

define linkonce_odr hidden void @"move Function<(): Void> to Function<(): Void>?"(ptr %.first, ptr %.second) #0 {
	store i8 0, ptr %.second
	%.1 = getelementptr inbounds i8, ptr %.second, i64 8
	call void @llvm.memcpy.p0.p0.i64(ptr %.1, ptr %.first, i64 16, i1 false)
	call void @llvm.memset.p0.i64(ptr %.first, i8 0, i64 16, i1 false)
	ret void
}

define linkonce_odr hidden void @"release Function<(): Void>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	%.3 = load ptr, ptr %.2
	call void @fa_environment_release(ptr %.3)
	ret void
}

define hidden void @"fa.show"(ptr %.result, ptr %.argument0, ptr %.argument1) #0 {
	%".7" = alloca [1 x { i64, ptr }], align 8
	%".15" = alloca [2 x { i64, ptr }], align 8
	%".18" = alloca i256, align 16
	%"count" = alloca i64, align 8
	%"cleanup" = alloca { ptr, ptr }, align 8
	%.1 = load i8, ptr %.argument1
	%.2 = icmp eq i8 %.1, 0
	br i1 %.2, label %.3, label %.4
.3:
	%.6 = getelementptr inbounds i8, ptr %.argument1, i64 8
	store i64 1, ptr %".7"
	%.8 = getelementptr inbounds i8, ptr %".7", i64 8
	store ptr null, ptr %.8
	call void @fa_source_read(ptr %.6, ptr %".7", i64 1)
	br label %.5
.4:
	br label %.5
.5:
	%.9 = load i8, ptr %.argument1
	%.10 = icmp eq i8 %.9, 0
	br i1 %.10, label %.11, label %.12
.11:
	%.14 = getelementptr inbounds i8, ptr %.argument1, i64 8
	store i64 2, ptr %".15"
	%.16 = getelementptr inbounds i8, ptr %".15", i64 8
	store ptr null, ptr %.16
	%.17 = zext i8 0 to i256
	store i256 %.17, ptr %".18"
	%.19 = getelementptr inbounds i8, ptr %".15", i64 16
	store i64 4, ptr %.19
	%.20 = getelementptr inbounds i8, ptr %".15", i64 24
	store ptr %".18", ptr %.20
	call void @fa_source_read(ptr %.14, ptr %".15", i64 2)
	br label %.13
.12:
	br label %.13
.13:
	%.21 = getelementptr inbounds i8, ptr %.argument0, i64 8
	%.22 = load i64, ptr %.21
	store i64 %.22, ptr %"count"
	%.23 = load i64, ptr %"count"
	call void @fa_print_integer(i64 %.23)
	call void @fa_print_literal(ptr @.2, i64 1)
	%.24 = load ptr, ptr %.argument0
	%.25 = getelementptr inbounds i64, ptr %.24, i64 0
	%.26 = load i64, ptr %.25
	call void @fa_print_integer(i64 %.26)
	call void @fa_write_line(i1 zeroext false)
	store ptr @"closure 2 of ()", ptr %"cleanup"
	%.27 = getelementptr inbounds i8, ptr %"cleanup", i64 8
	store ptr null, ptr %.27
	call void @"move Function<(): Void> to Function<(): Void>?"(ptr %"cleanup", ptr %.result)
	call void @"release Function<(): Void>"(ptr %"cleanup")
	ret void
}

define hidden void @"fa.clean"() #0 {
	call void @fa_print_text(ptr @.3)
	call void @fa_write_line(i1 zeroext false)
	ret void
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
