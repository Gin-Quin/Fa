@.0 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"true" }
@.1 = private unnamed_addr constant { i64, i64, i64, [5 x i8] } { i64 -1, i64 5, i64 5, [5 x i8] c"false" }
@.2 = private unnamed_addr constant [1 x i8] c" "
@.3 = private unnamed_addr constant [1 x i8] c"["
@.4 = private unnamed_addr constant [2 x i8] c", "
@.5 = private unnamed_addr constant [1 x i8] c"]"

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
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden void @"copy Array<Int8> to Array<Int53>"(ptr %.first, ptr %.second) #0 {
	%".8" = alloca i64, align 8
	%.1 = getelementptr inbounds i8, ptr %.first, i64 8
	%.2 = load i64, ptr %.1
	%.3 = call ptr @"short fa_allocate_items"(i64 %.2, i64 8)
	store ptr %.3, ptr %.second
	%.4 = getelementptr inbounds i8, ptr %.second, i64 8
	store i64 %.2, ptr %.4
	%.5 = getelementptr inbounds i8, ptr %.second, i64 16
	store i64 %.2, ptr %.5
	%.6 = getelementptr inbounds i8, ptr %.first, i64 8
	%.7 = load i64, ptr %.6
	store i64 0, ptr %".8"
	br label %.9
.9:
	%.12 = load i64, ptr %".8"
	%.13 = icmp ult i64 %.12, %.7
	br i1 %.13, label %.10, label %.11
.10:
	%.14 = load ptr, ptr %.first
	%.15 = getelementptr inbounds i8, ptr %.14, i64 %.12
	%.16 = load ptr, ptr %.second
	%.17 = getelementptr inbounds i64, ptr %.16, i64 %.12
	%.18 = load i8, ptr %.15
	%.19 = sext i8 %.18 to i64
	store i64 %.19, ptr %.17
	%.20 = add i64 %.12, 1
	store i64 %.20, ptr %".8"
	br label %.9
.11:
	ret void
}

define linkonce_odr hidden zeroext i1 @"equal Array<Int8> and Array<Int53>"(ptr %.first, ptr %.second) #0 {
	%".8" = alloca i64, align 8
	%.1 = getelementptr inbounds i8, ptr %.first, i64 8
	%.2 = load i64, ptr %.1
	%.3 = getelementptr inbounds i8, ptr %.second, i64 8
	%.4 = load i64, ptr %.3
	%.6 = icmp eq i64 %.2, %.4
	br i1 %.6, label %.7, label %.5
.7:
	store i64 0, ptr %".8"
	br label %.9
.9:
	%.12 = load i64, ptr %".8"
	%.13 = icmp ult i64 %.12, %.2
	br i1 %.13, label %.10, label %.11
.10:
	%.14 = load ptr, ptr %.first
	%.15 = getelementptr inbounds i8, ptr %.14, i64 %.12
	%.16 = load ptr, ptr %.second
	%.17 = getelementptr inbounds i64, ptr %.16, i64 %.12
	%.18 = load i8, ptr %.15
	%.19 = load i64, ptr %.17
	%.20 = sext i8 %.18 to i64
	%.21 = icmp eq i64 %.20, %.19
	br i1 %.21, label %.22, label %.5
.22:
	%.23 = add i64 %.12, 1
	store i64 %.23, ptr %".8"
	br label %.9
.11:
	ret i1 true
.5:
	ret i1 false
}

define linkonce_odr hidden void @"print Array<Int53>"(ptr %.first) #0 {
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
	%.9 = load ptr, ptr %.first
	%.10 = getelementptr inbounds i64, ptr %.9, i64 %.7
	%.11 = icmp eq i64 %.7, 0
	br i1 %.11, label %.12, label %.13
.12:
	br label %.14
.13:
	call void @fa_print_literal(ptr @.4, i64 2)
	br label %.14
.14:
	%.15 = load i64, ptr %.10
	call void @fa_print_integer(i64 %.15)
	%.16 = add i64 %.7, 1
	store i64 %.16, ptr %".3"
	br label %.4
.6:
	call void @fa_print_literal(ptr @.5, i64 1)
	ret void
}

define linkonce_odr hidden void @"release Array<Int53>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @"short fa_release"(ptr %.1)
	ret void
}

define linkonce_odr hidden void @"release Array<Int8>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @"short fa_release"(ptr %.1)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"items" = alloca { ptr, i64, i64 }, align 8
	%"wide" = alloca { ptr, i64, i64 }, align 8
	%"same" = alloca i1, align 1
	%.1 = call ptr @"short fa_allocate_items"(i64 2, i64 1)
	store ptr %.1, ptr %"items"
	%.2 = getelementptr inbounds i8, ptr %"items", i64 8
	store i64 2, ptr %.2
	%.3 = getelementptr inbounds i8, ptr %"items", i64 16
	store i64 2, ptr %.3
	%.4 = load ptr, ptr %"items"
	%.5 = getelementptr inbounds i8, ptr %.4, i64 0
	store i8 1, ptr %.5
	%.6 = load ptr, ptr %"items"
	%.7 = getelementptr inbounds i8, ptr %.6, i64 1
	store i8 -2, ptr %.7
	call void @"copy Array<Int8> to Array<Int53>"(ptr %"items", ptr %"wide")
	%.8 = call zeroext i1 @"equal Array<Int8> and Array<Int53>"(ptr %"items", ptr %"wide")
	store i1 %.8, ptr %"same"
	%.9 = load i1, ptr %"same"
	%.10 = select i1 %.9, ptr @.0, ptr @.1
	call void @fa_print_text(ptr %.10)
	call void @fa_print_literal(ptr @.2, i64 1)
	call void @"print Array<Int53>"(ptr %"wide")
	call void @fa_write_line(i1 zeroext false)
	call void @"release Array<Int53>"(ptr %"wide")
	call void @"release Array<Int8>"(ptr %"items")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
