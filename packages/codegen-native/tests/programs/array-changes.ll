@.0 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"b" }
@.1 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"a" }
@.2 = private unnamed_addr constant [1 x i8] c" "

declare ptr @fa_allocate_items(i64, i64) nounwind
declare void @fa_array_close(ptr, i64, i64) nounwind
declare ptr @fa_array_open(ptr, i64, i64) nounwind
declare void @fa_array_sort(ptr, i64, ptr) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_text(ptr) nounwind
declare void @fa_release(ptr) nounwind
declare ptr @fa_text_copy(ptr) nounwind
declare i32 @fa_text_order(ptr, ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define internal void @"move String to String?"(ptr %.first, ptr %.second) #0 {
	store i8 0, ptr %.second
	%.1 = getelementptr inbounds i8, ptr %.second, i64 8
	%.2 = load ptr, ptr %.first
	call void @llvm.memset.p0.i64(ptr %.first, i8 0, i64 8, i1 false)
	store ptr %.2, ptr %.1
	ret void
}

define internal i32 @"order String"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = load ptr, ptr %.second
	%.3 = call i32 @fa_text_order(ptr %.1, ptr %.2)
	ret i32 %.3
}

define internal void @"copy String? to String"(ptr %.first, ptr %.second) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	%.7 = load ptr, ptr %.2
	%.8 = call ptr @fa_text_copy(ptr %.7)
	store ptr %.8, ptr %.second
	br label %.3
.5:
	unreachable
.3:
	ret void
}

define internal void @"release String?"(ptr %.first) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	%.7 = load ptr, ptr %.2
	call void @fa_text_release(ptr %.7)
	br label %.3
.5:
	br label %.3
.3:
	ret void
}

define internal void @"release Array<String>"(ptr %.first) #0 {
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
	call void @fa_release(ptr %.13)
	ret void
}

define internal void @"fa.main"() #0 {
	%"items" = alloca { ptr, i64, i64 }, align 8
	%".6" = alloca ptr, align 8
	%".14" = alloca ptr, align 8
	%"last" = alloca { i8, [1 x i64] }, align 8
	%"first" = alloca ptr, align 8
	%"%0" = alloca i1, align 1
	%"%1" = alloca ptr, align 8
	%.1 = call ptr @fa_allocate_items(i64 1, i64 8)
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
	%.13 = call ptr @fa_array_open(ptr %"items", i64 %.12, i64 8)
	call void @llvm.memcpy.p0.p0.i64(ptr %.13, ptr %".6", i64 8, i1 false)
	store ptr @.1, ptr %".14"
	%.15 = call ptr @fa_array_open(ptr %"items", i64 0, i64 8)
	call void @llvm.memcpy.p0.p0.i64(ptr %.15, ptr %".14", i64 8, i1 false)
	%.16 = load ptr, ptr %"items"
	%.17 = getelementptr inbounds ptr, ptr %.16, i64 1
	%.18 = load ptr, ptr %.17
	call void @fa_text_release(ptr %.18)
	call void @fa_array_close(ptr %"items", i64 1, i64 8)
	%.19 = getelementptr inbounds i8, ptr %"items", i64 8
	%.20 = load i64, ptr %.19
	%.24 = icmp ne i64 %.20, 0
	br i1 %.24, label %.21, label %.22
.22:
	store i8 1, ptr %"last"
	br label %.23
.21:
	%.25 = sub i64 %.20, 1
	%.26 = load ptr, ptr %"items"
	%.27 = getelementptr inbounds ptr, ptr %.26, i64 %.25
	call void @"move String to String?"(ptr %.27, ptr %"last")
	%.28 = load ptr, ptr %.27
	call void @fa_text_release(ptr %.28)
	call void @fa_array_close(ptr %"items", i64 %.25, i64 8)
	br label %.23
.23:
	call void @fa_array_sort(ptr %"items", i64 8, ptr @"order String")
	%.29 = load ptr, ptr %"items"
	%.30 = getelementptr inbounds ptr, ptr %.29, i64 0
	%.31 = load ptr, ptr %.30
	call void @llvm.memset.p0.i64(ptr %.30, i8 0, i64 8, i1 false)
	store ptr %.31, ptr %"first"
	%.32 = load ptr, ptr %.30
	call void @fa_text_release(ptr %.32)
	call void @fa_array_close(ptr %"items", i64 0, i64 8)
	%.33 = load i8, ptr %"last"
	%.34 = icmp eq i8 %.33, 0
	store i1 %.34, ptr %"%0"
	%.35 = load i1, ptr %"%0"
	br i1 %.35, label %.36, label %.37
.36:
	call void @"copy String? to String"(ptr %"last", ptr %"%1")
	%.39 = load ptr, ptr %"%1"
	call void @fa_print_text(ptr %.39)
	call void @fa_print_literal(ptr @.2, i64 1)
	%.40 = load ptr, ptr %"first"
	call void @fa_print_text(ptr %.40)
	call void @fa_write_line(i1 zeroext false)
	%.41 = load ptr, ptr %"%1"
	call void @fa_text_release(ptr %.41)
	br label %.38
.37:
	br label %.38
.38:
	%.42 = load ptr, ptr %"first"
	call void @fa_text_release(ptr %.42)
	call void @"release String?"(ptr %"last")
	call void @"release Array<String>"(ptr %"items")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
