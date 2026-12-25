@.0 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"a" }
@.1 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"b" }

declare void @fa_print_text(ptr) nounwind
declare ptr @fa_text_concatenate(ptr, ptr) nounwind
declare ptr @fa_text_copy(ptr) nounwind
declare zeroext i1 @fa_text_equal(ptr, ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define internal void @"fa.main"() #0 {
	%"text" = alloca ptr, align 8
	%"kept" = alloca ptr, align 8
	%"longer" = alloca ptr, align 8
	%"%0" = alloca i1, align 1
	%".13" = alloca ptr, align 8
	store ptr @.0, ptr %"text"
	%.1 = load ptr, ptr %"text"
	%.2 = call ptr @fa_text_copy(ptr %.1)
	store ptr %.2, ptr %"kept"
	br label %.3
.3:
	%.5 = load ptr, ptr %"text"
	%.6 = call ptr @fa_text_concatenate(ptr %.5, ptr @.1)
	store ptr %.6, ptr %"longer"
	%.7 = load ptr, ptr %"kept"
	%.8 = call zeroext i1 @fa_text_equal(ptr %.7, ptr @.0)
	store i1 %.8, ptr %"%0"
	%.9 = load i1, ptr %"%0"
	br i1 %.9, label %.10, label %.11
.10:
	%.14 = load ptr, ptr %"longer"
	call void @llvm.memset.p0.i64(ptr %"longer", i8 0, i64 8, i1 false)
	store ptr %.14, ptr %".13"
	%.15 = load ptr, ptr %"kept"
	call void @fa_text_release(ptr %.15)
	call void @llvm.memcpy.p0.p0.i64(ptr %"kept", ptr %".13", i64 8, i1 false)
	%.16 = load ptr, ptr %"longer"
	call void @fa_text_release(ptr %.16)
	br label %.3
.11:
	br label %.12
.12:
	%.17 = load ptr, ptr %"longer"
	call void @fa_text_release(ptr %.17)
	br label %.4
.4:
	%.18 = load ptr, ptr %"kept"
	call void @"fa.show"(ptr %.18)
	%.19 = load ptr, ptr %"kept"
	call void @fa_text_release(ptr %.19)
	%.20 = load ptr, ptr %"text"
	call void @fa_text_release(ptr %.20)
	ret void
}

define internal void @"fa.show"(ptr %.argument0) #0 {
	%"text" = alloca ptr, align 8
	store ptr %.argument0, ptr %"text"
	%.1 = load ptr, ptr %"text"
	call void @fa_print_text(ptr %.1)
	call void @fa_write_line(i1 zeroext false)
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
