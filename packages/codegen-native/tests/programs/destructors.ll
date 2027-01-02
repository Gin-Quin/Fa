@.0 = private unnamed_addr constant { i64, i64, i64, [3 x i8] } { i64 -1, i64 3, i64 3, [3 x i8] c"end" }
@.1 = private unnamed_addr constant [1 x i8] c" "
@.2 = private unnamed_addr constant [13 x i8] c"{ id: Int53 }"
@.3 = private unnamed_addr constant { ptr, i64 } { ptr @.2, i64 13 }

declare void @fa_add_hole(ptr, ptr) nounwind
declare zeroext i1 @fa_is_hole(ptr, ptr) nounwind
declare void @fa_print_integer(i64) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_text(ptr) nounwind
declare void @fa_remove_holes(i64) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define hidden void @"fa.end"(ptr %.argument0) #0 {
	call void @fa_print_text(ptr @.0)
	call void @fa_print_literal(ptr @.1, i64 1)
	%.1 = load i64, ptr %.argument0
	call void @fa_print_integer(i64 %.1)
	call void @fa_write_line(i1 zeroext false)
	ret void
}

define linkonce_odr hidden void @"destroy end"(ptr %.first) #0 {
	call void @"fa.end"(ptr %.first)
	ret void
}

define hidden void @"fa.endPair"(ptr %.argument0) #0 {
	%.1 = getelementptr inbounds i8, ptr %.argument0, i64 8
	%.2 = call zeroext i1 @fa_is_hole(ptr %.1, ptr @.3)
	br i1 %.2, label %.3, label %.4
.3:
	br label %.5
.4:
	call void @"destroy end"(ptr %.1)
	br label %.5
.5:
	%.6 = call zeroext i1 @fa_is_hole(ptr %.argument0, ptr @.3)
	br i1 %.6, label %.7, label %.8
.7:
	br label %.9
.8:
	call void @"destroy end"(ptr %.argument0)
	br label %.9
.9:
	ret void
}

define linkonce_odr hidden void @"destroy endPair"(ptr %.first) #0 {
	call void @"fa.endPair"(ptr %.first)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"pair is live" = alloca i1, align 1
	%"taken is live" = alloca i1, align 1
	%"hole 0" = alloca ptr, align 8
	%"first" = alloca { i64 }, align 8
	%"second" = alloca { i64 }, align 8
	%"pair" = alloca { { i64 }, { i64 } }, align 8
	%"taken" = alloca { i64 }, align 8
	store i64 1, ptr %"first"
	store i64 2, ptr %"second"
	call void @llvm.memcpy.p0.p0.i64(ptr %"pair", ptr %"first", i64 8, i1 false)
	%.1 = getelementptr inbounds i8, ptr %"pair", i64 8
	call void @llvm.memcpy.p0.p0.i64(ptr %.1, ptr %"second", i64 8, i1 false)
	store i1 true, ptr %"pair is live"
	store ptr null, ptr %"hole 0"
	%.2 = getelementptr inbounds i8, ptr %"pair", i64 8
	call void @llvm.memcpy.p0.p0.i64(ptr %"taken", ptr %.2, i64 8, i1 false)
	%.3 = getelementptr inbounds i8, ptr %"pair", i64 8
	store ptr %.3, ptr %"hole 0"
	store i1 true, ptr %"taken is live"
	%.4 = load i1, ptr %"taken is live"
	br i1 %.4, label %.5, label %.6
.5:
	store i1 false, ptr %"taken is live"
	call void @"destroy end"(ptr %"taken")
	br label %.7
.6:
	br label %.7
.7:
	%.8 = load i1, ptr %"pair is live"
	br i1 %.8, label %.9, label %.10
.9:
	store i1 false, ptr %"pair is live"
	%.12 = load ptr, ptr %"hole 0"
	call void @fa_add_hole(ptr %.12, ptr @.3)
	call void @"destroy endPair"(ptr %"pair")
	call void @fa_remove_holes(i64 1)
	br label %.11
.10:
	br label %.11
.11:
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
