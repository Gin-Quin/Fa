@.0 = private unnamed_addr constant { i64, i64, i64, [7 x i8] } { i64 -1, i64 7, i64 7, [7 x i8] c"missing" }

declare void @fa_print_integer(i64) nounwind
declare void @fa_print_text(ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define internal ptr @"fa.find"(ptr %.result, ptr %.error, i1 %.argument0) #0 {
	%"present" = alloca i1, align 1
	store i1 %.argument0, ptr %"present"
	%.1 = load i1, ptr %"present"
	br i1 %.1, label %.2, label %.3
.2:
	store i64 7, ptr %.result
	ret ptr null
.3:
	br label %.4
.4:
	store ptr @.0, ptr %.error
	ret ptr %.error
}

define internal void @"fa.main"() #0 {
	%"error" = alloca ptr, align 8
	%"%0" = alloca i64, align 8
	%"%1" = alloca i64, align 8
	%.3 = call ptr @"fa.find"(ptr %"%0", ptr %"error", i1 true)
	%.6 = icmp eq ptr %.3, null
	br i1 %.6, label %.4, label %.5
.5:
	br label %.1
.4:
	%.7 = load i64, ptr %"%0"
	call void @fa_print_integer(i64 %.7)
	call void @fa_write_line(i1 zeroext false)
	%.8 = call ptr @"fa.find"(ptr %"%1", ptr %"error", i1 false)
	%.11 = icmp eq ptr %.8, null
	br i1 %.11, label %.9, label %.10
.10:
	br label %.1
.9:
	%.12 = load i64, ptr %"%1"
	call void @fa_print_integer(i64 %.12)
	call void @fa_write_line(i1 zeroext false)
	br label %.2
.1:
	%.13 = load ptr, ptr %"error"
	call void @fa_print_text(ptr %.13)
	call void @fa_write_line(i1 zeroext false)
	%.14 = load ptr, ptr %"error"
	call void @fa_text_release(ptr %.14)
	br label %.2
.2:
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
