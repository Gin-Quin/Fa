@.0 = private unnamed_addr constant [1 x i8] c"["
@.1 = private unnamed_addr constant [2 x i8] c", "
@.2 = private unnamed_addr constant [1 x i8] c"]"
@.3 = private unnamed_addr constant [1 x i8] c" "

declare void @fa_growing_extend(ptr, i64, i64) nounwind
declare void @fa_growing_release(ptr) nounwind
declare void @fa_print_integer(i64) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden void @"print GrowingArray<Int53>"(ptr %.first) #0 {
	%".3" = alloca i64, align 8
	call void @fa_print_literal(ptr @.0, i64 1)
	%.1 = getelementptr inbounds i8, ptr %.first, i64 8
	%.2 = load i64, ptr %.1
	store i64 0, ptr %".3"
	br label %.4
.4:
	%.7 = load i64, ptr %".3"
	%.8 = icmp ult i64 %.7, %.2
	br i1 %.8, label %.5, label %.6
.5:
	%.9 = icmp eq i64 %.7, 0
	br i1 %.9, label %.10, label %.11
.10:
	br label %.12
.11:
	call void @fa_print_literal(ptr @.1, i64 2)
	br label %.12
.12:
	%.13 = getelementptr inbounds i8, ptr %.first, i64 16
	%.14 = load i64, ptr %.13
	%.15 = add i64 %.14, %.7
	%.16 = or i64 %.15, 4
	%.17 = call i64 @llvm.ctlz.i64(i64 %.16, i1 true)
	%.18 = sub i64 61, %.17
	%.19 = lshr i64 -9223372036854775808, %.17
	%.20 = and i64 %.19, -8
	%.21 = sub i64 %.15, %.20
	%.22 = load ptr, ptr %.first
	%.23 = getelementptr inbounds ptr, ptr %.22, i64 %.18
	%.24 = load ptr, ptr %.23
	%.25 = getelementptr inbounds i64, ptr %.24, i64 %.21
	%.26 = load i64, ptr %.25
	call void @fa_print_integer(i64 %.26)
	%.27 = add i64 %.7, 1
	store i64 %.27, ptr %".3"
	br label %.4
.6:
	call void @fa_print_literal(ptr @.2, i64 1)
	ret void
}

define linkonce_odr hidden void @"release GrowingArray<Int53>"(ptr %.first) #0 {
	call void @fa_growing_release(ptr %.first)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"items" = alloca { ptr, i64, i64 }, align 8
	%".16" = alloca { ptr, i64, i64 }, align 8
	%"part" = alloca ptr, align 8
	%".22" = alloca { ptr, i64, i64 }, align 8
	%".25" = alloca { ptr, i64, i64 }, align 8
	%".26" = alloca i64, align 8
	store ptr null, ptr %"items"
	%.1 = getelementptr inbounds i8, ptr %"items", i64 8
	store i64 0, ptr %.1
	%.2 = getelementptr inbounds i8, ptr %"items", i64 16
	store i64 0, ptr %.2
	call void @fa_growing_extend(ptr %"items", i64 1, i64 8)
	%.3 = getelementptr inbounds i8, ptr %"items", i64 16
	%.4 = load i64, ptr %.3
	%.5 = add i64 %.4, 0
	%.6 = or i64 %.5, 4
	%.7 = call i64 @llvm.ctlz.i64(i64 %.6, i1 true)
	%.8 = sub i64 61, %.7
	%.9 = lshr i64 -9223372036854775808, %.7
	%.10 = and i64 %.9, -8
	%.11 = sub i64 %.5, %.10
	%.12 = load ptr, ptr %"items"
	%.13 = getelementptr inbounds ptr, ptr %.12, i64 %.8
	%.14 = load ptr, ptr %.13
	%.15 = getelementptr inbounds i64, ptr %.14, i64 %.11
	store i64 1, ptr %.15
	%.17 = load ptr, ptr %"items"
	%.18 = getelementptr inbounds i8, ptr %"items", i64 16
	%.19 = load i64, ptr %.18
	%.20 = add i64 %.19, 0
	%.21 = sub i64 1, 0
	store ptr %.17, ptr %".22"
	%.23 = getelementptr inbounds i8, ptr %".22", i64 8
	store i64 %.21, ptr %.23
	%.24 = getelementptr inbounds i8, ptr %".22", i64 16
	store i64 %.20, ptr %.24
	call void @llvm.memcpy.p0.p0.i64(ptr %".25", ptr %".22", i64 24, i1 false)
	call void @llvm.memcpy.p0.p0.i64(ptr %".16", ptr %".25", i64 24, i1 false)
	store ptr %".16", ptr %"part"
	store i64 2, ptr %".26"
	%.27 = getelementptr inbounds i8, ptr %"items", i64 8
	%.28 = load i64, ptr %.27
	call void @fa_growing_extend(ptr %"items", i64 1, i64 8)
	%.29 = getelementptr inbounds i8, ptr %"items", i64 16
	%.30 = load i64, ptr %.29
	%.31 = add i64 %.30, %.28
	%.32 = or i64 %.31, 4
	%.33 = call i64 @llvm.ctlz.i64(i64 %.32, i1 true)
	%.34 = sub i64 61, %.33
	%.35 = lshr i64 -9223372036854775808, %.33
	%.36 = and i64 %.35, -8
	%.37 = sub i64 %.31, %.36
	%.38 = load ptr, ptr %"items"
	%.39 = getelementptr inbounds ptr, ptr %.38, i64 %.34
	%.40 = load ptr, ptr %.39
	%.41 = getelementptr inbounds i64, ptr %.40, i64 %.37
	call void @llvm.memcpy.p0.p0.i64(ptr %.41, ptr %".26", i64 8, i1 false)
	%.42 = load ptr, ptr %"part"
	call void @"print GrowingArray<Int53>"(ptr %.42)
	call void @fa_print_literal(ptr @.3, i64 1)
	%.43 = getelementptr inbounds i8, ptr %"items", i64 16
	%.44 = load i64, ptr %.43
	%.45 = add i64 %.44, 1
	%.46 = or i64 %.45, 4
	%.47 = call i64 @llvm.ctlz.i64(i64 %.46, i1 true)
	%.48 = sub i64 61, %.47
	%.49 = lshr i64 -9223372036854775808, %.47
	%.50 = and i64 %.49, -8
	%.51 = sub i64 %.45, %.50
	%.52 = load ptr, ptr %"items"
	%.53 = getelementptr inbounds ptr, ptr %.52, i64 %.48
	%.54 = load ptr, ptr %.53
	%.55 = getelementptr inbounds i64, ptr %.54, i64 %.51
	%.56 = load i64, ptr %.55
	call void @fa_print_integer(i64 %.56)
	call void @fa_write_line(i1 zeroext false)
	call void @"release GrowingArray<Int53>"(ptr %"items")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
