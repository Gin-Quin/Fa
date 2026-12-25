@.0 = private unnamed_addr constant { i64, i64, i64, [3 x i8] } { i64 -1, i64 3, i64 3, [3 x i8] c"Ada" }
@.1 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"true" }
@.2 = private unnamed_addr constant { i64, i64, i64, [5 x i8] } { i64 -1, i64 5, i64 5, [5 x i8] c"false" }
@.3 = private unnamed_addr constant [1 x i8] c" "

declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_text(ptr) nounwind
declare zeroext i1 @fa_text_equal(ptr, ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden zeroext i1 @"equal { name: String } and { age: Int8, name: String }"(ptr %.first, ptr %.second) #0 {
	%.2 = getelementptr inbounds i8, ptr %.second, i64 8
	%.3 = load ptr, ptr %.first
	%.4 = load ptr, ptr %.2
	%.5 = call zeroext i1 @fa_text_equal(ptr %.3, ptr %.4)
	br i1 %.5, label %.6, label %.1
.6:
	ret i1 true
.1:
	ret i1 false
}

define linkonce_odr hidden zeroext i1 @"equal { name: String }? and { age: Int8, name: String }"(ptr %.first, ptr %.second) #0 {
	%.1 = load i8, ptr %.first
	%.2 = icmp eq i8 %.1, 0
	%.3 = and i1 %.2, true
	br i1 %.3, label %.4, label %.5
.4:
	%.6 = getelementptr inbounds i8, ptr %.first, i64 8
	%.7 = call zeroext i1 @"equal { name: String } and { age: Int8, name: String }"(ptr %.6, ptr %.second)
	ret i1 %.7
.5:
	ret i1 false
}

define linkonce_odr hidden void @"release { name: String }"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @fa_text_release(ptr %.1)
	ret void
}

define linkonce_odr hidden void @"release { name: String }?"(ptr %.first) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	call void @"release { name: String }"(ptr %.2)
	br label %.3
.5:
	br label %.3
.3:
	ret void
}

define linkonce_odr hidden zeroext i1 @"equal None and None"(ptr %.first, ptr %.second) #0 {
	ret i1 true
}

define linkonce_odr hidden zeroext i1 @"equal { name: String }? and None"(ptr %.first, ptr %.second) #0 {
	%.1 = load i8, ptr %.first
	%.2 = icmp eq i8 %.1, 1
	%.3 = and i1 %.2, true
	br i1 %.3, label %.4, label %.5
.4:
	%.6 = getelementptr inbounds i8, ptr %.first, i64 8
	%.7 = call zeroext i1 @"equal None and None"(ptr %.6, ptr %.second)
	ret i1 %.7
.5:
	ret i1 false
}

define linkonce_odr hidden void @"release { age: Int8, name: String }"(ptr %.first) #0 {
	%.1 = getelementptr inbounds i8, ptr %.first, i64 8
	%.2 = load ptr, ptr %.1
	call void @fa_text_release(ptr %.2)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"small" = alloca { i8, [1 x i64] }, align 8
	%"large" = alloca { i8, ptr }, align 8
	%"same" = alloca i1, align 1
	%"different" = alloca i1, align 1
	%".6" = alloca { i8, [1 x i64] }, align 8
	%"absent" = alloca i1, align 1
	%".7" = alloca {  }, align 1
	store i8 0, ptr %"small"
	%.1 = getelementptr inbounds i8, ptr %"small", i64 8
	store ptr @.0, ptr %.1
	store i8 36, ptr %"large"
	%.2 = getelementptr inbounds i8, ptr %"large", i64 8
	store ptr @.0, ptr %.2
	%.3 = call zeroext i1 @"equal { name: String }? and { age: Int8, name: String }"(ptr %"small", ptr %"large")
	store i1 %.3, ptr %"same"
	%.4 = call zeroext i1 @"equal { name: String }? and { age: Int8, name: String }"(ptr %"small", ptr %"large")
	%.5 = xor i1 %.4, true
	store i1 %.5, ptr %"different"
	store i8 1, ptr %".6"
	call void @"release { name: String }?"(ptr %"small")
	call void @llvm.memcpy.p0.p0.i64(ptr %"small", ptr %".6", i64 16, i1 false)
	%.8 = call zeroext i1 @"equal { name: String }? and None"(ptr %"small", ptr %".7")
	store i1 %.8, ptr %"absent"
	%.9 = load i1, ptr %"same"
	%.10 = select i1 %.9, ptr @.1, ptr @.2
	call void @fa_print_text(ptr %.10)
	call void @fa_print_literal(ptr @.3, i64 1)
	%.11 = load i1, ptr %"different"
	%.12 = select i1 %.11, ptr @.1, ptr @.2
	call void @fa_print_text(ptr %.12)
	call void @fa_print_literal(ptr @.3, i64 1)
	%.13 = load i1, ptr %"absent"
	%.14 = select i1 %.13, ptr @.1, ptr @.2
	call void @fa_print_text(ptr %.14)
	call void @fa_write_line(i1 zeroext false)
	call void @"release { age: Int8, name: String }"(ptr %"large")
	call void @"release { name: String }?"(ptr %"small")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
