@.0 = private unnamed_addr constant { i64, i64, i64, [5 x i8] } { i64 -1, i64 5, i64 3, [5 x i8] c"\C3\A9t\C3\A9" }
@.1 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"-1.5" }
@.2 = private unnamed_addr constant { i64, i64, i64, [15 x i8] } { i64 -1, i64 15, i64 15, [15 x i8] c"FA_NO_SUCH_NAME" }
@.3 = private unnamed_addr constant [1 x i8] c" "
@.4 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"true" }
@.5 = private unnamed_addr constant { i64, i64, i64, [5 x i8] } { i64 -1, i64 5, i64 5, [5 x i8] c"false" }
@.6 = private unnamed_addr constant [1 x i8] c"["
@.7 = private unnamed_addr constant [2 x i8] c", "
@.8 = private unnamed_addr constant [1 x i8] c"]"
@.9 = private unnamed_addr constant [6 x i8] c"{ x = "
@.10 = private unnamed_addr constant [8 x i8] c", tag = "
@.11 = private unnamed_addr constant [2 x i8] c" }"

declare double @"atof"(ptr)
declare ptr @"getenv"(ptr)
declare ptr @"memcpy"(ptr, ptr, i64)
declare void @"qsort"(ptr, i64, i64, ptr)
declare i64 @"strlen"(ptr)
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
declare void @fa_flush() nounwind
declare void @fa_print_float(double) nounwind
declare void @fa_print_integer(i64) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_single(double) nounwind
declare void @fa_print_text(ptr) nounwind
declare void @fa_print_wide_integer(ptr) nounwind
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
declare ptr @fa_text_to_c(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define hidden i64 @"fa.length"(ptr %.argument0) #0 {
	%.1 = call ptr @fa_text_to_c(ptr %.argument0)
	call void @fa_flush()
	%.2 = call i64 @"strlen"(ptr %.1)
	call void @"short fa_release"(ptr %.1)
	ret i64 %.2
}

define hidden double @"fa.parse"(ptr %.argument0) #0 {
	%.1 = call ptr @fa_text_to_c(ptr %.argument0)
	call void @fa_flush()
	%.2 = call double @"atof"(ptr %.1)
	call void @"short fa_release"(ptr %.1)
	ret double %.2
}

define hidden void @"fa.find"(ptr %.result, ptr %.argument0) #0 {
	%.1 = call ptr @fa_text_to_c(ptr %.argument0)
	call void @fa_flush()
	%.2 = call ptr @"getenv"(ptr %.1)
	call void @"short fa_release"(ptr %.1)
	store ptr %.2, ptr %.result
	ret void
}

define linkonce_odr hidden i32 @"callback descending"(ptr %.argument0, ptr %.argument1) #0 {
	%".1" = alloca i32, align 4
	%.2 = call i32 @"fa.descending"(ptr %.argument0, ptr %.argument1)
	ret i32 %.2
}

define hidden void @"fa.sort"(ptr %.argument0, i64 %.argument1, i64 %.argument2) #0 {
	%.1 = load ptr, ptr %.argument0
	call void @fa_flush()
	call void @"qsort"(ptr %.1, i64 %.argument1, i64 %.argument2, ptr @"callback descending")
	ret void
}

define hidden ptr @"fa.copy_point"(ptr %.argument0, ptr %.argument1, i64 %.argument2) #0 {
	call void @fa_flush()
	%.1 = call ptr @"memcpy"(ptr %.argument0, ptr %.argument1, i64 %.argument2)
	ret ptr %.1
}

define hidden i32 @"fa.item"(ptr %.argument0) #0 {
	%.1 = load i32, ptr %.argument0
	ret i32 %.1
}

define hidden i32 @"fa.descending"(ptr %.argument0, ptr %.argument1) #0 {
	%"a" = alloca ptr, align 8
	%"b" = alloca ptr, align 8
	%"first" = alloca i32, align 4
	%"second" = alloca i32, align 4
	%"above" = alloca i1, align 1
	store ptr %.argument0, ptr %"a"
	store ptr %.argument1, ptr %"b"
	%.1 = load ptr, ptr %"a"
	%.2 = call i32 @"fa.item"(ptr %.1)
	store i32 %.2, ptr %"first"
	%.3 = load ptr, ptr %"b"
	%.4 = call i32 @"fa.item"(ptr %.3)
	store i32 %.4, ptr %"second"
	%.5 = load i32, ptr %"first"
	%.6 = load i32, ptr %"second"
	%.7 = icmp sgt i32 %.5, %.6
	store i1 %.7, ptr %"above"
	%.8 = load i1, ptr %"above"
	br i1 %.8, label %.9, label %.10
.9:
	ret i32 -1
.10:
	br label %.11
.11:
	ret i32 1
}

define linkonce_odr hidden zeroext i1 @"equal None and None"(ptr %.first, ptr %.second) #0 {
	ret i1 true
}

define linkonce_odr hidden zeroext i1 @"equal Pointer? and None"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = icmp eq ptr %.1, null
	%.3 = zext i1 %.2 to i8
	%.4 = icmp eq i8 %.3, 1
	%.5 = and i1 %.4, true
	br i1 %.5, label %.6, label %.7
.6:
	%.8 = call zeroext i1 @"equal None and None"(ptr %.first, ptr %.second)
	ret i1 %.8
.7:
	ret i1 false
}

define linkonce_odr hidden void @"print Array<Int32>"(ptr %.first) #0 {
	%".3" = alloca i64, align 8
	call void @fa_print_literal(ptr @.6, i64 1)
	%.1 = getelementptr inbounds i8, ptr %.first, i64 8
	%.2 = load i64, ptr %.1
	store i64 0, ptr %".3"
	br label %.4
.4:
	%.7 = load i64, ptr %".3"
	%.8 = icmp ult i64 %.7, %.2
	br i1 %.8, label %.5, label %.6
.5:
	%.9 = load ptr, ptr %.first
	%.10 = getelementptr inbounds i32, ptr %.9, i64 %.7
	%.11 = icmp eq i64 %.7, 0
	br i1 %.11, label %.12, label %.13
.12:
	br label %.14
.13:
	call void @fa_print_literal(ptr @.7, i64 2)
	br label %.14
.14:
	%.15 = load i32, ptr %.10
	%.16 = sext i32 %.15 to i64
	call void @fa_print_integer(i64 %.16)
	%.17 = add i64 %.7, 1
	store i64 %.17, ptr %".3"
	br label %.4
.6:
	call void @fa_print_literal(ptr @.8, i64 1)
	ret void
}

define linkonce_odr hidden void @"print { x: Float32, tag: UInt8 }"(ptr %.first) #0 {
	call void @fa_print_literal(ptr @.9, i64 6)
	%.1 = load float, ptr %.first
	%.2 = fpext float %.1 to double
	call void @fa_print_single(double %.2)
	call void @fa_print_literal(ptr @.10, i64 8)
	%.3 = getelementptr inbounds i8, ptr %.first, i64 4
	%.4 = load i8, ptr %.3
	%.5 = zext i8 %.4 to i64
	call void @fa_print_integer(i64 %.5)
	call void @fa_print_literal(ptr @.11, i64 2)
	ret void
}

define linkonce_odr hidden void @"release Array<Int32>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @"short fa_release"(ptr %.1)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"size" = alloca i64, align 8
	%"number" = alloca double, align 8
	%"found" = alloca ptr, align 8
	%"missing" = alloca i1, align 1
	%".3" = alloca {  }, align 1
	%".7" = alloca i256, align 16
	%"numbers" = alloca { ptr, i64, i64 }, align 8
	%"point" = alloca { float, i8 }, align 4
	%"copied" = alloca { float, i8 }, align 4
	%"target" = alloca ptr, align 8
	%.1 = call i64 @"fa.length"(ptr @.0)
	store i64 %.1, ptr %"size"
	%.2 = call double @"fa.parse"(ptr @.1)
	store double %.2, ptr %"number"
	call void @"fa.find"(ptr %"found", ptr @.2)
	%.4 = call zeroext i1 @"equal Pointer? and None"(ptr %"found", ptr %".3")
	store i1 %.4, ptr %"missing"
	%.5 = load i64, ptr %"size"
	%.6 = zext i64 %.5 to i256
	store i256 %.6, ptr %".7"
	call void @fa_print_wide_integer(ptr %".7")
	call void @fa_print_literal(ptr @.3, i64 1)
	%.8 = load double, ptr %"number"
	call void @fa_print_float(double %.8)
	call void @fa_print_literal(ptr @.3, i64 1)
	%.9 = load i1, ptr %"missing"
	%.10 = select i1 %.9, ptr @.4, ptr @.5
	call void @fa_print_text(ptr %.10)
	call void @fa_write_line(i1 zeroext false)
	%.11 = call ptr @"short fa_allocate_items"(i64 3, i64 4)
	store ptr %.11, ptr %"numbers"
	%.12 = getelementptr inbounds i8, ptr %"numbers", i64 8
	store i64 3, ptr %.12
	%.13 = getelementptr inbounds i8, ptr %"numbers", i64 16
	store i64 3, ptr %.13
	%.14 = load ptr, ptr %"numbers"
	%.15 = getelementptr inbounds i32, ptr %.14, i64 0
	store i32 2, ptr %.15
	%.16 = load ptr, ptr %"numbers"
	%.17 = getelementptr inbounds i32, ptr %.16, i64 1
	store i32 3, ptr %.17
	%.18 = load ptr, ptr %"numbers"
	%.19 = getelementptr inbounds i32, ptr %.18, i64 2
	store i32 1, ptr %.19
	call void @"fa.sort"(ptr %"numbers", i64 3, i64 4)
	call void @"print Array<Int32>"(ptr %"numbers")
	call void @fa_write_line(i1 zeroext false)
	store float 0x3FF8000000000000, ptr %"point"
	%.20 = getelementptr inbounds i8, ptr %"point", i64 4
	store i8 7, ptr %.20
	store float 0x0000000000000000, ptr %"copied"
	%.21 = getelementptr inbounds i8, ptr %"copied", i64 4
	store i8 0, ptr %.21
	%.22 = call ptr @"fa.copy_point"(ptr %"copied", ptr %"point", i64 8)
	store ptr %.22, ptr %"target"
	call void @"print { x: Float32, tag: UInt8 }"(ptr %"copied")
	call void @fa_write_line(i1 zeroext false)
	call void @"release Array<Int32>"(ptr %"numbers")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
