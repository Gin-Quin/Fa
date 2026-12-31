@.0 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"a" }
@.1 = private unnamed_addr constant [1 x i8] c"["
@.2 = private unnamed_addr constant [2 x i8] c", "
@.3 = private unnamed_addr constant [1 x i8] c"("
@.4 = private unnamed_addr constant [1 x i8] c")"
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
declare i64 @fa_hash_pair(i64, i64) nounwind
declare i64 @fa_hash_text(ptr) nounwind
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
declare ptr @fa_text_copy(ptr) nounwind
declare zeroext i1 @fa_text_equal(ptr, ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden void @"copy (String, Int53) to (String, Int53)"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = call ptr @fa_text_copy(ptr %.1)
	store ptr %.2, ptr %.second
	%.3 = getelementptr inbounds i8, ptr %.first, i64 8
	%.4 = getelementptr inbounds i8, ptr %.second, i64 8
	%.5 = load i64, ptr %.3
	store i64 %.5, ptr %.4
	ret void
}

define linkonce_odr hidden zeroext i1 @"same key String and String"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = load ptr, ptr %.second
	%.3 = call zeroext i1 @fa_text_equal(ptr %.1, ptr %.2)
	ret i1 %.3
}

define linkonce_odr hidden void @"release (String, Int53)"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @fa_text_release(ptr %.1)
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	ret void
}

define linkonce_odr hidden zeroext i1 @"put Map<String, Int53>"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.second
	%.2 = call i64 @fa_hash_text(ptr %.1)
	%.3 = call i64 @fa_hash_pair(i64 %.2, i64 0)
	%.4 = call i64 @fa_table_find(ptr %.first, ptr %.second, i64 %.3, ptr @"same key String and String")
	%.5 = icmp slt i64 %.4, 0
	br i1 %.5, label %.6, label %.7
.6:
	%.9 = call ptr @fa_table_push(ptr %.first, i64 %.3, i64 16)
	call void @llvm.memcpy.p0.p0.i64(ptr %.9, ptr %.second, i64 16, i1 false)
	br label %.8
.7:
	%.10 = load ptr, ptr %.first
	%.11 = getelementptr inbounds ptr, ptr %.10, i64 %.4
	%.12 = load ptr, ptr %.11
	call void @"release (String, Int53)"(ptr %.12)
	call void @llvm.memcpy.p0.p0.i64(ptr %.12, ptr %.second, i64 16, i1 false)
	br label %.8
.8:
	ret i1 %.5
}

define linkonce_odr hidden void @"print inside (String, Int53)"(ptr %.first) #0 {
	call void @fa_print_literal(ptr @.3, i64 1)
	%.1 = load ptr, ptr %.first
	call void @fa_print_quoted_text(ptr %.1)
	call void @fa_print_literal(ptr @.2, i64 2)
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	%.3 = load i64, ptr %.2
	call void @fa_print_integer(i64 %.3)
	call void @fa_print_literal(ptr @.4, i64 1)
	ret void
}

define linkonce_odr hidden void @"print Map<String, Int53>"(ptr %.first) #0 {
	%".3" = alloca i64, align 8
	call void @fa_print_literal(ptr @.1, i64 1)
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
	%.12 = icmp eq i64 %.7, 0
	br i1 %.12, label %.13, label %.14
.13:
	br label %.15
.14:
	call void @fa_print_literal(ptr @.2, i64 2)
	br label %.15
.15:
	call void @"print inside (String, Int53)"(ptr %.11)
	%.16 = add i64 %.7, 1
	store i64 %.16, ptr %".3"
	br label %.4
.6:
	call void @fa_print_literal(ptr @.5, i64 1)
	ret void
}

define linkonce_odr hidden void @"release Map<String, Int53>"(ptr %.first) #0 {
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
	call void @"release (String, Int53)"(ptr %.11)
	%.12 = add i64 %.7, 1
	store i64 %.12, ptr %".3"
	br label %.4
.6:
	call void @"short fa_table_release"(ptr %.first)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"entry" = alloca { ptr, i64 }, align 8
	%"scores" = alloca { ptr, i64, i64, ptr }, align 8
	%".2" = alloca { ptr, i64, i64 }, align 8
	%".8" = alloca i64, align 8
	%"position" = alloca i64, align 8
	%".19" = alloca ptr, align 8
	%".25" = alloca i64, align 8
	store ptr @.0, ptr %"entry"
	%.1 = getelementptr inbounds i8, ptr %"entry", i64 8
	store i64 1, ptr %.1
	%.3 = call ptr @"short fa_allocate_items"(i64 1, i64 16)
	store ptr %.3, ptr %".2"
	%.4 = getelementptr inbounds i8, ptr %".2", i64 8
	store i64 1, ptr %.4
	%.5 = getelementptr inbounds i8, ptr %".2", i64 16
	store i64 1, ptr %.5
	%.6 = load ptr, ptr %".2"
	%.7 = getelementptr inbounds { ptr, i64 }, ptr %.6, i64 0
	call void @"copy (String, Int53) to (String, Int53)"(ptr %"entry", ptr %.7)
	call void @llvm.memset.p0.i64(ptr %"scores", i8 0, i64 32, i1 false)
	store i64 0, ptr %".8"
	br label %.9
.9:
	%.12 = load i64, ptr %".8"
	%.13 = icmp ult i64 %.12, 1
	br i1 %.13, label %.10, label %.11
.10:
	%.14 = load ptr, ptr %".2"
	%.15 = getelementptr inbounds { ptr, i64 }, ptr %.14, i64 %.12
	%.16 = call zeroext i1 @"put Map<String, Int53>"(ptr %"scores", ptr %.15)
	%.17 = add i64 %.12, 1
	store i64 %.17, ptr %".8"
	br label %.9
.11:
	%.18 = load ptr, ptr %".2"
	call void @"short fa_release"(ptr %.18)
	store ptr @.0, ptr %".19"
	%.20 = load ptr, ptr %".19"
	%.21 = call i64 @fa_hash_text(ptr %.20)
	%.22 = call i64 @fa_hash_pair(i64 %.21, i64 0)
	%.23 = call i64 @fa_table_find(ptr %"scores", ptr %".19", i64 %.22, ptr @"same key String and String")
	%.24 = load ptr, ptr %".19"
	call void @fa_text_release(ptr %.24)
	store i64 %.23, ptr %"position"
	store i64 2, ptr %".25"
	%.26 = load i64, ptr %"position"
	%.27 = load ptr, ptr %"scores"
	%.28 = getelementptr inbounds ptr, ptr %.27, i64 %.26
	%.29 = load ptr, ptr %.28
	%.30 = getelementptr inbounds i8, ptr %.29, i64 8
	call void @llvm.memcpy.p0.p0.i64(ptr %.30, ptr %".25", i64 8, i1 false)
	call void @"print Map<String, Int53>"(ptr %"scores")
	call void @fa_write_line(i1 zeroext false)
	call void @"release Map<String, Int53>"(ptr %"scores")
	call void @"release (String, Int53)"(ptr %"entry")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
