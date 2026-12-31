@.0 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"a" }
@.1 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"b" }

declare ptr @fa_environment_copy(ptr) nounwind
define linkonce_odr hidden ptr @"short fa_environment_copy"(ptr %0) alwaysinline nounwind {
	%skips = icmp eq ptr %0, null
	br i1 %skips, label %end, label %call
end:
	ret ptr %0
call:
	%result = call ptr @fa_environment_copy(ptr %0)
	ret ptr %result
}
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
declare ptr @fa_text_concatenate(ptr, ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define hidden i64 @"fa.lengthen"(ptr %.argument0, i64 %.argument1, i64 %.argument2) #0 {
	%"text" = alloca ptr, align 8
	%"first" = alloca i64, align 8
	%"second" = alloca i64, align 8
	%"start" = alloca i64, align 8
	%"middle" = alloca i64, align 8
	%"result" = alloca i64, align 8
	store ptr %.argument0, ptr %"text"
	store i64 %.argument1, ptr %"first"
	store i64 %.argument2, ptr %"second"
	%.1 = load ptr, ptr %"text"
	%.2 = getelementptr inbounds i8, ptr %.1, i64 16
	%.3 = load i64, ptr %.2
	store i64 %.3, ptr %"start"
	%.4 = load i64, ptr %"start"
	%.5 = load i64, ptr %"first"
	%.6 = add i64 %.4, %.5
	store i64 %.6, ptr %"middle"
	%.7 = load i64, ptr %"middle"
	%.8 = load i64, ptr %"second"
	%.9 = add i64 %.7, %.8
	store i64 %.9, ptr %"result"
	%.10 = load i64, ptr %"result"
	ret i64 %.10
}

define hidden ptr @"fa.apply"(ptr %.result, ptr %.error, ptr %.argument0, i64 %.argument1) #0 {
	%"value" = alloca i64, align 8
	%"result" = alloca i64, align 8
	store i64 %.argument1, ptr %"value"
	%.1 = load ptr, ptr %.argument0
	%.2 = getelementptr inbounds i8, ptr %.argument0, i64 8
	%.3 = load ptr, ptr %.2
	%.4 = load i64, ptr %"value"
	%.5 = call ptr %.1(ptr %.3, ptr %"result", ptr null, i64 %.4)
	%.8 = icmp eq ptr %.5, null
	br i1 %.8, label %.6, label %.7
.7:
	ret ptr %.5
.6:
	%.9 = load i64, ptr %"result"
	store i64 %.9, ptr %.result
	ret ptr null
}

define linkonce_odr hidden void @"release { text: String, first: Int53 }"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @fa_text_release(ptr %.1)
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	ret void
}

define linkonce_odr hidden ptr @"closure 0 of (value, value)"(ptr %.environment, ptr %.result, ptr %.error, i64 %.argument0) #0 {
	%.1 = getelementptr inbounds i8, ptr %.environment, i64 16
	%.2 = load ptr, ptr %.1
	%.3 = getelementptr inbounds i8, ptr %.environment, i64 24
	%.4 = load i64, ptr %.3
	%.5 = call i64 @"fa.lengthen"(ptr %.2, i64 %.4, i64 %.argument0)
	store i64 %.5, ptr %.result
	ret ptr null
}

define linkonce_odr hidden void @"copy Function<(Int53): Int53> to Function<(Int53): Int53>"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	%.3 = load ptr, ptr %.2
	%.4 = call ptr @"short fa_environment_copy"(ptr %.3)
	store ptr %.1, ptr %.second
	%.5 = getelementptr inbounds i8, ptr %.second, i64 8
	store ptr %.4, ptr %.5
	ret void
}

define linkonce_odr hidden void @"release Function<(Int53): Int53>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	%.3 = load ptr, ptr %.2
	call void @"short fa_environment_release"(ptr %.3)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"text" = alloca ptr, align 8
	%"step" = alloca { ptr, ptr }, align 8
	%"other" = alloca { ptr, ptr }, align 8
	%"result" = alloca i64, align 8
	%.1 = call ptr @fa_text_concatenate(ptr @.0, ptr @.1)
	store ptr %.1, ptr %"text"
	%.2 = call ptr @fa_environment_create(i64 16, ptr @"release { text: String, first: Int53 }")
	%.3 = getelementptr inbounds i8, ptr %.2, i64 24
	store i64 3, ptr %.3
	%.4 = getelementptr inbounds i8, ptr %.2, i64 16
	%.5 = load ptr, ptr %"text"
	call void @llvm.memset.p0.i64(ptr %"text", i8 0, i64 8, i1 false)
	store ptr %.5, ptr %.4
	store ptr @"closure 0 of (value, value)", ptr %"step"
	%.6 = getelementptr inbounds i8, ptr %"step", i64 8
	store ptr %.2, ptr %.6
	call void @"copy Function<(Int53): Int53> to Function<(Int53): Int53>"(ptr %"step", ptr %"other")
	%.7 = call ptr @"fa.apply"(ptr %"result", ptr null, ptr %"other", i64 7)
	%.8 = load i64, ptr %"result"
	call void @fa_print_integer(i64 %.8)
	call void @fa_write_line(i1 zeroext false)
	call void @"release Function<(Int53): Int53>"(ptr %"other")
	call void @"release Function<(Int53): Int53>"(ptr %"step")
	%.9 = load ptr, ptr %"text"
	call void @fa_text_release(ptr %.9)
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
