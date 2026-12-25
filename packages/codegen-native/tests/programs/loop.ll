@.0 = private unnamed_addr constant [5 x i8] c"Int32"
@.1 = private unnamed_addr constant { ptr, i64 } { ptr @.0, i64 5 }
@.2 = private unnamed_addr constant [7 x i8] c"loop.fa"
@.3 = private unnamed_addr constant { ptr, i64, i32, i32 } { ptr @.2, i64 7, i32 5, i32 11 }
@.4 = private unnamed_addr constant { i64, i64, i64, [5 x i8] } { i64 -1, i64 5, i64 5, [5 x i8] c"total" }
@.5 = private unnamed_addr constant [1 x i8] c" "

declare void @fa_print_integer(i64) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_text(ptr) nounwind
declare void @fa_stop_overflow(i32, ptr, ptr, ptr, ptr) nounwind noreturn cold
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden void @"stop overflow i32 i64"(i32 %.operator, i32 %.left, i64 %.right, ptr %.type, ptr %.location) #0 {
	%".2" = alloca i256, align 16
	%".4" = alloca i256, align 16
	%.1 = sext i32 %.left to i256
	store i256 %.1, ptr %".2"
	%.3 = sext i64 %.right to i256
	store i256 %.3, ptr %".4"
	call void @fa_stop_overflow(i32 %.operator, ptr %".2", ptr %".4", ptr %.type, ptr %.location)
	unreachable
}

define hidden void @"fa.main"() #0 {
	%"index" = alloca i64, align 8
	%"total" = alloca i32, align 4
	%"%0" = alloca i1, align 1
	%".10" = alloca i32, align 4
	%".21" = alloca i64, align 8
	store i64 0, ptr %"index"
	store i32 0, ptr %"total"
	br label %.1
.1:
	%.3 = load i64, ptr %"index"
	%.4 = zext i8 100 to i64
	%.5 = icmp eq i64 %.3, %.4
	store i1 %.5, ptr %"%0"
	%.6 = load i1, ptr %"%0"
	br i1 %.6, label %.7, label %.8
.7:
	br label %.2
.8:
	br label %.9
.9:
	%.11 = load i32, ptr %"total"
	%.12 = load i64, ptr %"index"
	%.13 = sext i32 %.11 to i64
	%.14 = add i64 %.13, %.12
	%.15 = icmp sge i64 %.14, -2147483648
	%.16 = icmp sle i64 %.14, 2147483647
	%.17 = and i1 %.15, %.16
	%.18 = trunc i64 %.14 to i32
	br i1 %.17, label %.19, label %.20
.20:
	call void @"stop overflow i32 i64"(i32 0, i32 %.11, i64 %.12, ptr @.1, ptr @.3)
	unreachable
.19:
	store i32 %.18, ptr %".10"
	call void @llvm.memcpy.p0.p0.i64(ptr %"total", ptr %".10", i64 4, i1 false)
	%.22 = load i64, ptr %"index"
	%.23 = zext i8 1 to i64
	%.24 = add i64 %.22, %.23
	store i64 %.24, ptr %".21"
	call void @llvm.memcpy.p0.p0.i64(ptr %"index", ptr %".21", i64 8, i1 false)
	br label %.1
.2:
	call void @fa_print_text(ptr @.4)
	call void @fa_print_literal(ptr @.5, i64 1)
	%.25 = load i32, ptr %"total"
	%.26 = sext i32 %.25 to i64
	call void @fa_print_integer(i64 %.26)
	call void @fa_write_line(i1 zeroext false)
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
