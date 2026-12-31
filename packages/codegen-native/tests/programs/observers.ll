@.0 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"ends" }
@.1 = private unnamed_addr constant [1 x i8] c" "
@.2 = private unnamed_addr constant { i64, i64, i64, [6 x i8] } { i64 -1, i64 6, i64 6, [6 x i8] c"cleans" }

declare ptr @fa_allocate(i64) nounwind
declare ptr @fa_allocate_items(i64, i64) nounwind
define linkonce_odr hidden ptr @"short fa_allocate_items"(i64 %0, i64 %1) alwaysinline nounwind {
	%skips = icmp eq i64 %0, 0
	br i1 %skips, label %end, label %call
end:
	ret ptr null
call:
	%result = call ptr @fa_allocate_items(i64 %0, i64 %1)
	ret ptr %result
}
declare ptr @fa_array_open(ptr, i64, i64, i64) nounwind
define linkonce_odr hidden ptr @"short fa_array_open"(ptr %0, i64 %1, i64 %2, i64 %3) alwaysinline nounwind {
	%place = getelementptr i8, ptr %0, i64 8
	%length = load i64, ptr %place
	%limit = getelementptr i8, ptr %0, i64 16
	%capacity = load i64, ptr %limit
	%fits = icmp ult i64 %length, %capacity
	%ends = icmp eq i64 %1, %length
	%skips = and i1 %fits, %ends
	br i1 %skips, label %end, label %call
end:
	%longer = add i64 %length, 1
	store i64 %longer, ptr %place
	%items = load ptr, ptr %0
	%offset = mul i64 %length, %2
	%room = getelementptr i8, ptr %items, i64 %offset
	ret ptr %room
call:
	%result = call ptr @fa_array_open(ptr %0, i64 %1, i64 %2, i64 %3)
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

define linkonce_odr hidden void @"release { %items: Source? }"(ptr %.first) #0 {
	call void @"release Source?"(ptr %.first)
	ret void
}

define linkonce_odr hidden ptr @"closure 1 of (value, place of Array<Int64>)"(ptr %.environment, ptr %.result, ptr %.error) #0 {
	%.1 = getelementptr inbounds i8, ptr %.environment, i64 16
	%.2 = getelementptr inbounds i8, ptr %.environment, i64 32
	%.3 = load ptr, ptr %.2
	call void @"fa.show"(ptr %.result, ptr %.1, ptr %.3)
	ret ptr null
}

define linkonce_odr hidden void @"release Function<(): Function<(): Void>?>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	%.3 = load ptr, ptr %.2
	call void @"short fa_environment_release"(ptr %.3)
	ret void
}

define linkonce_odr hidden void @"destroy 3"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @"fa.end"(ptr %.1)
	ret void
}

define linkonce_odr hidden void @"release Array<Int64>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @"short fa_release"(ptr %.1)
	ret void
}

define hidden ptr @"fa.main"(ptr %.result, ptr %.error) #1 {
	%".caller" = alloca ptr, align 8
	%.answer = alloca ptr, align 8, !coro.outside.frame !0
	%"log is live" = alloca i1, align 1
	%"%items" = alloca ptr, align 8
	%"items" = alloca { ptr, i64, i64 }, align 8
	%"log" = alloca ptr, align 8
	%"%0" = alloca { i8, [1 x i64] }, align 8
	%".9" = alloca [0 x { i64, ptr }], align 8
	%"%1" = alloca { ptr, ptr }, align 8
	%".17" = alloca { ptr, ptr }, align 8
	%".26" = alloca [1 x { i64, ptr }], align 8
	%".33" = alloca [2 x { i64, ptr }], align 8
	%".36" = alloca i256, align 16
	%".39" = alloca i64, align 8
	%.id = call token @llvm.coro.id(i32 0, ptr %".caller", ptr null, ptr null)
	%.1 = call i64 @llvm.coro.size.i64()
	%.2 = call ptr @fa_allocate(i64 %.1)
	%.frame = call noalias ptr @llvm.coro.begin(token %.id, ptr %.2)
	store ptr null, ptr %".caller"
	store ptr inttoptr (i64 1 to ptr), ptr %.answer
	store ptr null, ptr %"%items"
	%.3 = call ptr @"short fa_allocate_items"(i64 1, i64 8)
	store ptr %.3, ptr %"items"
	%.4 = getelementptr inbounds i8, ptr %"items", i64 8
	store i64 1, ptr %.4
	%.5 = getelementptr inbounds i8, ptr %"items", i64 16
	store i64 1, ptr %.5
	%.6 = load ptr, ptr %"items"
	%.7 = getelementptr inbounds i64, ptr %.6, i64 0
	store i64 0, ptr %.7
	%.8 = call ptr @fa_observer_create()
	store ptr %.8, ptr %"log"
	store i1 true, ptr %"log is live"
	%.10 = call ptr @fa_source_part(ptr %"%items", ptr %".9", i64 0)
	store i8 0, ptr %"%0"
	%.11 = getelementptr inbounds i8, ptr %"%0", i64 8
	store ptr %.10, ptr %.11
	%.12 = call ptr @fa_environment_create(i64 24, ptr @"release { %items: Source? }")
	%.13 = getelementptr inbounds i8, ptr %.12, i64 32
	store ptr %"items", ptr %.13
	%.14 = getelementptr inbounds i8, ptr %.12, i64 16
	call void @llvm.memcpy.p0.p0.i64(ptr %.14, ptr %"%0", i64 16, i1 false)
	call void @llvm.memset.p0.i64(ptr %"%0", i8 0, i64 16, i1 false)
	store ptr @"closure 1 of (value, place of Array<Int64>)", ptr %"%1"
	%.15 = getelementptr inbounds i8, ptr %"%1", i64 8
	store ptr %.12, ptr %.15
	%.16 = load ptr, ptr %"log"
	call void @llvm.memcpy.p0.p0.i64(ptr %".17", ptr %"%1", i64 16, i1 false)
	call void @llvm.memset.p0.i64(ptr %"%1", i8 0, i64 16, i1 false)
	%.18 = load ptr, ptr %".17"
	%.19 = getelementptr inbounds i8, ptr %".17", i64 8
	%.20 = load ptr, ptr %.19
	call void @fa_observer_watch(ptr %.16, ptr %.18, ptr %.20)
	%.21 = load ptr, ptr %"%items"
	%.22 = icmp ne ptr %.21, null
	br i1 %.22, label %.23, label %.24
.23:
	store i64 1, ptr %".26"
	%.27 = getelementptr inbounds i8, ptr %".26", i64 8
	store ptr null, ptr %.27
	call void @fa_source_change(ptr %.21, ptr %".26", i64 1)
	br label %.25
.24:
	br label %.25
.25:
	%.28 = load ptr, ptr %"%items"
	%.29 = icmp ne ptr %.28, null
	br i1 %.29, label %.30, label %.31
.30:
	store i64 2, ptr %".33"
	%.34 = getelementptr inbounds i8, ptr %".33", i64 8
	store ptr null, ptr %.34
	%.35 = zext i8 1 to i256
	store i256 %.35, ptr %".36"
	%.37 = getelementptr inbounds i8, ptr %".33", i64 16
	store i64 4, ptr %.37
	%.38 = getelementptr inbounds i8, ptr %".33", i64 24
	store ptr %".36", ptr %.38
	call void @fa_source_change(ptr %.28, ptr %".33", i64 2)
	br label %.32
.31:
	br label %.32
.32:
	store i64 0, ptr %".39"
	%.40 = getelementptr inbounds i8, ptr %"items", i64 8
	%.41 = load i64, ptr %.40
	%.42 = call ptr @"short fa_array_open"(ptr %"items", i64 %.41, i64 8, i64 4)
	call void @llvm.memcpy.p0.p0.i64(ptr %.42, ptr %".39", i64 8, i1 false)
	%.43 = call zeroext i1 @fa_task_yield(ptr %.frame)
	br i1 %.43, label %.44, label %.45
.44:
	%.47 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.47, label %.suspended [ i8 0, label %.48 i8 1, label %.46 ]
.48:
	br label %.45
.46:
	call void @"release Function<(): Function<(): Void>?>"(ptr %"%1")
	call void @"release Source?"(ptr %"%0")
	br label %.49
.49:
	%.53 = call zeroext i1 @fa_task_drain(ptr %.frame)
	br i1 %.53, label %.50, label %.51
.50:
	%.54 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.54, label %.suspended [ i8 0, label %.55 i8 1, label %.52 ]
.55:
	br label %.49
.52:
	unreachable
.51:
	%.56 = load i1, ptr %"log is live"
	br i1 %.56, label %.57, label %.58
.57:
	store i1 false, ptr %"log is live"
	call void @"destroy 3"(ptr %"log")
	br label %.59
.58:
	br label %.59
.59:
	%.60 = load ptr, ptr %"log"
	call void @fa_observer_release(ptr %.60)
	call void @"release Array<Int64>"(ptr %"items")
	call void @"release Source"(ptr %"%items")
	br label %.free
.45:
	call void @fa_print_text(ptr @.0)
	call void @fa_write_line(i1 zeroext false)
	call void @"release Function<(): Function<(): Void>?>"(ptr %"%1")
	call void @"release Source?"(ptr %"%0")
	br label %.61
.61:
	%.65 = call zeroext i1 @fa_task_drain(ptr %.frame)
	br i1 %.65, label %.62, label %.63
.62:
	%.66 = call i8 @llvm.coro.suspend(token none, i1 false)
	switch i8 %.66, label %.suspended [ i8 0, label %.67 i8 1, label %.64 ]
.67:
	br label %.61
.64:
	unreachable
.63:
	%.68 = load i1, ptr %"log is live"
	br i1 %.68, label %.69, label %.70
.69:
	store i1 false, ptr %"log is live"
	call void @"destroy 3"(ptr %"log")
	br label %.71
.70:
	br label %.71
.71:
	%.72 = load ptr, ptr %"log"
	call void @fa_observer_release(ptr %.72)
	call void @"release Array<Int64>"(ptr %"items")
	call void @"release Source"(ptr %"%items")
	store ptr null, ptr %.answer
	br label %.return
.return:
	%.73 = load ptr, ptr %.answer
	call void @fa_task_return(ptr %.73)
	br label %.free
.free:
	%.74 = call ptr @llvm.coro.free(token %.id, ptr %.frame)
	call void @"short fa_release"(ptr %.74)
	br label %.suspended
.suspended:
	call void @llvm.coro.end(ptr %.frame, i1 false, token none)
	%.75 = load ptr, ptr %.answer
	ret ptr %.75
}

define linkonce_odr hidden ptr @"closure 2 of ()"(ptr %.environment, ptr %.result, ptr %.error) #0 {
	call void @"fa.clean"()
	ret ptr null
}

define linkonce_odr hidden void @"move Function<(): Void> to Function<(): Void>?"(ptr %.first, ptr %.second) #0 {
	call void @llvm.memcpy.p0.p0.i64(ptr %.second, ptr %.first, i64 16, i1 false)
	call void @llvm.memset.p0.i64(ptr %.first, i8 0, i64 16, i1 false)
	ret void
}

define linkonce_odr hidden void @"release Function<(): Void>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	%.3 = load ptr, ptr %.2
	call void @"short fa_environment_release"(ptr %.3)
	ret void
}

define hidden void @"fa.show"(ptr %.result, ptr %.argument0, ptr %.argument1) #0 {
	%".7" = alloca [1 x { i64, ptr }], align 8
	%".15" = alloca [2 x { i64, ptr }], align 8
	%".18" = alloca i256, align 16
	%"count" = alloca i64, align 8
	%"cleanup" = alloca { ptr, ptr }, align 8
	%.1 = load i8, ptr %.argument0
	%.2 = icmp eq i8 %.1, 0
	br i1 %.2, label %.3, label %.4
.3:
	%.6 = getelementptr inbounds i8, ptr %.argument0, i64 8
	store i64 1, ptr %".7"
	%.8 = getelementptr inbounds i8, ptr %".7", i64 8
	store ptr null, ptr %.8
	call void @fa_source_read(ptr %.6, ptr %".7", i64 1)
	br label %.5
.4:
	br label %.5
.5:
	%.9 = load i8, ptr %.argument0
	%.10 = icmp eq i8 %.9, 0
	br i1 %.10, label %.11, label %.12
.11:
	%.14 = getelementptr inbounds i8, ptr %.argument0, i64 8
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
	%.21 = getelementptr inbounds i8, ptr %.argument1, i64 8
	%.22 = load i64, ptr %.21
	store i64 %.22, ptr %"count"
	%.23 = load i64, ptr %"count"
	call void @fa_print_integer(i64 %.23)
	call void @fa_print_literal(ptr @.1, i64 1)
	%.24 = load ptr, ptr %.argument1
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
	call void @fa_print_text(ptr @.2)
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
