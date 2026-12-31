declare ptr @fa_environment_create(i64, ptr) nounwind
declare void @fa_environment_release(ptr) nounwind
define linkonce_odr hidden void @"short fa_environment_release"(ptr %0) alwaysinline nounwind {
	%skips = icmp eq ptr %0, null
	br i1 %skips, label %end, label %call
end:
	ret void
call:
	call void @fa_environment_release(ptr %0)
	ret void
}
declare void @fa_print_integer(i64) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define hidden void @"fa.add"(ptr %.argument0, i64 %.argument1, i64 %.argument2) #0 {
	%"step" = alloca i64, align 8
	%"value" = alloca i64, align 8
	%".1" = alloca i64, align 8
	%".5" = alloca i64, align 8
	store i64 %.argument1, ptr %"step"
	store i64 %.argument2, ptr %"value"
	%.2 = load i64, ptr %.argument0
	%.3 = load i64, ptr %"step"
	%.4 = add i64 %.2, %.3
	store i64 %.4, ptr %".1"
	call void @llvm.memcpy.p0.p0.i64(ptr %.argument0, ptr %".1", i64 8, i1 false)
	%.6 = load i64, ptr %.argument0
	%.7 = load i64, ptr %"value"
	%.8 = add i64 %.6, %.7
	store i64 %.8, ptr %".5"
	call void @llvm.memcpy.p0.p0.i64(ptr %.argument0, ptr %".5", i64 8, i1 false)
	ret void
}

define linkonce_odr hidden ptr @"closure 0 of (place of Int53, place of Int53)"(ptr %.environment, ptr %.result, ptr %.error, i64 %.argument0) #0 {
	%.1 = getelementptr inbounds i8, ptr %.environment, i64 16
	%.2 = load ptr, ptr %.1
	%.3 = getelementptr inbounds i8, ptr %.environment, i64 24
	%.4 = load ptr, ptr %.3
	%.5 = load i64, ptr %.4
	call void @"fa.add"(ptr %.2, i64 %.5, i64 %.argument0)
	ret ptr null
}

define linkonce_odr hidden void @"release Function<(Int53): Void>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	%.3 = load ptr, ptr %.2
	call void @"short fa_environment_release"(ptr %.3)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"total" = alloca i64, align 8
	%"step" = alloca i64, align 8
	%"increase" = alloca { ptr, ptr }, align 8
	%".5" = alloca i64, align 8
	store i64 1, ptr %"total"
	store i64 2, ptr %"step"
	%.1 = call ptr @fa_environment_create(i64 16, ptr null)
	%.2 = getelementptr inbounds i8, ptr %.1, i64 16
	store ptr %"total", ptr %.2
	%.3 = getelementptr inbounds i8, ptr %.1, i64 24
	store ptr %"step", ptr %.3
	store ptr @"closure 0 of (place of Int53, place of Int53)", ptr %"increase"
	%.4 = getelementptr inbounds i8, ptr %"increase", i64 8
	store ptr %.1, ptr %.4
	store i64 3, ptr %".5"
	call void @llvm.memcpy.p0.p0.i64(ptr %"step", ptr %".5", i64 8, i1 false)
	%.6 = load ptr, ptr %"increase"
	%.7 = getelementptr inbounds i8, ptr %"increase", i64 8
	%.8 = load ptr, ptr %.7
	%.9 = call ptr %.6(ptr %.8, ptr null, ptr null, i64 1)
	%.10 = load i64, ptr %"total"
	call void @fa_print_integer(i64 %.10)
	call void @fa_write_line(i1 zeroext false)
	call void @"release Function<(Int53): Void>"(ptr %"increase")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
