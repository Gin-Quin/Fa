@.0 = private unnamed_addr constant { i64, i64, [3 x i32] } { i64 -1, i64 -3, [3 x i32] [i32 0, i32 0, i32 1] }
@.1 = private unnamed_addr constant { i64, i64, [0 x i32] } { i64 -1, i64 0, [0 x i32] [] }
@.2 = private unnamed_addr constant [1 x i8] c" "
@.3 = private unnamed_addr constant [1 x i8] c"["
@.4 = private unnamed_addr constant [2 x i8] c", "
@.5 = private unnamed_addr constant [1 x i8] c"]"
@.6 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"true" }
@.7 = private unnamed_addr constant { i64, i64, i64, [5 x i8] } { i64 -1, i64 5, i64 5, [5 x i8] c"false" }
@.8 = private unnamed_addr constant [4 x i8] c"none"
@.9 = private unnamed_addr constant { i64, i64, [1 x i32] } { i64 -1, i64 1, [1 x i32] [i32 7] }

declare ptr @fa_allocate_items(i64, i64) nounwind
declare ptr @fa_big_compute(i32, ptr, ptr) nounwind
declare ptr @fa_big_copy(ptr) nounwind
declare ptr @fa_big_from_integer(ptr) nounwind
declare i32 @fa_big_order(ptr, ptr) nounwind
declare void @fa_big_release(ptr) nounwind
declare void @fa_print_big(ptr) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_text(ptr) nounwind
declare void @fa_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden void @"print Array<BigInt>"(ptr %.first) #0 {
	%".3" = alloca i64, align 8
	call void @fa_print_literal(ptr @.3, i64 1)
	%.1 = getelementptr inbounds i8, ptr %.first, i64 8
	%.2 = load i64, ptr %.1
	store i64 0, ptr %".3"
	br label %.4
.4:
	%.7 = load i64, ptr %".3"
	%.8 = icmp ult i64 %.7, %.2
	br i1 %.8, label %.5, label %.6
.5:
	%.9 = icmp eq i64 %.7, 0
	br i1 %.9, label %.10, label %.11
.10:
	br label %.12
.11:
	call void @fa_print_literal(ptr @.4, i64 2)
	br label %.12
.12:
	%.13 = load ptr, ptr %.first
	%.14 = getelementptr inbounds ptr, ptr %.13, i64 %.7
	%.15 = load ptr, ptr %.14
	call void @fa_print_big(ptr %.15)
	%.16 = add i64 %.7, 1
	store i64 %.16, ptr %".3"
	br label %.4
.6:
	call void @fa_print_literal(ptr @.5, i64 1)
	ret void
}

define linkonce_odr hidden void @"print None"(ptr %.first) #0 {
	call void @fa_print_literal(ptr @.8, i64 4)
	ret void
}

define linkonce_odr hidden void @"print BigInt?"(ptr %.first) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	%.7 = load ptr, ptr %.2
	call void @fa_print_big(ptr %.7)
	br label %.3
.5:
	call void @"print None"(ptr %.2)
	br label %.3
.3:
	ret void
}

define linkonce_odr hidden void @"release BigInt?"(ptr %.first) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	%.7 = load ptr, ptr %.2
	call void @fa_big_release(ptr %.7)
	br label %.3
.5:
	br label %.3
.3:
	ret void
}

define linkonce_odr hidden void @"release Array<BigInt>"(ptr %.first) #0 {
	%".3" = alloca i64, align 8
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
	%.10 = getelementptr inbounds ptr, ptr %.9, i64 %.7
	%.11 = load ptr, ptr %.10
	call void @fa_big_release(ptr %.11)
	%.12 = add i64 %.7, 1
	store i64 %.12, ptr %".3"
	br label %.4
.6:
	%.13 = load ptr, ptr %.first
	call void @fa_release(ptr %.13)
	ret void
}

define hidden void @"fa.compute"(ptr %.argument0, i64 %.argument1) #0 {
	%"value" = alloca ptr, align 8
	%"small" = alloca i64, align 8
	%"difference" = alloca ptr, align 8
	%"items" = alloca { ptr, i64, i64 }, align 8
	%"before" = alloca i1, align 1
	%"opposite" = alloca { i8, [1 x i64] }, align 8
	%".18" = alloca i256, align 16
	store ptr %.argument0, ptr %"value"
	store i64 %.argument1, ptr %"small"
	%.1 = load ptr, ptr %"value"
	%.2 = call ptr @fa_big_compute(i32 1, ptr @.0, ptr %.1)
	store ptr %.2, ptr %"difference"
	%.3 = call ptr @fa_allocate_items(i64 2, i64 8)
	store ptr %.3, ptr %"items"
	%.4 = getelementptr inbounds i8, ptr %"items", i64 8
	store i64 2, ptr %.4
	%.5 = getelementptr inbounds i8, ptr %"items", i64 16
	store i64 2, ptr %.5
	%.6 = load ptr, ptr %"items"
	%.7 = getelementptr inbounds ptr, ptr %.6, i64 0
	store ptr @.1, ptr %.7
	%.8 = load ptr, ptr %"items"
	%.9 = getelementptr inbounds ptr, ptr %.8, i64 1
	%.10 = load ptr, ptr %"value"
	%.11 = call ptr @fa_big_copy(ptr %.10)
	store ptr %.11, ptr %.9
	%.12 = load ptr, ptr %"difference"
	%.13 = load ptr, ptr %"value"
	%.14 = call i32 @fa_big_order(ptr %.12, ptr %.13)
	%.15 = icmp slt i32 %.14, 0
	store i1 %.15, ptr %"before"
	%.16 = load i64, ptr %"small"
	%.17 = sext i64 %.16 to i256
	store i256 %.17, ptr %".18"
	%.19 = call ptr @fa_big_from_integer(ptr %".18")
	store i8 0, ptr %"opposite"
	%.20 = getelementptr inbounds i8, ptr %"opposite", i64 8
	store ptr %.19, ptr %.20
	%.21 = load ptr, ptr %"difference"
	call void @fa_print_big(ptr %.21)
	call void @fa_print_literal(ptr @.2, i64 1)
	call void @"print Array<BigInt>"(ptr %"items")
	call void @fa_print_literal(ptr @.2, i64 1)
	%.22 = load i1, ptr %"before"
	%.23 = select i1 %.22, ptr @.6, ptr @.7
	call void @fa_print_text(ptr %.23)
	call void @fa_print_literal(ptr @.2, i64 1)
	call void @"print BigInt?"(ptr %"opposite")
	call void @fa_write_line(i1 zeroext false)
	call void @"release BigInt?"(ptr %"opposite")
	call void @"release Array<BigInt>"(ptr %"items")
	%.24 = load ptr, ptr %"difference"
	call void @fa_big_release(ptr %.24)
	ret void
}

define hidden void @"fa.main"() #0 {
	call void @"fa.compute"(ptr @.9, i64 7)
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
