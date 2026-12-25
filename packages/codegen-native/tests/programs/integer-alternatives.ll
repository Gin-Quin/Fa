@.0 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"true" }
@.1 = private unnamed_addr constant { i64, i64, i64, [5 x i8] } { i64 -1, i64 5, i64 5, [5 x i8] c"false" }
@.2 = private unnamed_addr constant [1 x i8] c" "

declare void @fa_print_integer(i64) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_text(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden void @"copy Int32 | Int64 to Int53"(ptr %.first, ptr %.second) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	%.7 = load i32, ptr %.2
	%.8 = sext i32 %.7 to i64
	store i64 %.8, ptr %.second
	br label %.3
.5:
	%.9 = load i64, ptr %.2
	store i64 %.9, ptr %.second
	br label %.3
.3:
	ret void
}

define hidden void @"fa.show"(i64 %.argument0) #0 {
	%"value" = alloca i64, align 8
	%"either" = alloca { i8, [1 x i64] }, align 8
	%"small" = alloca i1, align 1
	%"exact" = alloca i64, align 8
	store i64 %.argument0, ptr %"value"
	%.1 = load i64, ptr %"value"
	%.2 = icmp sge i64 %.1, -2147483648
	%.3 = icmp sle i64 %.1, 2147483647
	%.4 = and i1 %.2, %.3
	br i1 %.4, label %.5, label %.6
.5:
	store i8 0, ptr %"either"
	%.8 = getelementptr inbounds i8, ptr %"either", i64 8
	%.9 = trunc i64 %.1 to i32
	store i32 %.9, ptr %.8
	br label %.7
.6:
	store i8 1, ptr %"either"
	%.10 = getelementptr inbounds i8, ptr %"either", i64 8
	store i64 %.1, ptr %.10
	br label %.7
.7:
	%.11 = load i8, ptr %"either"
	%.12 = icmp eq i8 %.11, 0
	store i1 %.12, ptr %"small"
	call void @"copy Int32 | Int64 to Int53"(ptr %"either", ptr %"exact")
	%.13 = load i1, ptr %"small"
	%.14 = select i1 %.13, ptr @.0, ptr @.1
	call void @fa_print_text(ptr %.14)
	call void @fa_print_literal(ptr @.2, i64 1)
	%.15 = load i64, ptr %"exact"
	call void @fa_print_integer(i64 %.15)
	call void @fa_write_line(i1 zeroext false)
	ret void
}

define hidden void @"fa.main"() #0 {
	call void @"fa.show"(i64 5)
	call void @"fa.show"(i64 2147483648)
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
