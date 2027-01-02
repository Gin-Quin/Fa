@.0 = private unnamed_addr constant { i64, i64, i64, [5 x i8] } { i64 -1, i64 5, i64 5, [5 x i8] c"never" }
@.1 = private unnamed_addr constant [1 x i8] c" "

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
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_text(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define hidden ptr @"fa.fail"(ptr %.result, ptr %.error) #0 {
	store i64 7, ptr %.error
	ret ptr %.error
}

define hidden ptr @"fa.invoke"(ptr %.result, ptr %.error, ptr %.argument0, ptr %.argument1) #0 {
	%"error" = alloca i64, align 8
	%.3 = load ptr, ptr %.argument1
	%.4 = getelementptr inbounds i8, ptr %.argument1, i64 8
	%.5 = load ptr, ptr %.4
	%.6 = call ptr %.3(ptr %.5, ptr null, ptr null)
	%.9 = icmp eq ptr %.6, null
	br i1 %.9, label %.7, label %.8
.8:
	ret ptr %.6
.7:
	%.10 = load ptr, ptr %.argument0
	%.11 = getelementptr inbounds i8, ptr %.argument0, i64 8
	%.12 = load ptr, ptr %.11
	%.13 = call ptr %.10(ptr %.12, ptr null, ptr %"error")
	%.16 = icmp eq ptr %.13, null
	br i1 %.16, label %.14, label %.15
.15:
	%.17 = icmp eq ptr %.13, %"error"
	br i1 %.17, label %.18, label %.19
.18:
	br label %.1
.19:
	ret ptr %.13
.20:
	br label %.14
.14:
	br label %.2
.1:
	call void @fa_print_text(ptr @.0)
	call void @fa_print_literal(ptr @.1, i64 1)
	%.21 = load i64, ptr %"error"
	call void @fa_print_integer(i64 %.21)
	call void @fa_write_line(i1 zeroext false)
	br label %.2
.2:
	ret ptr null
}

define linkonce_odr hidden ptr @"closure fail of ()"(ptr %.environment, ptr %.result, ptr %.error) #0 {
	%.1 = call ptr @"fa.fail"(ptr %.result, ptr %.error)
	ret ptr %.1
}

define linkonce_odr hidden ptr @"forward Function<(): Void throws Int53>"(ptr %.environment, ptr %.result, ptr %.error) #0 {
	%.1 = getelementptr inbounds i8, ptr %.environment, i64 16
	%.2 = load ptr, ptr %.1
	%.3 = getelementptr inbounds i8, ptr %.environment, i64 24
	%.4 = load ptr, ptr %.3
	%.5 = load ptr, ptr %.2
	%.6 = getelementptr inbounds i8, ptr %.2, i64 8
	%.7 = load ptr, ptr %.6
	%.8 = call ptr %.5(ptr %.7, ptr %.result, ptr %.4)
	ret ptr %.8
}

define linkonce_odr hidden void @"release Function<(): Void throws Int53>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	%.3 = load ptr, ptr %.2
	call void @"short fa_environment_release"(ptr %.3)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"step" = alloca { ptr, ptr }, align 8
	%"error" = alloca i64, align 8
	%".4" = alloca { i64, ptr, [16 x i8] }, align 16
	%".8" = alloca { ptr, ptr }, align 8
	store ptr @"closure fail of ()", ptr %"step"
	%.1 = getelementptr inbounds i8, ptr %"step", i64 8
	store ptr null, ptr %.1
	store i64 -1, ptr %".4"
	%.5 = getelementptr inbounds i8, ptr %".4", i64 8
	store ptr null, ptr %.5
	%.6 = getelementptr inbounds i8, ptr %".4", i64 16
	store ptr %"step", ptr %.6
	%.7 = getelementptr inbounds i8, ptr %".4", i64 24
	store ptr %"error", ptr %.7
	store ptr @"forward Function<(): Void throws Int53>", ptr %".8"
	%.9 = getelementptr inbounds i8, ptr %".8", i64 8
	store ptr %".4", ptr %.9
	%.10 = call ptr @"fa.invoke"(ptr null, ptr null, ptr %"step", ptr %".8")
	%.13 = icmp eq ptr %.10, null
	br i1 %.13, label %.11, label %.12
.12:
	br label %.2
.11:
	br label %.3
.2:
	%.14 = load i64, ptr %"error"
	call void @fa_print_integer(i64 %.14)
	call void @fa_write_line(i1 zeroext false)
	br label %.3
.3:
	call void @"release Function<(): Void throws Int53>"(ptr %"step")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
