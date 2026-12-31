@.0 = private unnamed_addr constant [1 x i8] c" "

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
declare i64 @fa_hash_key(ptr, ptr) nounwind
declare i64 @fa_hash_pair(i64, i64) nounwind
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
declare i64 @fa_table_find(ptr, ptr, i64, ptr) nounwind
declare ptr @fa_table_push(ptr, i64, i64) nounwind
declare void @fa_table_release(ptr) nounwind
define linkonce_odr hidden void @"short fa_table_release"(ptr %0) alwaysinline nounwind {
	%place = getelementptr i8, ptr %0, i64 24
	%index = load ptr, ptr %place
	%skips = icmp eq ptr %index, null
	br i1 %skips, label %end, label %call
end:
	ret void
call:
	call void @fa_table_release(ptr %0)
	ret void
}
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden i64 @"hash Int53 | Int64"(ptr %.first) #0 {
	%".1" = alloca i64, align 8
	store i64 0, ptr %".1"
	%.2 = load i8, ptr %.first
	%.3 = zext i8 %.2 to i64
	%.4 = load i8, ptr %.first
	%.5 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.4, label %.9 [ i8 0, label %.7 i8 1, label %.8 ]
.9:
	unreachable
.7:
	%.10 = load i64, ptr %.5
	%.11 = lshr i64 %.10, 0
	store i64 %.11, ptr %".1"
	br label %.6
.8:
	%.12 = load i64, ptr %.5
	%.13 = lshr i64 %.12, 0
	store i64 %.13, ptr %".1"
	br label %.6
.6:
	%.14 = load i64, ptr %".1"
	ret i64 %.14
}

define linkonce_odr hidden zeroext i1 @"same key Int53 | Int64 and Int53 | Int64"(ptr %.first, ptr %.second) #0 {
	%.1 = load i8, ptr %.first
	%.2 = icmp eq i8 %.1, 0
	%.3 = load i8, ptr %.second
	%.4 = icmp eq i8 %.3, 0
	%.5 = and i1 %.2, %.4
	br i1 %.5, label %.6, label %.7
.6:
	%.8 = getelementptr inbounds i8, ptr %.first, i64 8
	%.9 = getelementptr inbounds i8, ptr %.second, i64 8
	%.10 = load i64, ptr %.8
	%.11 = load i64, ptr %.9
	%.12 = icmp eq i64 %.10, %.11
	ret i1 %.12
.7:
	%.13 = load i8, ptr %.first
	%.14 = icmp eq i8 %.13, 0
	%.15 = load i8, ptr %.second
	%.16 = icmp eq i8 %.15, 1
	%.17 = and i1 %.14, %.16
	br i1 %.17, label %.18, label %.19
.18:
	%.20 = getelementptr inbounds i8, ptr %.first, i64 8
	%.21 = getelementptr inbounds i8, ptr %.second, i64 8
	%.22 = load i64, ptr %.20
	%.23 = load i64, ptr %.21
	%.24 = icmp eq i64 %.22, %.23
	ret i1 %.24
.19:
	%.25 = load i8, ptr %.first
	%.26 = icmp eq i8 %.25, 1
	%.27 = load i8, ptr %.second
	%.28 = icmp eq i8 %.27, 0
	%.29 = and i1 %.26, %.28
	br i1 %.29, label %.30, label %.31
.30:
	%.32 = getelementptr inbounds i8, ptr %.first, i64 8
	%.33 = getelementptr inbounds i8, ptr %.second, i64 8
	%.34 = load i64, ptr %.32
	%.35 = load i64, ptr %.33
	%.36 = icmp eq i64 %.34, %.35
	ret i1 %.36
.31:
	%.37 = load i8, ptr %.first
	%.38 = icmp eq i8 %.37, 1
	%.39 = load i8, ptr %.second
	%.40 = icmp eq i8 %.39, 1
	%.41 = and i1 %.38, %.40
	br i1 %.41, label %.42, label %.43
.42:
	%.44 = getelementptr inbounds i8, ptr %.first, i64 8
	%.45 = getelementptr inbounds i8, ptr %.second, i64 8
	%.46 = load i64, ptr %.44
	%.47 = load i64, ptr %.45
	%.48 = icmp eq i64 %.46, %.47
	ret i1 %.48
.43:
	ret i1 false
}

define linkonce_odr hidden zeroext i1 @"put Set<Int53 | Int64>"(ptr %.first, ptr %.second) #0 {
	%.1 = call i64 @fa_hash_key(ptr %.second, ptr @"hash Int53 | Int64")
	%.2 = call i64 @fa_hash_pair(i64 %.1, i64 0)
	%.3 = call i64 @fa_table_find(ptr %.first, ptr %.second, i64 %.2, ptr @"same key Int53 | Int64 and Int53 | Int64")
	%.4 = icmp slt i64 %.3, 0
	br i1 %.4, label %.5, label %.6
.5:
	%.8 = call ptr @fa_table_push(ptr %.first, i64 %.2, i64 16)
	call void @llvm.memcpy.p0.p0.i64(ptr %.8, ptr %.second, i64 16, i1 false)
	br label %.7
.6:
	br label %.7
.7:
	ret i1 %.4
}

define linkonce_odr hidden void @"release Set<Int53 | Int64>"(ptr %.first) #0 {
	call void @"short fa_table_release"(ptr %.first)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"wide" = alloca i64, align 8
	%"own" = alloca { i8, [1 x i64] }, align 8
	%"other" = alloca { i8, [1 x i64] }, align 8
	%"items" = alloca { ptr, i64, i64, ptr }, align 8
	%".4" = alloca { ptr, i64, i64 }, align 8
	%".15" = alloca i64, align 8
	%"position" = alloca i64, align 8
	%".26" = alloca { i8, [1 x i64] }, align 8
	%"count" = alloca i64, align 8
	store i64 3, ptr %"wide"
	store i8 0, ptr %"own"
	%.1 = getelementptr inbounds i8, ptr %"own", i64 8
	store i64 3, ptr %.1
	%.2 = load i64, ptr %"wide"
	store i8 1, ptr %"other"
	%.3 = getelementptr inbounds i8, ptr %"other", i64 8
	store i64 %.2, ptr %.3
	%.5 = call ptr @"short fa_allocate_items"(i64 3, i64 16)
	store ptr %.5, ptr %".4"
	%.6 = getelementptr inbounds i8, ptr %".4", i64 8
	store i64 3, ptr %.6
	%.7 = getelementptr inbounds i8, ptr %".4", i64 16
	store i64 3, ptr %.7
	%.8 = load ptr, ptr %".4"
	%.9 = getelementptr inbounds { i8, [1 x i64] }, ptr %.8, i64 0
	call void @llvm.memcpy.p0.p0.i64(ptr %.9, ptr %"own", i64 16, i1 false)
	%.10 = load ptr, ptr %".4"
	%.11 = getelementptr inbounds { i8, [1 x i64] }, ptr %.10, i64 1
	call void @llvm.memcpy.p0.p0.i64(ptr %.11, ptr %"other", i64 16, i1 false)
	%.12 = load ptr, ptr %".4"
	%.13 = getelementptr inbounds { i8, [1 x i64] }, ptr %.12, i64 2
	store i8 1, ptr %.13
	%.14 = getelementptr inbounds i8, ptr %.13, i64 8
	store i64 -9223372036854775808, ptr %.14
	call void @llvm.memset.p0.i64(ptr %"items", i8 0, i64 32, i1 false)
	store i64 0, ptr %".15"
	br label %.16
.16:
	%.19 = load i64, ptr %".15"
	%.20 = icmp ult i64 %.19, 3
	br i1 %.20, label %.17, label %.18
.17:
	%.21 = load ptr, ptr %".4"
	%.22 = getelementptr inbounds { i8, [1 x i64] }, ptr %.21, i64 %.19
	%.23 = call zeroext i1 @"put Set<Int53 | Int64>"(ptr %"items", ptr %.22)
	%.24 = add i64 %.19, 1
	store i64 %.24, ptr %".15"
	br label %.16
.18:
	%.25 = load ptr, ptr %".4"
	call void @"short fa_release"(ptr %.25)
	%.27 = load i64, ptr %"wide"
	store i8 1, ptr %".26"
	%.28 = getelementptr inbounds i8, ptr %".26", i64 8
	store i64 %.27, ptr %.28
	%.29 = call i64 @fa_hash_key(ptr %".26", ptr @"hash Int53 | Int64")
	%.30 = call i64 @fa_hash_pair(i64 %.29, i64 0)
	%.31 = call i64 @fa_table_find(ptr %"items", ptr %".26", i64 %.30, ptr @"same key Int53 | Int64 and Int53 | Int64")
	store i64 %.31, ptr %"position"
	%.32 = getelementptr inbounds i8, ptr %"items", i64 8
	%.33 = load i64, ptr %.32
	store i64 %.33, ptr %"count"
	%.34 = load i64, ptr %"count"
	call void @fa_print_integer(i64 %.34)
	call void @fa_print_literal(ptr @.0, i64 1)
	%.35 = load i64, ptr %"position"
	call void @fa_print_integer(i64 %.35)
	call void @fa_write_line(i1 zeroext false)
	call void @"release Set<Int53 | Int64>"(ptr %"items")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
