@.0 = private unnamed_addr constant [4 x i8] c"none"
@.1 = private unnamed_addr constant [1 x i8] c" "
@.2 = private unnamed_addr constant [1 x i8] c"["
@.3 = private unnamed_addr constant [2 x i8] c", "
@.4 = private unnamed_addr constant [1 x i8] c"]"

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

define hidden i64 @"fa.last"(ptr %.argument0, i64 %.argument1) #0 {
	%"index" = alloca i64, align 8
	%"selected" = alloca i64, align 8
	store i64 %.argument1, ptr %"index"
	call void @llvm.memset.p0.i64(ptr %"selected", i8 0, i64 8, i1 false)
	%.1 = load i64, ptr %"index"
	%.2 = load ptr, ptr %.argument0
	%.3 = getelementptr inbounds i64, ptr %.2, i64 %.1
	%.4 = ptrtoint ptr %.3 to i64
	%.5 = ptrtoint ptr %.argument0 to i64
	%.6 = sub i64 %.4, %.5
	%.7 = icmp ult i64 %.6, 24
	%.8 = xor i64 %.6, -1
	%.9 = select i1 %.7, i64 %.8, i64 %.4
	store i64 %.9, ptr %"selected"
	%.10 = load i64, ptr %"selected"
	ret i64 %.10
}

define linkonce_odr hidden void @"print None"(ptr %.first) #0 {
	call void @fa_print_literal(ptr @.0, i64 4)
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

define linkonce_odr hidden void @"release Array<Int53>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @"short fa_release"(ptr %.1)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"items" = alloca { ptr, i64, i64 }, align 8
	%"found" = alloca i1, align 1
	%"missing" = alloca ptr, align 8
	%"selected" = alloca i64, align 8
	%"item" = alloca ptr, align 8
	%".24" = alloca { i8, [1 x i64] }, align 8
	%".33" = alloca i64, align 8
	%.1 = call ptr @"short fa_allocate_items"(i64 2, i64 8)
	store ptr %.1, ptr %"items"
	%.2 = getelementptr inbounds i8, ptr %"items", i64 8
	store i64 2, ptr %.2
	%.3 = getelementptr inbounds i8, ptr %"items", i64 16
	store i64 2, ptr %.3
	%.4 = load ptr, ptr %"items"
	%.5 = getelementptr inbounds i64, ptr %.4, i64 0
	store i64 1, ptr %.5
	%.6 = load ptr, ptr %"items"
	%.7 = getelementptr inbounds i64, ptr %.6, i64 1
	store i64 2, ptr %.7
	store i1 false, ptr %"found"
	%.8 = load i1, ptr %"found"
	br i1 %.8, label %.9, label %.10
.9:
	%.12 = load ptr, ptr %"items"
	%.13 = getelementptr inbounds i64, ptr %.12, i64 0
	store ptr %.13, ptr %"missing"
	br label %.11
.10:
	store ptr null, ptr %"missing"
	br label %.11
.11:
	%.14 = call i64 @"fa.last"(ptr %"items", i64 1)
	store i64 %.14, ptr %"selected"
	%.15 = load i64, ptr %"selected"
	%.16 = xor i64 %.15, -1
	%.17 = getelementptr i8, ptr %"items", i64 %.16
	%.18 = inttoptr i64 %.15 to ptr
	%.19 = icmp slt i64 %.15, 0
	%.20 = select i1 %.19, ptr %.17, ptr %.18
	%.21 = icmp eq i64 %.15, 0
	%.22 = select i1 %.21, ptr null, ptr %.20
	store ptr %.22, ptr %"item"
	%.23 = load ptr, ptr %"missing"
	%.25 = icmp ne ptr %.23, null
	br i1 %.25, label %.26, label %.27
.26:
	%.29 = load i64, ptr %.23
	store i8 0, ptr %".24"
	%.30 = getelementptr inbounds i8, ptr %".24", i64 8
	store i64 %.29, ptr %.30
	br label %.28
.27:
	store i8 1, ptr %".24"
	br label %.28
.28:
	call void @"print Int53?"(ptr %".24")
	call void @fa_print_literal(ptr @.1, i64 1)
	%.31 = load ptr, ptr %"item"
	%.32 = load i64, ptr %.31
	call void @fa_print_integer(i64 %.32)
	call void @fa_write_line(i1 zeroext false)
	store i64 5, ptr %".33"
	%.34 = load ptr, ptr %"item"
	call void @llvm.memcpy.p0.p0.i64(ptr %.34, ptr %".33", i64 8, i1 false)
	call void @"print Array<Int53>"(ptr %"items")
	call void @fa_write_line(i1 zeroext false)
	call void @"release Array<Int53>"(ptr %"items")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
