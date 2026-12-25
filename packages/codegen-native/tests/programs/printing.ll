@.0 = private unnamed_addr constant { i64, i64, i64, [3 x i8] } { i64 -1, i64 3, i64 3, [3 x i8] c"Ada" }
@.1 = private unnamed_addr constant [1 x i8] c" "
@.2 = private unnamed_addr constant [9 x i8] c"{ name = "
@.3 = private unnamed_addr constant [10 x i8] c", point = "
@.4 = private unnamed_addr constant [1 x i8] c"("
@.5 = private unnamed_addr constant [2 x i8] c", "
@.6 = private unnamed_addr constant [4 x i8] c"none"
@.7 = private unnamed_addr constant [1 x i8] c")"
@.8 = private unnamed_addr constant [2 x i8] c" }"
@.9 = private unnamed_addr constant [11 x i8] c"Named.Label"

declare void @fa_print_integer(i64) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_quoted_text(ptr) nounwind
declare void @fa_print_text(ptr) nounwind
declare ptr @fa_text_copy(ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden void @"print inside None"(ptr %.first) #0 {
	call void @fa_print_literal(ptr @.6, i64 4)
	ret void
}

define linkonce_odr hidden void @"print inside (Int8, None)"(ptr %.first) #0 {
	call void @fa_print_literal(ptr @.4, i64 1)
	%.1 = load i8, ptr %.first
	%.2 = sext i8 %.1 to i64
	call void @fa_print_integer(i64 %.2)
	call void @fa_print_literal(ptr @.5, i64 2)
	%.3 = getelementptr inbounds i8, ptr %.first, i64 1
	call void @"print inside None"(ptr %.3)
	call void @fa_print_literal(ptr @.7, i64 1)
	ret void
}

define linkonce_odr hidden void @"print { name: String, point: (Int8, None) }"(ptr %.first) #0 {
	call void @fa_print_literal(ptr @.2, i64 9)
	%.1 = load ptr, ptr %.first
	call void @fa_print_quoted_text(ptr %.1)
	call void @fa_print_literal(ptr @.3, i64 10)
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	call void @"print inside (Int8, None)"(ptr %.2)
	call void @fa_print_literal(ptr @.8, i64 2)
	ret void
}

define linkonce_odr hidden void @"print Named.Label(String)"(ptr %.first) #0 {
	call void @fa_print_literal(ptr @.9, i64 11)
	call void @fa_print_literal(ptr @.4, i64 1)
	%.1 = load ptr, ptr %.first
	call void @fa_print_quoted_text(ptr %.1)
	call void @fa_print_literal(ptr @.7, i64 1)
	ret void
}

define linkonce_odr hidden void @"release Named.Label(String)"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @fa_text_release(ptr %.1)
	ret void
}

define linkonce_odr hidden void @"release { name: String, point: (Int8, None) }"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @fa_text_release(ptr %.1)
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	ret void
}

define hidden void @"fa.main"() #0 {
	%"name" = alloca ptr, align 8
	%"point" = alloca { i8, {  } }, align 1
	%"record" = alloca { ptr, { i8, {  } } }, align 8
	%"label" = alloca { ptr }, align 8
	store ptr @.0, ptr %"name"
	store i8 1, ptr %"point"
	%.1 = getelementptr inbounds i8, ptr %"point", i64 1
	%.2 = load ptr, ptr %"name"
	%.3 = call ptr @fa_text_copy(ptr %.2)
	store ptr %.3, ptr %"record"
	%.4 = getelementptr inbounds i8, ptr %"record", i64 8
	call void @llvm.memcpy.p0.p0.i64(ptr %.4, ptr %"point", i64 1, i1 false)
	%.5 = load ptr, ptr %"name"
	call void @fa_print_text(ptr %.5)
	call void @fa_print_literal(ptr @.1, i64 1)
	call void @"print { name: String, point: (Int8, None) }"(ptr %"record")
	call void @fa_write_line(i1 zeroext false)
	%.6 = load ptr, ptr %"name"
	%.7 = call ptr @fa_text_copy(ptr %.6)
	store ptr %.7, ptr %"label"
	call void @"print Named.Label(String)"(ptr %"label")
	call void @fa_write_line(i1 zeroext false)
	call void @"release Named.Label(String)"(ptr %"label")
	call void @"release { name: String, point: (Int8, None) }"(ptr %"record")
	%.8 = load ptr, ptr %"name"
	call void @fa_text_release(ptr %.8)
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
