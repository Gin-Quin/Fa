@.0 = private unnamed_addr constant { i64, i64, i64, [0 x i8] } { i64 -1, i64 0, i64 0, [0 x i8] c"" }
@.1 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"none" }
@.2 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"!" }
@.3 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"-" }
@.4 = private unnamed_addr constant [1 x i8] c" "
@.5 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"b" }
@.6 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"a" }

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
declare void @fa_text_append(ptr, ptr) nounwind
declare ptr @fa_text_concatenate(ptr, ptr) nounwind
declare ptr @fa_text_copy(ptr) nounwind
declare zeroext i1 @fa_text_equal(ptr, ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define hidden ptr @"fa.name"(ptr %.argument0) #0 {
	%"first" = alloca ptr, align 8
	%"empty" = alloca i1, align 1
	store ptr %.argument0, ptr %"first"
	%.1 = load ptr, ptr %"first"
	%.2 = load ptr, ptr %.1
	%.3 = call zeroext i1 @fa_text_equal(ptr %.2, ptr @.0)
	store i1 %.3, ptr %"empty"
	%.4 = load i1, ptr %"empty"
	br i1 %.4, label %.5, label %.6
.5:
	ret ptr @.1
.6:
	br label %.7
.7:
	%.8 = load ptr, ptr %"first"
	%.9 = load ptr, ptr %.8
	%.10 = call ptr @fa_text_copy(ptr %.9)
	ret ptr %.10
}

define linkonce_odr hidden void @"release { text: String }"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @fa_text_release(ptr %.1)
	ret void
}

define hidden ptr @"fa.choose"(ptr %.argument0, i1 %.argument1) #0 {
	%"text" = alloca ptr, align 8
	%"lengthens" = alloca i1, align 1
	%"own" = alloca ptr, align 8
	%"chosen" = alloca ptr, align 8
	%"other" = alloca { ptr }, align 8
	store ptr %.argument0, ptr %"text"
	store i1 %.argument1, ptr %"lengthens"
	%.1 = load ptr, ptr %"text"
	%.2 = call ptr @fa_text_concatenate(ptr %.1, ptr @.2)
	store ptr %.2, ptr %"own"
	%.3 = load i1, ptr %"lengthens"
	br i1 %.3, label %.4, label %.5
.4:
	%.7 = load ptr, ptr %"own"
	store ptr %.7, ptr %"chosen"
	br label %.6
.5:
	%.8 = load ptr, ptr %"own"
	store ptr %.8, ptr %"other"
	%.9 = load ptr, ptr %"other"
	%.10 = call ptr @fa_text_copy(ptr %.9)
	store ptr %.10, ptr %"chosen"
	call void @"release { text: String }"(ptr %"other")
	br label %.6
.6:
	%.11 = load ptr, ptr %"chosen"
	ret ptr %.11
}

define hidden void @"fa.repeat"(ptr %.result, ptr %.argument0) #0 {
	%"text" = alloca ptr, align 8
	%"items" = alloca { ptr, i64, i64 }, align 8
	%"own" = alloca ptr, align 8
	%"item" = alloca ptr, align 8
	%"size" = alloca i64, align 8
	%"more" = alloca i1, align 1
	%".19" = alloca ptr, align 8
	%"longer" = alloca ptr, align 8
	%".35" = alloca ptr, align 8
	store ptr %.argument0, ptr %"text"
	%.1 = call ptr @"short fa_allocate_items"(i64 0, i64 8)
	store ptr %.1, ptr %"items"
	%.2 = getelementptr inbounds i8, ptr %"items", i64 8
	store i64 0, ptr %.2
	%.3 = getelementptr inbounds i8, ptr %"items", i64 16
	store i64 0, ptr %.3
	%.4 = load ptr, ptr %"text"
	%.5 = call ptr @fa_text_concatenate(ptr %.4, ptr @.0)
	store ptr %.5, ptr %"own"
	br label %.6
.6:
	%.8 = load ptr, ptr %"own"
	%.9 = call ptr @fa_text_copy(ptr %.8)
	store ptr %.9, ptr %"item"
	%.10 = getelementptr inbounds i8, ptr %"items", i64 8
	%.11 = load i64, ptr %.10
	store i64 %.11, ptr %"size"
	%.12 = load i64, ptr %"size"
	%.13 = zext i8 1 to i64
	%.14 = icmp slt i64 %.12, %.13
	store i1 %.14, ptr %"more"
	%.15 = load i1, ptr %"more"
	br i1 %.15, label %.16, label %.17
.16:
	%.20 = load ptr, ptr %"item"
	store ptr %.20, ptr %".19"
	%.21 = getelementptr inbounds i8, ptr %"items", i64 8
	%.22 = load i64, ptr %.21
	%.25 = getelementptr inbounds i8, ptr %"items", i64 16
	%.26 = load i64, ptr %.25
	%.27 = icmp ne i64 %.22, %.26
	br i1 %.27, label %.28, label %.23
.28:
	%.29 = add i64 %.22, 1
	%.30 = getelementptr inbounds i8, ptr %"items", i64 8
	store i64 %.29, ptr %.30
	br label %.24
.23:
	%.31 = call ptr @"short fa_array_open"(ptr %"items", i64 %.22, i64 8, i64 4)
	br label %.24
.24:
	%.32 = load ptr, ptr %"items"
	%.33 = getelementptr inbounds ptr, ptr %.32, i64 %.22
	call void @llvm.memcpy.p0.p0.i64(ptr %.33, ptr %".19", i64 8, i1 false)
	br label %.6
.17:
	br label %.18
.18:
	call void @fa_text_append(ptr %"item", ptr @.3)
	%.34 = load ptr, ptr %"item"
	store ptr %.34, ptr %"longer"
	%.36 = load ptr, ptr %"longer"
	store ptr %.36, ptr %".35"
	%.37 = getelementptr inbounds i8, ptr %"items", i64 8
	%.38 = load i64, ptr %.37
	%.41 = getelementptr inbounds i8, ptr %"items", i64 16
	%.42 = load i64, ptr %.41
	%.43 = icmp ne i64 %.38, %.42
	br i1 %.43, label %.44, label %.39
.44:
	%.45 = add i64 %.38, 1
	%.46 = getelementptr inbounds i8, ptr %"items", i64 8
	store i64 %.45, ptr %.46
	br label %.40
.39:
	%.47 = call ptr @"short fa_array_open"(ptr %"items", i64 %.38, i64 8, i64 4)
	br label %.40
.40:
	%.48 = load ptr, ptr %"items"
	%.49 = getelementptr inbounds ptr, ptr %.48, i64 %.38
	call void @llvm.memcpy.p0.p0.i64(ptr %.49, ptr %".35", i64 8, i1 false)
	call void @llvm.memcpy.p0.p0.i64(ptr %.result, ptr %"items", i64 24, i1 false)
	%.50 = load ptr, ptr %"own"
	call void @fa_text_release(ptr %.50)
	ret void
.7:
	%.51 = load ptr, ptr %"own"
	call void @fa_text_release(ptr %.51)
	unreachable
}

define hidden ptr @"fa.refuse"(ptr %.result, ptr %.error, ptr %.argument0) #0 {
	%"text" = alloca ptr, align 8
	store ptr %.argument0, ptr %"text"
	%.1 = load ptr, ptr %"text"
	%.2 = call ptr @fa_text_copy(ptr %.1)
	store ptr %.2, ptr %.error
	ret ptr %.error
}

define hidden void @"fa.keep"(ptr %.argument0) #0 {
	%"text" = alloca ptr, align 8
	%"own" = alloca ptr, align 8
	%"error" = alloca ptr, align 8
	%"given" = alloca { ptr }, align 8
	store ptr %.argument0, ptr %"text"
	%.1 = load ptr, ptr %"text"
	%.2 = call ptr @fa_text_concatenate(ptr %.1, ptr @.0)
	store ptr %.2, ptr %"own"
	%.5 = load ptr, ptr %"own"
	%.6 = call ptr @fa_text_copy(ptr %.5)
	store ptr %.6, ptr %"given"
	%.7 = load ptr, ptr %"given"
	%.8 = call ptr @"fa.refuse"(ptr null, ptr %"error", ptr %.7)
	%.11 = icmp eq ptr %.8, null
	br i1 %.11, label %.9, label %.10
.10:
	call void @"release { text: String }"(ptr %"given")
	br label %.3
.9:
	call void @"release { text: String }"(ptr %"given")
	br label %.4
.3:
	%.12 = load ptr, ptr %"own"
	call void @fa_print_text(ptr %.12)
	call void @fa_print_literal(ptr @.4, i64 1)
	%.13 = load ptr, ptr %"error"
	call void @fa_print_text(ptr %.13)
	call void @fa_write_line(i1 zeroext false)
	%.14 = load ptr, ptr %"error"
	call void @fa_text_release(ptr %.14)
	br label %.4
.4:
	%.15 = load ptr, ptr %"own"
	call void @fa_text_release(ptr %.15)
	ret void
}

define linkonce_odr hidden void @"copy { text: String } to { text: String }"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = call ptr @fa_text_copy(ptr %.1)
	store ptr %.2, ptr %.second
	ret void
}

define hidden void @"fa.refer"(ptr %.argument0) #0 {
	%"text" = alloca ptr, align 8
	%"own" = alloca { ptr }, align 8
	%"part" = alloca ptr, align 8
	%"other" = alloca { ptr }, align 8
	%".3" = alloca ptr, align 8
	store ptr %.argument0, ptr %"text"
	%.1 = load ptr, ptr %"text"
	%.2 = call ptr @fa_text_copy(ptr %.1)
	store ptr %.2, ptr %"own"
	store ptr %"own", ptr %"part"
	call void @"copy { text: String } to { text: String }"(ptr %"own", ptr %"other")
	store ptr @.5, ptr %".3"
	%.4 = load ptr, ptr %"other"
	call void @fa_text_release(ptr %.4)
	call void @llvm.memcpy.p0.p0.i64(ptr %"other", ptr %".3", i64 8, i1 false)
	%.5 = load ptr, ptr %"part"
	%.6 = load ptr, ptr %.5
	call void @fa_print_text(ptr %.6)
	call void @fa_write_line(i1 zeroext false)
	call void @"release { text: String }"(ptr %"other")
	call void @"release { text: String }"(ptr %"own")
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

define linkonce_odr hidden void @"release { first: String, count: Int53 }"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @fa_text_release(ptr %.1)
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	ret void
}

define hidden void @"fa.main"() #0 {
	%"text" = alloca ptr, align 8
	%"pair" = alloca { ptr, i64 }, align 8
	%"first" = alloca ptr, align 8
	%"longer" = alloca ptr, align 8
	%"other" = alloca ptr, align 8
	%"items" = alloca { ptr, i64, i64 }, align 8
	%.1 = call ptr @fa_text_concatenate(ptr @.6, ptr @.5)
	store ptr %.1, ptr %"text"
	%.2 = load ptr, ptr %"text"
	%.3 = call ptr @fa_text_copy(ptr %.2)
	store ptr %.3, ptr %"pair"
	%.4 = getelementptr inbounds i8, ptr %"pair", i64 8
	store i64 1, ptr %.4
	%.5 = call ptr @"fa.name"(ptr %"pair")
	store ptr %.5, ptr %"first"
	%.6 = load ptr, ptr %"first"
	call void @fa_print_text(ptr %.6)
	call void @fa_write_line(i1 zeroext false)
	%.7 = load ptr, ptr %"text"
	%.8 = call ptr @"fa.choose"(ptr %.7, i1 true)
	store ptr %.8, ptr %"longer"
	%.9 = load ptr, ptr %"text"
	%.10 = call ptr @"fa.choose"(ptr %.9, i1 false)
	store ptr %.10, ptr %"other"
	%.11 = load ptr, ptr %"longer"
	call void @fa_print_text(ptr %.11)
	call void @fa_print_literal(ptr @.4, i64 1)
	%.12 = load ptr, ptr %"other"
	call void @fa_print_text(ptr %.12)
	call void @fa_write_line(i1 zeroext false)
	%.13 = load ptr, ptr %"text"
	call void @"fa.repeat"(ptr %"items", ptr %.13)
	%.14 = load ptr, ptr %"items"
	%.15 = getelementptr inbounds ptr, ptr %.14, i64 0
	%.16 = load ptr, ptr %.15
	call void @fa_print_text(ptr %.16)
	call void @fa_print_literal(ptr @.4, i64 1)
	%.17 = load ptr, ptr %"items"
	%.18 = getelementptr inbounds ptr, ptr %.17, i64 1
	%.19 = load ptr, ptr %.18
	call void @fa_print_text(ptr %.19)
	call void @fa_write_line(i1 zeroext false)
	%.20 = load ptr, ptr %"text"
	call void @"fa.keep"(ptr %.20)
	%.21 = load ptr, ptr %"text"
	call void @"fa.refer"(ptr %.21)
	call void @"release Array<String>"(ptr %"items")
	%.22 = load ptr, ptr %"other"
	call void @fa_text_release(ptr %.22)
	%.23 = load ptr, ptr %"longer"
	call void @fa_text_release(ptr %.23)
	%.24 = load ptr, ptr %"first"
	call void @fa_text_release(ptr %.24)
	call void @"release { first: String, count: Int53 }"(ptr %"pair")
	%.25 = load ptr, ptr %"text"
	call void @fa_text_release(ptr %.25)
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
