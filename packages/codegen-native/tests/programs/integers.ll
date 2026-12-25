@.0 = private unnamed_addr constant [7 x i8] c"Integer"
@.1 = private unnamed_addr constant { ptr, i64 } { ptr @.0, i64 7 }
@.2 = private unnamed_addr constant [11 x i8] c"integers.fa"
@.3 = private unnamed_addr constant { ptr, i64, i32, i32 } { ptr @.2, i64 11, i32 3, i32 5 }
@.4 = private unnamed_addr constant [1 x i8] c" "

declare void @fa_power(ptr, ptr, ptr) nounwind
declare void @fa_print_integer(i64) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_stop_overflow(i32, ptr, ptr, ptr, ptr) nounwind noreturn cold
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden void @"stop overflow i64 u8"(i32 %.operator, i64 %.left, i8 %.right, ptr %.type, ptr %.location) #0 {
	%".2" = alloca i256, align 16
	%".4" = alloca i256, align 16
	%.1 = sext i64 %.left to i256
	store i256 %.1, ptr %".2"
	%.3 = zext i8 %.right to i256
	store i256 %.3, ptr %".4"
	call void @fa_stop_overflow(i32 %.operator, ptr %".2", ptr %".4", ptr %.type, ptr %.location)
	unreachable
}

define hidden i64 @"fa.next"(i64 %.argument0) #0 {
	%"n" = alloca i64, align 8
	%"result" = alloca i64, align 8
	store i64 %.argument0, ptr %"n"
	%.1 = load i64, ptr %"n"
	%.2 = zext i8 1 to i64
	%.3 = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %.1, i64 %.2)
	%.4 = extractvalue { i64, i1 } %.3, 0
	%.5 = extractvalue { i64, i1 } %.3, 1
	%.6 = xor i1 %.5, true
	br i1 %.6, label %.7, label %.8
.8:
	call void @"stop overflow i64 u8"(i32 0, i64 %.1, i8 1, ptr @.1, ptr @.3)
	unreachable
.7:
	store i64 %.4, ptr %"result"
	%.9 = load i64, ptr %"result"
	ret i64 %.9
}

define hidden void @"fa.main"() #0 {
	%"a" = alloca i32, align 4
	%"quotient" = alloca i32, align 4
	%"positive" = alloca i32, align 4
	%"wrapped" = alloca i8, align 1
	%"nearest" = alloca i8, align 1
	%"power" = alloca i32, align 4
	%".37" = alloca i256, align 16
	%".39" = alloca i256, align 16
	%".40" = alloca i256, align 16
	%"last" = alloca i64, align 8
	store i32 -7, ptr %"a"
	%.1 = load i32, ptr %"a"
	%.2 = zext i8 2 to i32
	%.3 = srem i32 %.1, %.2
	%.4 = icmp ne i32 %.3, 0
	%.5 = xor i32 %.3, %.2
	%.6 = icmp slt i32 %.5, 0
	%.7 = and i1 %.4, %.6
	%.8 = sdiv i32 %.1, %.2
	%.9 = zext i1 %.7 to i32
	%.10 = sub i32 %.8, %.9
	store i32 %.10, ptr %"quotient"
	%.11 = load i32, ptr %"quotient"
	%.12 = zext i8 0 to i32
	%.13 = sub i32 %.12, %.11
	store i32 %.13, ptr %"positive"
	%.14 = load i32, ptr %"a"
	%.15 = sext i32 %.14 to i64
	%.16 = zext i8 4 to i64
	%.17 = add i64 %.15, %.16
	%.18 = sub i64 %.17, 1
	%.19 = srem i64 %.18, 100
	%.20 = icmp ne i64 %.19, 0
	%.21 = xor i64 %.19, 100
	%.22 = icmp slt i64 %.21, 0
	%.23 = and i1 %.20, %.22
	%.24 = select i1 %.23, i64 100, i64 0
	%.25 = add i64 %.19, %.24
	%.26 = add i64 1, %.25
	%.27 = trunc i64 %.26 to i8
	store i8 %.27, ptr %"wrapped"
	%.28 = load i32, ptr %"a"
	%.29 = zext i8 100 to i64
	%.30 = sext i32 %.28 to i64
	%.31 = sub i64 %.29, %.30
	%.32 = call i64 @llvm.smax.i64(i64 %.31, i64 1)
	%.33 = call i64 @llvm.smin.i64(i64 %.32, i64 100)
	%.34 = trunc i64 %.33 to i8
	store i8 %.34, ptr %"nearest"
	%.35 = load i32, ptr %"a"
	%.36 = sext i32 %.35 to i256
	store i256 %.36, ptr %".37"
	%.38 = zext i8 99 to i256
	store i256 %.38, ptr %".39"
	call void @fa_power(ptr %".37", ptr %".39", ptr %".40")
	%.41 = load i256, ptr %".40"
	%.42 = call i256 @llvm.smax.i256(i256 %.41, i256 -2147483648)
	%.43 = call i256 @llvm.smin.i256(i256 %.42, i256 2147483647)
	%.44 = trunc i256 %.43 to i32
	store i32 %.44, ptr %"power"
	%.45 = load i32, ptr %"positive"
	%.46 = sext i32 %.45 to i64
	call void @fa_print_integer(i64 %.46)
	call void @fa_print_literal(ptr @.4, i64 1)
	%.47 = load i8, ptr %"wrapped"
	%.48 = zext i8 %.47 to i64
	call void @fa_print_integer(i64 %.48)
	call void @fa_print_literal(ptr @.4, i64 1)
	%.49 = load i8, ptr %"nearest"
	%.50 = zext i8 %.49 to i64
	call void @fa_print_integer(i64 %.50)
	call void @fa_print_literal(ptr @.4, i64 1)
	%.51 = load i32, ptr %"quotient"
	%.52 = sext i32 %.51 to i64
	call void @fa_print_integer(i64 %.52)
	call void @fa_print_literal(ptr @.4, i64 1)
	%.53 = load i32, ptr %"power"
	%.54 = sext i32 %.53 to i64
	call void @fa_print_integer(i64 %.54)
	call void @fa_write_line(i1 zeroext false)
	%.55 = call i64 @"fa.next"(i64 9223372036854775807)
	store i64 %.55, ptr %"last"
	%.56 = load i64, ptr %"last"
	call void @fa_print_integer(i64 %.56)
	call void @fa_write_line(i1 zeroext false)
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
