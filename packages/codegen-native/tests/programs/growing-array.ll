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
	%.9 = getelementptr inbounds i8, ptr %.first, i64 16
	%.10 = load i64, ptr %.9
	%.11 = add i64 %.10, %.7
	%.12 = and i64 %.11, 4611686018427387903
	%.13 = or i64 %.12, 4
	%.14 = call i64 @llvm.ctlz.i64(i64 %.13, i1 true)
	%.15 = sub i64 61, %.14
	%.16 = lshr i64 -9223372036854775808, %.14
	%.17 = and i64 %.16, -8
	%.18 = sub i64 %.12, %.17
	%.19 = load ptr, ptr %.first
	%.20 = getelementptr inbounds ptr, ptr %.19, i64 %.15
	%.21 = load ptr, ptr %.20
	%.22 = getelementptr inbounds i64, ptr %.21, i64 %.18
	%.23 = icmp eq i64 %.7, 0
	br i1 %.23, label %.24, label %.25
.24:
	br label %.26
.25:
	call void @fa_print_literal(ptr @.1, i64 2)
	br label %.26
.26:
	%.27 = load i64, ptr %.22
	call void @fa_print_integer(i64 %.27)
	%.28 = add i64 %.7, 1
	store i64 %.28, ptr %".3"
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
	%".17" = alloca { ptr, i64, i64 }, align 8
	%"part" = alloca ptr, align 8
	%".24" = alloca { ptr, i64, i64 }, align 8
	%".27" = alloca { ptr, i64, i64 }, align 8
	%".28" = alloca i64, align 8
	store ptr null, ptr %"items"
	%.1 = getelementptr inbounds i8, ptr %"items", i64 8
	store i64 0, ptr %.1
	%.2 = getelementptr inbounds i8, ptr %"items", i64 16
	store i64 0, ptr %.2
	call void @fa_growing_extend(ptr %"items", i64 1, i64 8)
	%.3 = getelementptr inbounds i8, ptr %"items", i64 16
	%.4 = load i64, ptr %.3
	%.5 = add i64 %.4, 0
	%.6 = and i64 %.5, 4611686018427387903
	%.7 = or i64 %.6, 4
	%.8 = call i64 @llvm.ctlz.i64(i64 %.7, i1 true)
	%.9 = sub i64 61, %.8
	%.10 = lshr i64 -9223372036854775808, %.8
	%.11 = and i64 %.10, -8
	%.12 = sub i64 %.6, %.11
	%.13 = load ptr, ptr %"items"
	%.14 = getelementptr inbounds ptr, ptr %.13, i64 %.9
	%.15 = load ptr, ptr %.14
	%.16 = getelementptr inbounds i64, ptr %.15, i64 %.12
	store i64 1, ptr %.16
	%.18 = getelementptr inbounds i8, ptr %"items", i64 16
	%.19 = load i64, ptr %.18
	%.20 = add i64 %.19, 0
	%.21 = load ptr, ptr %"items"
	%.22 = or i64 %.20, 4611686018427387904
	%.23 = sub i64 1, 0
	store ptr %.21, ptr %".24"
	%.25 = getelementptr inbounds i8, ptr %".24", i64 8
	store i64 %.23, ptr %.25
	%.26 = getelementptr inbounds i8, ptr %".24", i64 16
	store i64 %.22, ptr %.26
	call void @llvm.memcpy.p0.p0.i64(ptr %".27", ptr %".24", i64 24, i1 false)
	call void @llvm.memcpy.p0.p0.i64(ptr %".17", ptr %".27", i64 24, i1 false)
	store ptr %".17", ptr %"part"
	store i64 2, ptr %".28"
	%.29 = getelementptr inbounds i8, ptr %"items", i64 8
	%.30 = load i64, ptr %.29
	call void @fa_growing_extend(ptr %"items", i64 1, i64 8)
	%.31 = getelementptr inbounds i8, ptr %"items", i64 16
	%.32 = load i64, ptr %.31
	%.33 = add i64 %.32, %.30
	%.34 = and i64 %.33, 4611686018427387903
	%.35 = or i64 %.34, 4
	%.36 = call i64 @llvm.ctlz.i64(i64 %.35, i1 true)
	%.37 = sub i64 61, %.36
	%.38 = lshr i64 -9223372036854775808, %.36
	%.39 = and i64 %.38, -8
	%.40 = sub i64 %.34, %.39
	%.41 = load ptr, ptr %"items"
	%.42 = getelementptr inbounds ptr, ptr %.41, i64 %.37
	%.43 = load ptr, ptr %.42
	%.44 = getelementptr inbounds i64, ptr %.43, i64 %.40
	call void @llvm.memcpy.p0.p0.i64(ptr %.44, ptr %".28", i64 8, i1 false)
	%.45 = load ptr, ptr %"part"
	call void @"print GrowingArray<Int53>"(ptr %.45)
	call void @fa_print_literal(ptr @.3, i64 1)
	%.46 = getelementptr inbounds i8, ptr %"items", i64 16
	%.47 = load i64, ptr %.46
	%.48 = add i64 %.47, 1
	%.49 = and i64 %.48, 4611686018427387903
	%.50 = or i64 %.49, 4
	%.51 = call i64 @llvm.ctlz.i64(i64 %.50, i1 true)
	%.52 = sub i64 61, %.51
	%.53 = lshr i64 -9223372036854775808, %.51
	%.54 = and i64 %.53, -8
	%.55 = sub i64 %.49, %.54
	%.56 = load ptr, ptr %"items"
	%.57 = getelementptr inbounds ptr, ptr %.56, i64 %.52
	%.58 = load ptr, ptr %.57
	%.59 = getelementptr inbounds i64, ptr %.58, i64 %.55
	%.60 = load i64, ptr %.59
	call void @fa_print_integer(i64 %.60)
	call void @fa_write_line(i1 zeroext false)
	call void @"release GrowingArray<Int53>"(ptr %"items")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
