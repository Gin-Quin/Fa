@.0 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"a" }
@.1 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"b" }
@.2 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"c" }
@.3 = private unnamed_addr constant [1 x i8] c" "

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
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden void @"copy Array<String> to Array<String>"(ptr %.first, ptr %.second) #0 {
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
	%.15 = getelementptr inbounds ptr, ptr %.14, i64 %.12
	%.16 = load ptr, ptr %.second
	%.17 = getelementptr inbounds ptr, ptr %.16, i64 %.12
	%.18 = load ptr, ptr %.15
	%.19 = call ptr @fa_text_copy(ptr %.18)
	store ptr %.19, ptr %.17
	%.20 = add i64 %.12, 1
	store i64 %.20, ptr %".8"
	br label %.9
.11:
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
	%"copy" = alloca { ptr, i64, i64 }, align 8
	%"index" = alloca i64, align 8
	%".8" = alloca ptr, align 8
	%.1 = call ptr @"short fa_allocate_items"(i64 2, i64 8)
	store ptr %.1, ptr %"items"
	%.2 = getelementptr inbounds i8, ptr %"items", i64 8
	store i64 2, ptr %.2
	%.3 = getelementptr inbounds i8, ptr %"items", i64 16
	store i64 2, ptr %.3
	%.4 = load ptr, ptr %"items"
	%.5 = getelementptr inbounds ptr, ptr %.4, i64 0
	store ptr @.0, ptr %.5
	%.6 = load ptr, ptr %"items"
	%.7 = getelementptr inbounds ptr, ptr %.6, i64 1
	store ptr @.1, ptr %.7
	call void @"copy Array<String> to Array<String>"(ptr %"items", ptr %"copy")
	store i64 0, ptr %"index"
	store ptr @.2, ptr %".8"
	%.9 = load i64, ptr %"index"
	%.10 = load ptr, ptr %"copy"
	%.11 = getelementptr inbounds ptr, ptr %.10, i64 %.9
	%.12 = load ptr, ptr %.11
	call void @fa_text_release(ptr %.12)
	call void @llvm.memcpy.p0.p0.i64(ptr %.11, ptr %".8", i64 8, i1 false)
	call void @"fa.show"(ptr %"copy")
	call void @"release Array<String>"(ptr %"copy")
	call void @"release Array<String>"(ptr %"items")
	ret void
}

define hidden void @"fa.show"(ptr %.argument0) #0 {
	%.1 = load ptr, ptr %.argument0
	%.2 = getelementptr inbounds ptr, ptr %.1, i64 0
	%.3 = load ptr, ptr %.2
	call void @fa_print_text(ptr %.3)
	call void @fa_print_literal(ptr @.3, i64 1)
	%.4 = load ptr, ptr %.argument0
	%.5 = getelementptr inbounds ptr, ptr %.4, i64 1
	%.6 = load ptr, ptr %.5
	call void @fa_print_text(ptr %.6)
	call void @fa_write_line(i1 zeroext false)
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
