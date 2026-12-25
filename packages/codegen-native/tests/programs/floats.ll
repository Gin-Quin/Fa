@.0 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"3" }
@.1 = private unnamed_addr constant [1 x i8] c" "
@.2 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"true" }
@.3 = private unnamed_addr constant { i64, i64, i64, [5 x i8] } { i64 -1, i64 5, i64 5, [5 x i8] c"false" }
@.4 = private unnamed_addr constant [4 x i8] c"none"

declare double @fa_float_floor_divide(double, double) nounwind
declare zeroext i1 @fa_parse_float(ptr, ptr) nounwind
declare void @fa_print_float(double) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_percentage(double) nounwind
declare void @fa_print_single(double) nounwind
declare void @fa_print_text(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden void @"print None"(ptr %.first) #0 {
	call void @fa_print_literal(ptr @.4, i64 4)
	ret void
}

define linkonce_odr hidden void @"print Float64?"(ptr %.first) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	%.7 = load double, ptr %.2
	call void @fa_print_float(double %.7)
	br label %.3
.5:
	call void @"print None"(ptr %.2)
	br label %.3
.3:
	ret void
}

define hidden void @"fa.compute"(double %.argument0, double %.argument1, float %.argument2) #0 {
	%"left" = alloca double, align 8
	%"right" = alloca double, align 8
	%"single" = alloca float, align 4
	%"least" = alloca double, align 8
	%"sum" = alloca double, align 8
	%"third" = alloca float, align 4
	%"times" = alloca double, align 8
	%"close" = alloca i1, align 1
	%"share" = alloca double, align 8
	%"parsed" = alloca { i8, [1 x i64] }, align 8
	%".18" = alloca double, align 8
	store double %.argument0, ptr %"left"
	store double %.argument1, ptr %"right"
	store float %.argument2, ptr %"single"
	%.1 = load double, ptr %"left"
	%.2 = load double, ptr %"right"
	%.3 = call double @llvm.minimum.f64(double %.1, double %.2)
	store double %.3, ptr %"least"
	%.4 = load double, ptr %"left"
	%.5 = load double, ptr %"right"
	%.6 = fadd double %.4, %.5
	store double %.6, ptr %"sum"
	%.7 = load float, ptr %"single"
	%.8 = fpext float %.7 to double
	%.9 = fdiv double %.8, 0x4008000000000000
	%.10 = fptrunc double %.9 to float
	store float %.10, ptr %"third"
	%.11 = load double, ptr %"right"
	%.12 = call double @fa_float_floor_divide(double 0x3FF0000000000000, double %.11)
	store double %.12, ptr %"times"
	%.13 = load double, ptr %"left"
	%.14 = load double, ptr %"right"
	%.15 = fcmp olt double %.13, %.14
	store i1 %.15, ptr %"close"
	%.16 = uitofp i8 7 to double
	%.17 = fdiv double %.16, 0x4059000000000000
	store double %.17, ptr %"share"
	%.19 = call zeroext i1 @fa_parse_float(ptr @.0, ptr %".18")
	br i1 %.19, label %.20, label %.21
.20:
	%.23 = load double, ptr %".18"
	store i8 0, ptr %"parsed"
	%.24 = getelementptr inbounds i8, ptr %"parsed", i64 8
	store double %.23, ptr %.24
	br label %.22
.21:
	store i8 1, ptr %"parsed"
	br label %.22
.22:
	%.25 = load double, ptr %"least"
	call void @fa_print_float(double %.25)
	call void @fa_print_literal(ptr @.1, i64 1)
	%.26 = load double, ptr %"sum"
	call void @fa_print_float(double %.26)
	call void @fa_print_literal(ptr @.1, i64 1)
	%.27 = load float, ptr %"third"
	%.28 = fpext float %.27 to double
	call void @fa_print_single(double %.28)
	call void @fa_print_literal(ptr @.1, i64 1)
	%.29 = load double, ptr %"times"
	call void @fa_print_float(double %.29)
	call void @fa_print_literal(ptr @.1, i64 1)
	%.30 = load i1, ptr %"close"
	%.31 = select i1 %.30, ptr @.2, ptr @.3
	call void @fa_print_text(ptr %.31)
	call void @fa_print_literal(ptr @.1, i64 1)
	%.32 = load double, ptr %"share"
	call void @fa_print_percentage(double %.32)
	call void @fa_print_literal(ptr @.1, i64 1)
	call void @"print Float64?"(ptr %"parsed")
	call void @fa_write_line(i1 zeroext false)
	ret void
}

define hidden void @"fa.main"() #0 {
	call void @"fa.compute"(double 0x3FC999999999999A, double 0x3FB999999999999A, float 0x3FF0000000000000)
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
