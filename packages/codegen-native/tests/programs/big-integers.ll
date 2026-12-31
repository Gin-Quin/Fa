@.0 = private unnamed_addr constant { i64, i64, [3 x i32] } { i64 -1, i64 -3, [3 x i32] [i32 0, i32 0, i32 1] }
@.1 = private unnamed_addr constant [1 x i8] c" "
@.2 = private unnamed_addr constant [1 x i8] c"["
@.3 = private unnamed_addr constant [2 x i8] c", "
@.4 = private unnamed_addr constant [1 x i8] c"]"
@.5 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"true" }
@.6 = private unnamed_addr constant { i64, i64, i64, [5 x i8] } { i64 -1, i64 5, i64 5, [5 x i8] c"false" }
@.7 = private unnamed_addr constant [4 x i8] c"none"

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
declare ptr @fa_big_compute(i32, ptr, ptr) nounwind
declare ptr @fa_big_copy(ptr) nounwind
define linkonce_odr hidden ptr @"short fa_big_copy"(ptr %0) alwaysinline nounwind {
	%word = ptrtoint ptr %0 to i64
	%odd = trunc i64 %word to i1
	%empty = icmp eq ptr %0, null
	%skips = or i1 %odd, %empty
	br i1 %skips, label %end, label %call
end:
	ret ptr %0
call:
	%result = call ptr @fa_big_copy(ptr %0)
	ret ptr %result
}
declare i32 @fa_big_order(ptr, ptr) nounwind
declare void @fa_big_release(ptr) nounwind
define linkonce_odr hidden void @"short fa_big_release"(ptr %0) alwaysinline nounwind {
	%word = ptrtoint ptr %0 to i64
	%odd = trunc i64 %word to i1
	%empty = icmp eq ptr %0, null
	%skips = or i1 %odd, %empty
	br i1 %skips, label %end, label %call
end:
	ret void
call:
	call void @fa_big_release(ptr %0)
	ret void
}
declare void @fa_print_big(ptr) nounwind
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
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden void @"print Array<BigInt>"(ptr %.first) #0 {
	%".3" = alloca i64, align 8
	call void @fa_print_literal(ptr @.2, i64 1)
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
	%.11 = icmp eq i64 %.7, 0
	br i1 %.11, label %.12, label %.13
.12:
	br label %.14
.13:
	call void @fa_print_literal(ptr @.3, i64 2)
	br label %.14
.14:
	%.15 = load ptr, ptr %.10
	call void @fa_print_big(ptr %.15)
	%.16 = add i64 %.7, 1
	store i64 %.16, ptr %".3"
	br label %.4
.6:
	call void @fa_print_literal(ptr @.4, i64 1)
	ret void
}

define linkonce_odr hidden void @"print None"(ptr %.first) #0 {
	call void @fa_print_literal(ptr @.7, i64 4)
	ret void
}

define linkonce_odr hidden void @"print BigInt?"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = icmp eq ptr %.1, null
	%.3 = zext i1 %.2 to i8
	switch i8 %.3, label %.7 [ i8 0, label %.5 i8 1, label %.6 ]
.7:
	unreachable
.5:
	%.8 = load ptr, ptr %.first
	call void @fa_print_big(ptr %.8)
	br label %.4
.6:
	call void @"print None"(ptr %.first)
	br label %.4
.4:
	ret void
}

define linkonce_odr hidden void @"release BigInt?"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = icmp eq ptr %.1, null
	%.3 = zext i1 %.2 to i8
	switch i8 %.3, label %.7 [ i8 0, label %.5 i8 1, label %.6 ]
.7:
	unreachable
.5:
	%.8 = load ptr, ptr %.first
	call void @"short fa_big_release"(ptr %.8)
	br label %.4
.6:
	br label %.4
.4:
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
	call void @"short fa_big_release"(ptr %.11)
	%.12 = add i64 %.7, 1
	store i64 %.12, ptr %".3"
	br label %.4
.6:
	%.13 = load ptr, ptr %.first
	call void @"short fa_release"(ptr %.13)
	ret void
}

define hidden void @"fa.compute"(ptr %.argument0, i64 %.argument1) #0 {
	%"value" = alloca ptr, align 8
	%"small" = alloca i64, align 8
	%"difference" = alloca ptr, align 8
	%"items" = alloca { ptr, i64, i64 }, align 8
	%"before" = alloca i1, align 1
	%"opposite" = alloca ptr, align 8
	store ptr %.argument0, ptr %"value"
	store i64 %.argument1, ptr %"small"
	%.1 = load ptr, ptr %"value"
	%.2 = call ptr @fa_big_compute(i32 1, ptr @.0, ptr %.1)
	store ptr %.2, ptr %"difference"
	%.3 = call ptr @"short fa_allocate_items"(i64 2, i64 8)
	store ptr %.3, ptr %"items"
	%.4 = getelementptr inbounds i8, ptr %"items", i64 8
	store i64 2, ptr %.4
	%.5 = getelementptr inbounds i8, ptr %"items", i64 16
	store i64 2, ptr %.5
	%.6 = load ptr, ptr %"items"
	%.7 = getelementptr inbounds ptr, ptr %.6, i64 0
	store ptr inttoptr (i64 1 to ptr), ptr %.7
	%.8 = load ptr, ptr %"items"
	%.9 = getelementptr inbounds ptr, ptr %.8, i64 1
	%.10 = load ptr, ptr %"value"
	%.11 = call ptr @"short fa_big_copy"(ptr %.10)
	store ptr %.11, ptr %.9
	%.12 = load ptr, ptr %"difference"
	%.13 = load ptr, ptr %"value"
	%.14 = call i32 @fa_big_order(ptr %.12, ptr %.13)
	%.15 = icmp slt i32 %.14, 0
	store i1 %.15, ptr %"before"
	%.16 = load i64, ptr %"small"
	%.17 = shl i64 %.16, 1
	%.18 = or i64 %.17, 1
	%.19 = inttoptr i64 %.18 to ptr
	store ptr %.19, ptr %"opposite"
	%.20 = load ptr, ptr %"difference"
	call void @fa_print_big(ptr %.20)
	call void @fa_print_literal(ptr @.1, i64 1)
	call void @"print Array<BigInt>"(ptr %"items")
	call void @fa_print_literal(ptr @.1, i64 1)
	%.21 = load i1, ptr %"before"
	%.22 = select i1 %.21, ptr @.5, ptr @.6
	call void @fa_print_text(ptr %.22)
	call void @fa_print_literal(ptr @.1, i64 1)
	call void @"print BigInt?"(ptr %"opposite")
	call void @fa_write_line(i1 zeroext false)
	call void @"release BigInt?"(ptr %"opposite")
	call void @"release Array<BigInt>"(ptr %"items")
	%.23 = load ptr, ptr %"difference"
	call void @"short fa_big_release"(ptr %.23)
	ret void
}

define hidden void @"fa.main"() #0 {
	call void @"fa.compute"(ptr inttoptr (i64 15 to ptr), i64 7)
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
