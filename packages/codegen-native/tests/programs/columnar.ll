@.0 = private unnamed_addr constant { ptr, ptr } { ptr @"closure grow of ()", ptr null }, align 8
@.1 = private unnamed_addr constant [1 x i8] c" "
@.2 = private unnamed_addr constant [10 x i8] c"{ small = "
@.3 = private unnamed_addr constant [10 x i8] c", value = "
@.4 = private unnamed_addr constant [2 x i8] c" }"

declare void @fa_columnar_extend(ptr, i64, i64, i64) nounwind
declare i64 @fa_columnar_open(ptr, i64, i64) nounwind
declare void @fa_columnar_release(ptr, i64) nounwind
declare zeroext i1 @fa_pool_is_live(ptr, i64) nounwind
declare void @fa_print_integer(i64) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define hidden void @"fa.grow"(ptr %.argument0) #0 {
	%".1" = alloca i64, align 8
	%.2 = getelementptr inbounds i8, ptr %.argument0, i64 8
	%.3 = load i64, ptr %.2
	%.4 = zext i8 1 to i64
	%.5 = add i64 %.3, %.4
	store i64 %.5, ptr %".1"
	%.6 = getelementptr inbounds i8, ptr %.argument0, i64 8
	call void @llvm.memcpy.p0.p0.i64(ptr %.6, ptr %".1", i64 8, i1 false)
	ret void
}

define hidden i64 @"fa.total"(ptr %.argument0) #0 {
	%"sum" = alloca i64, align 8
	%"slot" = alloca i64, align 8
	%"end" = alloca i64, align 8
	%"done" = alloca i1, align 1
	%"live" = alloca i1, align 1
	%".13" = alloca i1, align 1
	%".25" = alloca i64, align 8
	%".44" = alloca i64, align 8
	store i64 0, ptr %"sum"
	store i64 0, ptr %"slot"
	%.1 = getelementptr inbounds i8, ptr %.argument0, i64 8
	%.2 = load i64, ptr %.1
	store i64 %.2, ptr %"end"
	br label %.3
.3:
	%.5 = load i64, ptr %"slot"
	%.6 = load i64, ptr %"end"
	%.7 = icmp eq i64 %.5, %.6
	store i1 %.7, ptr %"done"
	%.8 = load i1, ptr %"done"
	br i1 %.8, label %.9, label %.10
.9:
	br label %.4
.10:
	br label %.11
.11:
	%.12 = load i64, ptr %"slot"
	store i1 true, ptr %".13"
	%.14 = getelementptr inbounds i8, ptr %.argument0, i64 16
	%.15 = load ptr, ptr %.14
	%.16 = icmp eq ptr %.15, null
	br i1 %.16, label %.18, label %.17
.17:
	%.19 = call zeroext i1 @fa_pool_is_live(ptr %.argument0, i64 %.12)
	store i1 %.19, ptr %".13"
	br label %.18
.18:
	%.20 = load i1, ptr %".13"
	store i1 %.20, ptr %"live"
	%.21 = load i1, ptr %"live"
	br i1 %.21, label %.22, label %.23
.22:
	%.26 = load i64, ptr %"sum"
	%.27 = load i64, ptr %"slot"
	%.28 = load ptr, ptr %.argument0
	%.29 = lshr i64 %.27, 12
	%.30 = getelementptr inbounds ptr, ptr %.28, i64 %.29
	%.31 = load ptr, ptr %.30, !align !{i64 4096}
	%.32 = ptrtoint ptr %.31 to i64
	%.33 = and i64 %.27, 4095
	%.34 = or disjoint i64 %.32, %.33
	%.35 = inttoptr i64 %.34 to ptr
	%.36 = ptrtoint ptr %.35 to i64
	%.37 = and i64 %.36, 4095
	%.38 = and i64 %.36, -4096
	%.39 = inttoptr i64 %.38 to ptr
	%.40 = getelementptr inbounds i8, ptr %.39, i64 4096
	%.41 = getelementptr inbounds i64, ptr %.40, i64 %.37
	%.42 = load i64, ptr %.41
	%.43 = add i64 %.26, %.42
	store i64 %.43, ptr %".25"
	call void @llvm.memcpy.p0.p0.i64(ptr %"sum", ptr %".25", i64 8, i1 false)
	br label %.24
.23:
	br label %.24
.24:
	%.45 = load i64, ptr %"slot"
	%.46 = zext i8 1 to i64
	%.47 = add i64 %.45, %.46
	store i64 %.47, ptr %".44"
	call void @llvm.memcpy.p0.p0.i64(ptr %"slot", ptr %".44", i64 8, i1 false)
	br label %.3
.4:
	%.48 = load i64, ptr %"sum"
	ret i64 %.48
}

define linkonce_odr hidden void @"scatter { small: Int8, value: Int53 }"(ptr %.first, ptr %.second) #0 {
	%.1 = ptrtoint ptr %.second to i64
	%.2 = and i64 %.1, 4095
	%.3 = and i64 %.1, -4096
	%.4 = inttoptr i64 %.3 to ptr
	%.5 = getelementptr inbounds i8, ptr %.4, i64 %.2
	call void @llvm.memcpy.p0.p0.i64(ptr %.5, ptr %.first, i64 1, i1 false)
	%.6 = getelementptr inbounds i8, ptr %.first, i64 8
	%.7 = ptrtoint ptr %.second to i64
	%.8 = and i64 %.7, 4095
	%.9 = and i64 %.7, -4096
	%.10 = inttoptr i64 %.9 to ptr
	%.11 = getelementptr inbounds i8, ptr %.10, i64 4096
	%.12 = getelementptr inbounds i64, ptr %.11, i64 %.8
	call void @llvm.memcpy.p0.p0.i64(ptr %.12, ptr %.6, i64 8, i1 false)
	ret void
}

define linkonce_odr hidden void @"function grow for (row 0)"(ptr %.argument0) #0 {
	%".1" = alloca i64, align 8
	%.2 = ptrtoint ptr %.argument0 to i64
	%.3 = and i64 %.2, 4095
	%.4 = and i64 %.2, -4096
	%.5 = inttoptr i64 %.4 to ptr
	%.6 = getelementptr inbounds i8, ptr %.5, i64 4096
	%.7 = getelementptr inbounds i64, ptr %.6, i64 %.3
	%.8 = load i64, ptr %.7
	%.9 = zext i8 1 to i64
	%.10 = add i64 %.8, %.9
	store i64 %.10, ptr %".1"
	%.11 = ptrtoint ptr %.argument0 to i64
	%.12 = and i64 %.11, 4095
	%.13 = and i64 %.11, -4096
	%.14 = inttoptr i64 %.13 to ptr
	%.15 = getelementptr inbounds i8, ptr %.14, i64 4096
	%.16 = getelementptr inbounds i64, ptr %.15, i64 %.12
	call void @llvm.memcpy.p0.p0.i64(ptr %.16, ptr %".1", i64 8, i1 false)
	ret void
}

define linkonce_odr hidden ptr @"closure grow of ()"(ptr %.environment, ptr %.result, ptr %.error, ptr %.argument0) #0 {
	call void @"fa.grow"(ptr %.argument0)
	ret ptr null
}

define linkonce_odr hidden void @"gather { small: Int8, value: Int53 }"(ptr %.first, ptr %.second) #0 {
	%.1 = ptrtoint ptr %.first to i64
	%.2 = and i64 %.1, 4095
	%.3 = and i64 %.1, -4096
	%.4 = inttoptr i64 %.3 to ptr
	%.5 = getelementptr inbounds i8, ptr %.4, i64 %.2
	call void @llvm.memcpy.p0.p0.i64(ptr %.second, ptr %.5, i64 1, i1 false)
	%.6 = ptrtoint ptr %.first to i64
	%.7 = and i64 %.6, 4095
	%.8 = and i64 %.6, -4096
	%.9 = inttoptr i64 %.8 to ptr
	%.10 = getelementptr inbounds i8, ptr %.9, i64 4096
	%.11 = getelementptr inbounds i64, ptr %.10, i64 %.7
	%.12 = getelementptr inbounds i8, ptr %.second, i64 8
	call void @llvm.memcpy.p0.p0.i64(ptr %.12, ptr %.11, i64 8, i1 false)
	ret void
}

define linkonce_odr hidden void @"print { small: Int8, value: Int53 }"(ptr %.first) #0 {
	call void @fa_print_literal(ptr @.2, i64 10)
	%.1 = load i8, ptr %.first
	%.2 = sext i8 %.1 to i64
	call void @fa_print_integer(i64 %.2)
	call void @fa_print_literal(ptr @.3, i64 10)
	%.3 = getelementptr inbounds i8, ptr %.first, i64 8
	%.4 = load i64, ptr %.3
	call void @fa_print_integer(i64 %.4)
	call void @fa_print_literal(ptr @.4, i64 2)
	ret void
}

define linkonce_odr hidden void @"release Columnar<{ small: Int8, value: Int53 }>"(ptr %.first) #0 {
	call void @fa_columnar_release(ptr %.first, i64 4096)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"nodes" = alloca { ptr, i64, i64 }, align 8
	%"node" = alloca { i8, i64 }, align 8
	%"slot" = alloca i64, align 8
	%".4" = alloca { i8, i64 }, align 8
	%".35" = alloca { i8, i64 }, align 8
	%".36" = alloca { i8, i64 }, align 8
	%".38" = alloca { i8, i64 }, align 8
	%"sum" = alloca i64, align 8
	%"whole" = alloca { i8, i64 }, align 8
	%".49" = alloca { i8, i64 }, align 8
	store ptr null, ptr %"nodes"
	%.1 = getelementptr inbounds i8, ptr %"nodes", i64 8
	store i64 0, ptr %.1
	%.2 = getelementptr inbounds i8, ptr %"nodes", i64 16
	store i64 0, ptr %.2
	call void @fa_columnar_extend(ptr %"nodes", i64 0, i64 4096, i64 9)
	store i8 1, ptr %"node"
	%.3 = getelementptr inbounds i8, ptr %"node", i64 8
	store i64 2, ptr %.3
	call void @llvm.memcpy.p0.p0.i64(ptr %".4", ptr %"node", i64 16, i1 false)
	%.5 = call i64 @fa_columnar_open(ptr %"nodes", i64 4096, i64 9)
	%.6 = load ptr, ptr %"nodes"
	%.7 = lshr i64 %.5, 12
	%.8 = getelementptr inbounds ptr, ptr %.6, i64 %.7
	%.9 = load ptr, ptr %.8, !align !{i64 4096}
	%.10 = ptrtoint ptr %.9 to i64
	%.11 = and i64 %.5, 4095
	%.12 = or disjoint i64 %.10, %.11
	%.13 = inttoptr i64 %.12 to ptr
	call void @"scatter { small: Int8, value: Int53 }"(ptr %".4", ptr %.13)
	store i64 %.5, ptr %"slot"
	%.14 = load i64, ptr %"slot"
	%.15 = load ptr, ptr %"nodes"
	%.16 = lshr i64 %.14, 12
	%.17 = getelementptr inbounds ptr, ptr %.15, i64 %.16
	%.18 = load ptr, ptr %.17, !align !{i64 4096}
	%.19 = ptrtoint ptr %.18 to i64
	%.20 = and i64 %.14, 4095
	%.21 = or disjoint i64 %.19, %.20
	%.22 = inttoptr i64 %.21 to ptr
	call void @"function grow for (row 0)"(ptr %.22)
	%.23 = load ptr, ptr @.0
	%.24 = getelementptr inbounds i8, ptr @.0, i64 8
	%.25 = load ptr, ptr %.24
	%.26 = load i64, ptr %"slot"
	%.27 = load ptr, ptr %"nodes"
	%.28 = lshr i64 %.26, 12
	%.29 = getelementptr inbounds ptr, ptr %.27, i64 %.28
	%.30 = load ptr, ptr %.29, !align !{i64 4096}
	%.31 = ptrtoint ptr %.30 to i64
	%.32 = and i64 %.26, 4095
	%.33 = or disjoint i64 %.31, %.32
	%.34 = inttoptr i64 %.33 to ptr
	call void @"gather { small: Int8, value: Int53 }"(ptr %.34, ptr %".36")
	call void @llvm.memcpy.p0.p0.i64(ptr %".35", ptr %".36", i64 16, i1 false)
	%.37 = call ptr %.23(ptr %.25, ptr null, ptr null, ptr %".35")
	call void @"gather { small: Int8, value: Int53 }"(ptr %.34, ptr %".38")
	call void @llvm.memcpy.p0.p0.i64(ptr %".38", ptr %".35", i64 16, i1 false)
	call void @"scatter { small: Int8, value: Int53 }"(ptr %".38", ptr %.34)
	%.39 = call i64 @"fa.total"(ptr %"nodes")
	store i64 %.39, ptr %"sum"
	%.40 = load i64, ptr %"slot"
	%.41 = load ptr, ptr %"nodes"
	%.42 = lshr i64 %.40, 12
	%.43 = getelementptr inbounds ptr, ptr %.41, i64 %.42
	%.44 = load ptr, ptr %.43, !align !{i64 4096}
	%.45 = ptrtoint ptr %.44 to i64
	%.46 = and i64 %.40, 4095
	%.47 = or disjoint i64 %.45, %.46
	%.48 = inttoptr i64 %.47 to ptr
	call void @"gather { small: Int8, value: Int53 }"(ptr %.48, ptr %".49")
	call void @llvm.memcpy.p0.p0.i64(ptr %"whole", ptr %".49", i64 16, i1 false)
	%.50 = load i64, ptr %"sum"
	call void @fa_print_integer(i64 %.50)
	call void @fa_print_literal(ptr @.1, i64 1)
	call void @"print { small: Int8, value: Int53 }"(ptr %"whole")
	call void @fa_write_line(i1 zeroext false)
	call void @"release Columnar<{ small: Int8, value: Int53 }>"(ptr %"nodes")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
