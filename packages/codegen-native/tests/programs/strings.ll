@.0 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 3, [4 x i8] c"ab\C3\A9" }
@.1 = private unnamed_addr constant { i64, i64, i64, [2 x i8] } { i64 -1, i64 2, i64 2, [2 x i8] c"ab" }
@.2 = private unnamed_addr constant { i64, i64, i64, [2 x i8] } { i64 -1, i64 2, i64 1, [2 x i8] c"\C3\A9" }
@.3 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"c" }
@.4 = private unnamed_addr constant [1 x i8] c" "
@.5 = private unnamed_addr constant [4 x i8] c"none"
@.6 = private unnamed_addr constant { i64, i64, i64, [3 x i8] } { i64 -1, i64 3, i64 2, [3 x i8] c"a\C3\A9" }
@.7 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c" " }

declare void @fa_print_integer(i64) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_text(ptr) nounwind
declare i32 @fa_text_code_unit_at(ptr, i64) nounwind
declare ptr @fa_text_concatenate(ptr, ptr) nounwind
declare ptr @fa_text_pad(ptr, i64, ptr, i1 zeroext) nounwind
declare i64 @fa_text_position(ptr, ptr, i1 zeroext) nounwind
declare void @fa_text_release(ptr) nounwind
declare ptr @fa_text_repeat(ptr, i64) nounwind
declare ptr @fa_text_slice(ptr, i64, i64) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define hidden void @"fa.main"() #0 {
	call void @"fa.read"(ptr @.0)
	call void @"fa.resize"(ptr @.1, i64 3, i128 -9223372036854775809)
	ret void
}

define linkonce_odr hidden void @"print None"(ptr %.first) #0 {
	call void @fa_print_literal(ptr @.5, i64 4)
	ret void
}

define linkonce_odr hidden void @"print Int53?"(ptr %.first) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	%.7 = load i64, ptr %.2
	call void @fa_print_integer(i64 %.7)
	br label %.3
.5:
	call void @"print None"(ptr %.2)
	br label %.3
.3:
	ret void
}

define hidden void @"fa.read"(ptr %.argument0) #0 {
	%"text" = alloca ptr, align 8
	%"units" = alloca i64, align 8
	%"unit" = alloca ptr, align 8
	%"code" = alloca i16, align 2
	%"found" = alloca { i8, [1 x i64] }, align 8
	%"missing" = alloca { i8, [1 x i64] }, align 8
	store ptr %.argument0, ptr %"text"
	%.1 = load ptr, ptr %"text"
	%.2 = getelementptr inbounds i8, ptr %.1, i64 16
	%.3 = load i64, ptr %.2
	store i64 %.3, ptr %"units"
	%.4 = load ptr, ptr %"text"
	%.5 = add i64 1, 1
	%.6 = call ptr @fa_text_slice(ptr %.4, i64 1, i64 %.5)
	store ptr %.6, ptr %"unit"
	%.7 = load ptr, ptr %"text"
	%.8 = call i32 @fa_text_code_unit_at(ptr %.7, i64 1)
	%.9 = trunc i32 %.8 to i16
	store i16 %.9, ptr %"code"
	%.10 = load ptr, ptr %"text"
	%.11 = call i64 @fa_text_position(ptr %.10, ptr @.2, i1 zeroext false)
	%.12 = icmp sge i64 %.11, 0
	br i1 %.12, label %.13, label %.14
.13:
	store i8 0, ptr %"found"
	%.16 = getelementptr inbounds i8, ptr %"found", i64 8
	store i64 %.11, ptr %.16
	br label %.15
.14:
	store i8 1, ptr %"found"
	br label %.15
.15:
	%.17 = load ptr, ptr %"text"
	%.18 = call i64 @fa_text_position(ptr %.17, ptr @.3, i1 zeroext false)
	%.19 = icmp sge i64 %.18, 0
	br i1 %.19, label %.20, label %.21
.20:
	store i8 0, ptr %"missing"
	%.23 = getelementptr inbounds i8, ptr %"missing", i64 8
	store i64 %.18, ptr %.23
	br label %.22
.21:
	store i8 1, ptr %"missing"
	br label %.22
.22:
	%.24 = load i64, ptr %"units"
	call void @fa_print_integer(i64 %.24)
	call void @fa_print_literal(ptr @.4, i64 1)
	%.25 = load ptr, ptr %"unit"
	call void @fa_print_text(ptr %.25)
	call void @fa_print_literal(ptr @.4, i64 1)
	%.26 = load i16, ptr %"code"
	%.27 = zext i16 %.26 to i64
	call void @fa_print_integer(i64 %.27)
	call void @fa_print_literal(ptr @.4, i64 1)
	call void @"print Int53?"(ptr %"found")
	call void @fa_print_literal(ptr @.4, i64 1)
	call void @"print Int53?"(ptr %"missing")
	call void @fa_write_line(i1 zeroext false)
	%.28 = load ptr, ptr %"unit"
	call void @fa_text_release(ptr %.28)
	ret void
}

define hidden void @"fa.resize"(ptr %.argument0, i64 %.argument1, i128 %.argument2) #0 {
	%"text" = alloca ptr, align 8
	%"count" = alloca i64, align 8
	%"width" = alloca i128, align 16
	%"repeated" = alloca ptr, align 8
	%"padded" = alloca ptr, align 8
	%"spaced" = alloca ptr, align 8
	store ptr %.argument0, ptr %"text"
	store i64 %.argument1, ptr %"count"
	store i128 %.argument2, ptr %"width"
	%.1 = load ptr, ptr %"text"
	%.2 = load i64, ptr %"count"
	%.3 = zext i64 %.2 to i128
	%.4 = call i128 @llvm.smax.i128(i128 %.3, i128 0)
	%.5 = call i128 @llvm.smin.i128(i128 %.4, i128 9223372036854775807)
	%.6 = trunc i128 %.5 to i64
	%.7 = call ptr @fa_text_repeat(ptr %.1, i64 %.6)
	store ptr %.7, ptr %"repeated"
	%.8 = load i128, ptr %"width"
	%.9 = call i128 @llvm.smax.i128(i128 %.8, i128 0)
	%.10 = call i128 @llvm.smin.i128(i128 %.9, i128 9223372036854775807)
	%.11 = trunc i128 %.10 to i64
	%.12 = call ptr @fa_text_pad(ptr @.6, i64 %.11, ptr @.2, i1 zeroext true)
	store ptr %.12, ptr %"padded"
	%.13 = load ptr, ptr %"padded"
	%.14 = call ptr @fa_text_concatenate(ptr @.7, ptr %.13)
	store ptr %.14, ptr %"spaced"
	%.15 = load ptr, ptr %"repeated"
	call void @fa_print_text(ptr %.15)
	call void @fa_print_literal(ptr @.4, i64 1)
	%.16 = load ptr, ptr %"spaced"
	call void @fa_print_text(ptr %.16)
	call void @fa_write_line(i1 zeroext false)
	%.17 = load ptr, ptr %"spaced"
	call void @fa_text_release(ptr %.17)
	%.18 = load ptr, ptr %"padded"
	call void @fa_text_release(ptr %.18)
	%.19 = load ptr, ptr %"repeated"
	call void @fa_text_release(ptr %.19)
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
