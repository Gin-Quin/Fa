@.0 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"b" }
@.1 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"a" }
@.2 = private unnamed_addr constant [1 x i8] c" "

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
declare void @fa_array_close(ptr, i64, i64) nounwind
declare ptr @fa_array_open(ptr, i64, i64, i64) nounwind
define linkonce_odr hidden ptr @"short fa_array_open"(ptr %0, i64 %1, i64 %2, i64 %3) alwaysinline nounwind {
	%place = getelementptr i8, ptr %0, i64 8
	%length = load i64, ptr %place
	%limit = getelementptr i8, ptr %0, i64 16
	%capacity = load i64, ptr %limit
	%fits = icmp ult i64 %length, %capacity
	%ends = icmp eq i64 %1, %length
	%skips = and i1 %fits, %ends
	br i1 %skips, label %end, label %call
end:
	%longer = add i64 %length, 1
	store i64 %longer, ptr %place
	%items = load ptr, ptr %0
	%offset = mul i64 %length, %2
	%room = getelementptr i8, ptr %items, i64 %offset
	ret ptr %room
call:
	%result = call ptr @fa_array_open(ptr %0, i64 %1, i64 %2, i64 %3)
	ret ptr %result
}
declare void @fa_array_sort(ptr, i64, ptr) nounwind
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
declare ptr @fa_text_copy(ptr) nounwind
declare i32 @fa_text_order(ptr, ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden i32 @"order String"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = load ptr, ptr %.second
	%.3 = call i32 @fa_text_order(ptr %.1, ptr %.2)
	ret i32 %.3
}

define linkonce_odr hidden void @"move String? to String"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = icmp eq ptr %.1, null
	%.3 = zext i1 %.2 to i8
	switch i8 %.3, label %.7 [ i8 0, label %.5 i8 1, label %.6 ]
.7:
	unreachable
.5:
	%.8 = load ptr, ptr %.first
	call void @llvm.memset.p0.i64(ptr %.first, i8 0, i64 8, i1 false)
	store ptr %.8, ptr %.second
	br label %.4
.6:
	unreachable
.4:
	ret void
}

define linkonce_odr hidden void @"release String?"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = icmp eq ptr %.1, null
	%.3 = zext i1 %.2 to i8
	switch i8 %.3, label %.7 [ i8 0, label %.5 i8 1, label %.6 ]
.7:
	unreachable
.5:
	%.8 = load ptr, ptr %.first
	call void @fa_text_release(ptr %.8)
	br label %.4
.6:
	br label %.4
.4:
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

define hidden void @"fa.main"() #0 {
	%"items" = alloca { ptr, i64, i64 }, align 8
	%".6" = alloca ptr, align 8
	%".24" = alloca ptr, align 8
	%"last" = alloca ptr, align 8
	%"first" = alloca ptr, align 8
	%"%0" = alloca i1, align 1
	%"%1" = alloca ptr, align 8
	%.1 = call ptr @"short fa_allocate_items"(i64 1, i64 8)
	store ptr %.1, ptr %"items"
	%.2 = getelementptr inbounds i8, ptr %"items", i64 8
	store i64 1, ptr %.2
	%.3 = getelementptr inbounds i8, ptr %"items", i64 16
	store i64 1, ptr %.3
	%.4 = load ptr, ptr %"items"
	%.5 = getelementptr inbounds ptr, ptr %.4, i64 0
	store ptr @.0, ptr %.5
	%.7 = load ptr, ptr %"items"
	%.8 = getelementptr inbounds ptr, ptr %.7, i64 0
	%.9 = load ptr, ptr %.8
	%.10 = call ptr @fa_text_copy(ptr %.9)
	store ptr %.10, ptr %".6"
	%.11 = getelementptr inbounds i8, ptr %"items", i64 8
	%.12 = load i64, ptr %.11
	%.15 = getelementptr inbounds i8, ptr %"items", i64 16
	%.16 = load i64, ptr %.15
	%.17 = icmp ne i64 %.12, %.16
	br i1 %.17, label %.18, label %.13
.18:
	%.19 = add i64 %.12, 1
	%.20 = getelementptr inbounds i8, ptr %"items", i64 8
	store i64 %.19, ptr %.20
	br label %.14
.13:
	%.21 = call ptr @"short fa_array_open"(ptr %"items", i64 %.12, i64 8, i64 4)
	br label %.14
.14:
	%.22 = load ptr, ptr %"items"
	%.23 = getelementptr inbounds ptr, ptr %.22, i64 %.12
	call void @llvm.memcpy.p0.p0.i64(ptr %.23, ptr %".6", i64 8, i1 false)
	store ptr @.1, ptr %".24"
	%.25 = call ptr @"short fa_array_open"(ptr %"items", i64 0, i64 8, i64 4)
	call void @llvm.memcpy.p0.p0.i64(ptr %.25, ptr %".24", i64 8, i1 false)
	%.26 = load ptr, ptr %"items"
	%.27 = getelementptr inbounds ptr, ptr %.26, i64 1
	%.28 = load ptr, ptr %.27
	call void @fa_text_release(ptr %.28)
	call void @fa_array_close(ptr %"items", i64 1, i64 8)
	%.29 = getelementptr inbounds i8, ptr %"items", i64 8
	%.30 = load i64, ptr %.29
	%.31 = sub i64 %.30, 1
	%.32 = icmp eq i64 %.30, 0
	br i1 %.32, label %.33, label %.34
.33:
	store ptr null, ptr %"last"
	br label %.35
.34:
	%.36 = load ptr, ptr %"items"
	%.37 = getelementptr inbounds ptr, ptr %.36, i64 %.31
	%.38 = load ptr, ptr %.37
	call void @llvm.memset.p0.i64(ptr %.37, i8 0, i64 8, i1 false)
	store ptr %.38, ptr %"last"
	%.39 = getelementptr inbounds i8, ptr %"items", i64 8
	store i64 %.31, ptr %.39
	br label %.35
.35:
	call void @fa_array_sort(ptr %"items", i64 8, ptr @"order String")
	%.40 = load ptr, ptr %"items"
	%.41 = getelementptr inbounds ptr, ptr %.40, i64 0
	call void @llvm.memcpy.p0.p0.i64(ptr %"first", ptr %.41, i64 8, i1 false)
	call void @fa_array_close(ptr %"items", i64 0, i64 8)
	%.42 = load ptr, ptr %"last"
	%.43 = icmp eq ptr %.42, null
	%.44 = zext i1 %.43 to i8
	%.45 = icmp eq i8 %.44, 0
	store i1 %.45, ptr %"%0"
	%.46 = load i1, ptr %"%0"
	br i1 %.46, label %.47, label %.48
.47:
	call void @"move String? to String"(ptr %"last", ptr %"%1")
	%.50 = load ptr, ptr %"%1"
	call void @fa_print_text(ptr %.50)
	call void @fa_print_literal(ptr @.2, i64 1)
	%.51 = load ptr, ptr %"first"
	call void @fa_print_text(ptr %.51)
	call void @fa_write_line(i1 zeroext false)
	%.52 = load ptr, ptr %"%1"
	call void @fa_text_release(ptr %.52)
	br label %.49
.48:
	br label %.49
.49:
	%.53 = load ptr, ptr %"first"
	call void @fa_text_release(ptr %.53)
	call void @"release String?"(ptr %"last")
	call void @"release Array<String>"(ptr %"items")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
