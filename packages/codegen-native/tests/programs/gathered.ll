@.0 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"!" }
@.1 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"a" }
@.2 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"b" }
@.3 = private unnamed_addr constant [1 x i8] c" "
@.4 = private unnamed_addr constant [1 x i8] c"["
@.5 = private unnamed_addr constant [2 x i8] c", "
@.6 = private unnamed_addr constant [9 x i8] c"{ name = "
@.7 = private unnamed_addr constant [2 x i8] c" }"
@.8 = private unnamed_addr constant [1 x i8] c"]"

declare ptr @fa_allocate_items(i64, i64) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_quoted_text(ptr) nounwind
declare void @fa_print_text(ptr) nounwind
declare void @fa_release(ptr) nounwind
declare ptr @fa_text_concatenate(ptr, ptr) nounwind
declare ptr @fa_text_copy(ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define hidden void @"fa.mark"(ptr %.argument0) #0 {
	%".1" = alloca ptr, align 8
	%".9" = alloca ptr, align 8
	%.2 = load ptr, ptr %.argument0
	%.3 = getelementptr inbounds { ptr }, ptr %.2, i64 0
	%.4 = load ptr, ptr %.3
	%.5 = call ptr @fa_text_concatenate(ptr %.4, ptr @.0)
	store ptr %.5, ptr %".1"
	%.6 = load ptr, ptr %.argument0
	%.7 = getelementptr inbounds { ptr }, ptr %.6, i64 0
	%.8 = load ptr, ptr %.7
	call void @fa_text_release(ptr %.8)
	call void @llvm.memcpy.p0.p0.i64(ptr %.7, ptr %".1", i64 8, i1 false)
	%.10 = load ptr, ptr %.argument0
	%.11 = getelementptr inbounds { ptr }, ptr %.10, i64 1
	%.12 = load ptr, ptr %.11
	%.13 = call ptr @fa_text_concatenate(ptr %.12, ptr @.0)
	store ptr %.13, ptr %".9"
	%.14 = load ptr, ptr %.argument0
	%.15 = getelementptr inbounds { ptr }, ptr %.14, i64 1
	%.16 = load ptr, ptr %.15
	call void @fa_text_release(ptr %.16)
	call void @llvm.memcpy.p0.p0.i64(ptr %.15, ptr %".9", i64 8, i1 false)
	ret void
}

define linkonce_odr hidden void @"copy { name: String } to { name: String }"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = call ptr @fa_text_copy(ptr %.1)
	store ptr %.2, ptr %.second
	ret void
}

define linkonce_odr hidden void @"print inside { name: String }"(ptr %.first) #0 {
	call void @fa_print_literal(ptr @.6, i64 9)
	%.1 = load ptr, ptr %.first
	call void @fa_print_quoted_text(ptr %.1)
	call void @fa_print_literal(ptr @.7, i64 2)
	ret void
}

define linkonce_odr hidden void @"print Array<{ name: String }>"(ptr %.first) #0 {
	%".3" = alloca i64, align 8
	call void @fa_print_literal(ptr @.4, i64 1)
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
	call void @fa_print_literal(ptr @.5, i64 2)
	br label %.12
.12:
	%.13 = load ptr, ptr %.first
	%.14 = getelementptr inbounds { ptr }, ptr %.13, i64 %.7
	call void @"print inside { name: String }"(ptr %.14)
	%.15 = add i64 %.7, 1
	store i64 %.15, ptr %".3"
	br label %.4
.6:
	call void @fa_print_literal(ptr @.8, i64 1)
	ret void
}

define linkonce_odr hidden void @"release { name: String }"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @fa_text_release(ptr %.1)
	ret void
}

define linkonce_odr hidden void @"release Array<{ name: String }>"(ptr %.first) #0 {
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
	%.10 = getelementptr inbounds { ptr }, ptr %.9, i64 %.7
	call void @"release { name: String }"(ptr %.10)
	%.11 = add i64 %.7, 1
	store i64 %.11, ptr %".3"
	br label %.4
.6:
	%.12 = load ptr, ptr %.first
	call void @fa_release(ptr %.12)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"first" = alloca { ptr }, align 8
	%"second" = alloca { ptr }, align 8
	%"more" = alloca { ptr, i64, i64 }, align 8
	%".10" = alloca { ptr, i64, i64 }, align 8
	%".19" = alloca i64, align 8
	%".39" = alloca i64, align 8
	store ptr @.1, ptr %"first"
	store ptr @.2, ptr %"second"
	%.1 = call ptr @fa_allocate_items(i64 1, i64 8)
	store ptr %.1, ptr %"more"
	%.2 = getelementptr inbounds i8, ptr %"more", i64 8
	store i64 1, ptr %.2
	%.3 = getelementptr inbounds i8, ptr %"more", i64 16
	store i64 1, ptr %.3
	%.4 = load ptr, ptr %"more"
	%.5 = getelementptr inbounds { ptr }, ptr %.4, i64 0
	call void @"copy { name: String } to { name: String }"(ptr %"second", ptr %.5)
	%.6 = add i64 0, 1
	%.7 = getelementptr inbounds i8, ptr %"more", i64 8
	%.8 = load i64, ptr %.7
	%.9 = add i64 %.6, %.8
	%.11 = call ptr @fa_allocate_items(i64 %.9, i64 8)
	store ptr %.11, ptr %".10"
	%.12 = getelementptr inbounds i8, ptr %".10", i64 8
	store i64 %.9, ptr %.12
	%.13 = getelementptr inbounds i8, ptr %".10", i64 16
	store i64 %.9, ptr %.13
	%.14 = load ptr, ptr %".10"
	%.15 = getelementptr inbounds { ptr }, ptr %.14, i64 0
	call void @llvm.memcpy.p0.p0.i64(ptr %.15, ptr %"first", i64 8, i1 false)
	%.16 = add i64 0, 1
	%.17 = getelementptr inbounds i8, ptr %"more", i64 8
	%.18 = load i64, ptr %.17
	store i64 0, ptr %".19"
	br label %.20
.20:
	%.23 = load i64, ptr %".19"
	%.24 = icmp ult i64 %.23, %.18
	br i1 %.24, label %.21, label %.22
.21:
	%.25 = load ptr, ptr %"more"
	%.26 = getelementptr inbounds { ptr }, ptr %.25, i64 %.23
	%.27 = add i64 %.16, %.23
	%.28 = load ptr, ptr %".10"
	%.29 = getelementptr inbounds { ptr }, ptr %.28, i64 %.27
	call void @llvm.memcpy.p0.p0.i64(ptr %.29, ptr %.26, i64 8, i1 false)
	%.30 = add i64 %.23, 1
	store i64 %.30, ptr %".19"
	br label %.20
.22:
	%.31 = getelementptr inbounds i8, ptr %"more", i64 8
	%.32 = load i64, ptr %.31
	%.33 = add i64 %.16, %.32
	call void @"fa.mark"(ptr %".10")
	%.34 = load ptr, ptr %".10"
	%.35 = getelementptr inbounds { ptr }, ptr %.34, i64 0
	call void @llvm.memcpy.p0.p0.i64(ptr %"first", ptr %.35, i64 8, i1 false)
	%.36 = add i64 0, 1
	%.37 = getelementptr inbounds i8, ptr %"more", i64 8
	%.38 = load i64, ptr %.37
	store i64 0, ptr %".39"
	br label %.40
.40:
	%.43 = load i64, ptr %".39"
	%.44 = icmp ult i64 %.43, %.38
	br i1 %.44, label %.41, label %.42
.41:
	%.45 = load ptr, ptr %"more"
	%.46 = getelementptr inbounds { ptr }, ptr %.45, i64 %.43
	%.47 = add i64 %.36, %.43
	%.48 = load ptr, ptr %".10"
	%.49 = getelementptr inbounds { ptr }, ptr %.48, i64 %.47
	call void @llvm.memcpy.p0.p0.i64(ptr %.46, ptr %.49, i64 8, i1 false)
	%.50 = add i64 %.43, 1
	store i64 %.50, ptr %".39"
	br label %.40
.42:
	%.51 = getelementptr inbounds i8, ptr %"more", i64 8
	%.52 = load i64, ptr %.51
	%.53 = add i64 %.36, %.52
	%.54 = load ptr, ptr %".10"
	call void @fa_release(ptr %.54)
	%.55 = load ptr, ptr %"first"
	call void @fa_print_text(ptr %.55)
	call void @fa_print_literal(ptr @.3, i64 1)
	call void @"print Array<{ name: String }>"(ptr %"more")
	call void @fa_write_line(i1 zeroext false)
	call void @"release Array<{ name: String }>"(ptr %"more")
	call void @"release { name: String }"(ptr %"second")
	call void @"release { name: String }"(ptr %"first")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
