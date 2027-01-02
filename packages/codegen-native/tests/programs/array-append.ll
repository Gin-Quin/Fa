@.0 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"a" }
@.1 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"b" }
@.2 = private unnamed_addr constant [1 x i8] c"["
@.3 = private unnamed_addr constant [2 x i8] c", "
@.4 = private unnamed_addr constant [1 x i8] c"]"
@.5 = private unnamed_addr constant [1 x i8] c" "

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
declare void @fa_array_reserve(ptr, i64, i64, i64) nounwind
define linkonce_odr hidden void @"short fa_array_reserve"(ptr %0, i64 %1, i64 %2, i64 %3) alwaysinline nounwind {
	%place = getelementptr i8, ptr %0, i64 8
	%length = load i64, ptr %place
	%limit = getelementptr i8, ptr %0, i64 16
	%capacity = load i64, ptr %limit
	%free = sub i64 %capacity, %length
	%skips = icmp ule i64 %1, %free
	br i1 %skips, label %end, label %call
end:
	ret void
call:
	call void @fa_array_reserve(ptr %0, i64 %1, i64 %2, i64 %3)
	ret void
}
declare void @fa_print_integer(i64) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_quoted_text(ptr) nounwind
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
declare ptr @fa_text_copy(ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden void @"print Array<Int53>"(ptr %.first) #0 {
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
	%.10 = getelementptr inbounds i64, ptr %.9, i64 %.7
	%.11 = icmp eq i64 %.7, 0
	br i1 %.11, label %.12, label %.13
.12:
	br label %.14
.13:
	call void @fa_print_literal(ptr @.3, i64 2)
	br label %.14
.14:
	%.15 = load i64, ptr %.10
	call void @fa_print_integer(i64 %.15)
	%.16 = add i64 %.7, 1
	store i64 %.16, ptr %".3"
	br label %.4
.6:
	call void @fa_print_literal(ptr @.4, i64 1)
	ret void
}

define linkonce_odr hidden void @"print Array<String>"(ptr %.first) #0 {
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
	call void @fa_print_quoted_text(ptr %.15)
	%.16 = add i64 %.7, 1
	store i64 %.16, ptr %".3"
	br label %.4
.6:
	call void @fa_print_literal(ptr @.4, i64 1)
	ret void
}

define linkonce_odr hidden void @"release Array<String>"(ptr %.first) #0 {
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
	call void @fa_text_release(ptr %.11)
	%.12 = add i64 %.7, 1
	store i64 %.12, ptr %".3"
	br label %.4
.6:
	%.13 = load ptr, ptr %.first
	call void @"short fa_release"(ptr %.13)
	ret void
}

define linkonce_odr hidden void @"release Array<Int53>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @"short fa_release"(ptr %.1)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"numbers" = alloca { ptr, i64, i64 }, align 8
	%"others" = alloca { ptr, i64, i64 }, align 8
	%".13" = alloca { ptr, i64, i64 }, align 8
	%"names" = alloca { ptr, i64, i64 }, align 8
	%"more" = alloca { ptr, i64, i64 }, align 8
	%".43" = alloca i64, align 8
	%".57" = alloca { ptr, i64, i64 }, align 8
	%.1 = call ptr @"short fa_allocate_items"(i64 1, i64 8)
	store ptr %.1, ptr %"numbers"
	%.2 = getelementptr inbounds i8, ptr %"numbers", i64 8
	store i64 1, ptr %.2
	%.3 = getelementptr inbounds i8, ptr %"numbers", i64 16
	store i64 1, ptr %.3
	%.4 = load ptr, ptr %"numbers"
	%.5 = getelementptr inbounds i64, ptr %.4, i64 0
	store i64 1, ptr %.5
	%.6 = call ptr @"short fa_allocate_items"(i64 2, i64 8)
	store ptr %.6, ptr %"others"
	%.7 = getelementptr inbounds i8, ptr %"others", i64 8
	store i64 2, ptr %.7
	%.8 = getelementptr inbounds i8, ptr %"others", i64 16
	store i64 2, ptr %.8
	%.9 = load ptr, ptr %"others"
	%.10 = getelementptr inbounds i64, ptr %.9, i64 0
	store i64 2, ptr %.10
	%.11 = load ptr, ptr %"others"
	%.12 = getelementptr inbounds i64, ptr %.11, i64 1
	store i64 3, ptr %.12
	call void @"short fa_array_reserve"(ptr %"numbers", i64 2, i64 8, i64 4)
	call void @llvm.memcpy.p0.p0.i64(ptr %".13", ptr %"others", i64 24, i1 false)
	%.14 = getelementptr inbounds i8, ptr %".13", i64 8
	%.15 = load i64, ptr %.14
	%.16 = getelementptr inbounds i8, ptr %"numbers", i64 8
	%.17 = load i64, ptr %.16
	call void @"short fa_array_reserve"(ptr %"numbers", i64 %.15, i64 8, i64 4)
	%.18 = add i64 %.17, %.15
	%.19 = getelementptr inbounds i8, ptr %"numbers", i64 8
	store i64 %.18, ptr %.19
	%.20 = load ptr, ptr %".13"
	%.21 = load ptr, ptr %"numbers"
	%.22 = getelementptr inbounds i64, ptr %.21, i64 %.17
	%.23 = mul i64 %.15, 8
	call void @llvm.memcpy.p0.p0.i64(ptr %.22, ptr %.20, i64 %.23, i1 false)
	%.24 = load ptr, ptr %".13"
	call void @"short fa_release"(ptr %.24)
	%.25 = call ptr @"short fa_allocate_items"(i64 1, i64 8)
	store ptr %.25, ptr %"names"
	%.26 = getelementptr inbounds i8, ptr %"names", i64 8
	store i64 1, ptr %.26
	%.27 = getelementptr inbounds i8, ptr %"names", i64 16
	store i64 1, ptr %.27
	%.28 = load ptr, ptr %"names"
	%.29 = getelementptr inbounds ptr, ptr %.28, i64 0
	store ptr @.0, ptr %.29
	%.30 = call ptr @"short fa_allocate_items"(i64 1, i64 8)
	store ptr %.30, ptr %"more"
	%.31 = getelementptr inbounds i8, ptr %"more", i64 8
	store i64 1, ptr %.31
	%.32 = getelementptr inbounds i8, ptr %"more", i64 16
	store i64 1, ptr %.32
	%.33 = load ptr, ptr %"more"
	%.34 = getelementptr inbounds ptr, ptr %.33, i64 0
	store ptr @.1, ptr %.34
	%.35 = getelementptr inbounds i8, ptr %"more", i64 8
	%.36 = load i64, ptr %.35
	%.37 = getelementptr inbounds i8, ptr %"names", i64 8
	%.38 = load i64, ptr %.37
	call void @"short fa_array_reserve"(ptr %"names", i64 %.36, i64 8, i64 4)
	%.39 = add i64 %.38, %.36
	%.40 = getelementptr inbounds i8, ptr %"names", i64 8
	store i64 %.39, ptr %.40
	%.41 = getelementptr inbounds i8, ptr %"more", i64 8
	%.42 = load i64, ptr %.41
	store i64 0, ptr %".43"
	br label %.44
.44:
	%.47 = load i64, ptr %".43"
	%.48 = icmp ult i64 %.47, %.42
	br i1 %.48, label %.45, label %.46
.45:
	%.49 = load ptr, ptr %"more"
	%.50 = getelementptr inbounds ptr, ptr %.49, i64 %.47
	%.51 = add i64 %.38, %.47
	%.52 = load ptr, ptr %"names"
	%.53 = getelementptr inbounds ptr, ptr %.52, i64 %.51
	%.54 = load ptr, ptr %.50
	%.55 = call ptr @fa_text_copy(ptr %.54)
	store ptr %.55, ptr %.53
	%.56 = add i64 %.47, 1
	store i64 %.56, ptr %".43"
	br label %.44
.46:
	call void @llvm.memcpy.p0.p0.i64(ptr %".57", ptr %"more", i64 24, i1 false)
	%.58 = getelementptr inbounds i8, ptr %".57", i64 8
	%.59 = load i64, ptr %.58
	%.60 = getelementptr inbounds i8, ptr %"names", i64 8
	%.61 = load i64, ptr %.60
	call void @"short fa_array_reserve"(ptr %"names", i64 %.59, i64 8, i64 4)
	%.62 = add i64 %.61, %.59
	%.63 = getelementptr inbounds i8, ptr %"names", i64 8
	store i64 %.62, ptr %.63
	%.64 = load ptr, ptr %".57"
	%.65 = load ptr, ptr %"names"
	%.66 = getelementptr inbounds ptr, ptr %.65, i64 %.61
	%.67 = mul i64 %.59, 8
	call void @llvm.memcpy.p0.p0.i64(ptr %.66, ptr %.64, i64 %.67, i1 false)
	%.68 = load ptr, ptr %".57"
	call void @"short fa_release"(ptr %.68)
	call void @"print Array<Int53>"(ptr %"numbers")
	call void @fa_print_literal(ptr @.5, i64 1)
	call void @"print Array<String>"(ptr %"names")
	call void @fa_write_line(i1 zeroext false)
	call void @"release Array<String>"(ptr %"names")
	call void @"release Array<Int53>"(ptr %"numbers")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
