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
define linkonce_odr hidden ptr @"short fa_allocate_items"(i64 %0, i64 %1) alwaysinline nounwind {
	%skips = icmp eq i64 %0, 0
	br i1 %skips, label %end, label %call
end:
	ret ptr null
call:
	%result = call ptr @fa_allocate_items(i64 %0, i64 %1)
	ret ptr %result
}
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_quoted_text(ptr) nounwind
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
declare void @fa_text_append(ptr, ptr) nounwind
declare ptr @fa_text_copy(ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define hidden void @"fa.mark"(ptr %.argument0) #0 {
	%.1 = load ptr, ptr %.argument0
	%.2 = getelementptr inbounds { ptr }, ptr %.1, i64 0
	call void @fa_text_append(ptr %.2, ptr @.0)
	%.3 = load ptr, ptr %.argument0
	%.4 = getelementptr inbounds { ptr }, ptr %.3, i64 1
	call void @fa_text_append(ptr %.4, ptr @.0)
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
	%.9 = load ptr, ptr %.first
	%.10 = getelementptr inbounds { ptr }, ptr %.9, i64 %.7
	%.11 = icmp eq i64 %.7, 0
	br i1 %.11, label %.12, label %.13
.12:
	br label %.14
.13:
	call void @fa_print_literal(ptr @.5, i64 2)
	br label %.14
.14:
	call void @"print inside { name: String }"(ptr %.10)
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
	call void @"short fa_release"(ptr %.12)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"first" = alloca { ptr }, align 8
	%"second" = alloca { ptr }, align 8
	%"more" = alloca { ptr, i64, i64 }, align 8
	%".10" = alloca { ptr, i64, i64 }, align 8
	%".14" = alloca i64, align 8
	%".21" = alloca i64, align 8
	%".34" = alloca i64, align 8
	%".41" = alloca i64, align 8
	store ptr @.1, ptr %"first"
	store ptr @.2, ptr %"second"
	%.1 = call ptr @"short fa_allocate_items"(i64 1, i64 8)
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
	%.11 = call ptr @"short fa_allocate_items"(i64 %.9, i64 8)
	store ptr %.11, ptr %".10"
	%.12 = getelementptr inbounds i8, ptr %".10", i64 8
	store i64 %.9, ptr %.12
	%.13 = getelementptr inbounds i8, ptr %".10", i64 16
	store i64 %.9, ptr %.13
	store i64 0, ptr %".14"
	%.15 = load i64, ptr %".14"
	%.16 = load ptr, ptr %".10"
	%.17 = getelementptr inbounds { ptr }, ptr %.16, i64 %.15
	call void @llvm.memcpy.p0.p0.i64(ptr %.17, ptr %"first", i64 8, i1 false)
	%.18 = add i64 %.15, 1
	store i64 %.18, ptr %".14"
	%.19 = getelementptr inbounds i8, ptr %"more", i64 8
	%.20 = load i64, ptr %.19
	store i64 0, ptr %".21"
	br label %.22
.22:
	%.25 = load i64, ptr %".21"
	%.26 = icmp ult i64 %.25, %.20
	br i1 %.26, label %.23, label %.24
.23:
	%.27 = load ptr, ptr %"more"
	%.28 = getelementptr inbounds { ptr }, ptr %.27, i64 %.25
	%.29 = load i64, ptr %".14"
	%.30 = load ptr, ptr %".10"
	%.31 = getelementptr inbounds { ptr }, ptr %.30, i64 %.29
	call void @llvm.memcpy.p0.p0.i64(ptr %.31, ptr %.28, i64 8, i1 false)
	%.32 = add i64 %.29, 1
	store i64 %.32, ptr %".14"
	%.33 = add i64 %.25, 1
	store i64 %.33, ptr %".21"
	br label %.22
.24:
	call void @"fa.mark"(ptr %".10")
	store i64 0, ptr %".34"
	%.35 = load i64, ptr %".34"
	%.36 = load ptr, ptr %".10"
	%.37 = getelementptr inbounds { ptr }, ptr %.36, i64 %.35
	call void @llvm.memcpy.p0.p0.i64(ptr %"first", ptr %.37, i64 8, i1 false)
	%.38 = add i64 %.35, 1
	store i64 %.38, ptr %".34"
	%.39 = getelementptr inbounds i8, ptr %"more", i64 8
	%.40 = load i64, ptr %.39
	store i64 0, ptr %".41"
	br label %.42
.42:
	%.45 = load i64, ptr %".41"
	%.46 = icmp ult i64 %.45, %.40
	br i1 %.46, label %.43, label %.44
.43:
	%.47 = load ptr, ptr %"more"
	%.48 = getelementptr inbounds { ptr }, ptr %.47, i64 %.45
	%.49 = load i64, ptr %".34"
	%.50 = load ptr, ptr %".10"
	%.51 = getelementptr inbounds { ptr }, ptr %.50, i64 %.49
	call void @llvm.memcpy.p0.p0.i64(ptr %.48, ptr %.51, i64 8, i1 false)
	%.52 = add i64 %.49, 1
	store i64 %.52, ptr %".34"
	%.53 = add i64 %.45, 1
	store i64 %.53, ptr %".41"
	br label %.42
.44:
	%.54 = load ptr, ptr %".10"
	call void @"short fa_release"(ptr %.54)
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
