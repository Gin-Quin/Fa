@.0 = private unnamed_addr constant [9 x i8] c"{ item = "
@.1 = private unnamed_addr constant [9 x i8] c", next = "
@.2 = private unnamed_addr constant [2 x i8] c" }"
@.3 = private unnamed_addr constant [4 x i8] c"none"
@.4 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"true" }
@.5 = private unnamed_addr constant { i64, i64, i64, [5 x i8] } { i64 -1, i64 5, i64 5, [5 x i8] c"false" }
@.6 = private unnamed_addr constant [1 x i8] c" "

declare ptr @fa_allocate(i64) nounwind
declare ptr @fa_allocate_items(i64, i64) nounwind
declare i64 @fa_hash_key(ptr, ptr) nounwind
declare i64 @fa_hash_pair(i64, i64) nounwind
declare void @fa_print_integer(i64) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_text(ptr) nounwind
declare ptr @fa_printed_text() nounwind
declare zeroext i1 @fa_recursive_equal(ptr, ptr, ptr) nounwind
declare i64 @fa_recursive_hash(ptr, ptr) nounwind
declare void @fa_recursive_print(ptr, ptr) nounwind
declare void @fa_recursive_release(ptr, ptr) nounwind
declare void @fa_recursive_transfer(ptr, ptr, ptr) nounwind
declare void @fa_release(ptr) nounwind
declare i64 @fa_table_find(ptr, ptr, i64, ptr) nounwind
declare ptr @fa_table_push(ptr, i64, i64) nounwind
declare void @fa_table_release(ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden void @"release { item: Int53, next: Rec<0>? }"(ptr %.first) #0 {
	%.1 = getelementptr inbounds i8, ptr %.first, i64 8
	call void @"release Rec<0>?"(ptr %.1)
	ret void
}

define linkonce_odr hidden void @"release Rec<0>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @fa_recursive_release(ptr %.1, ptr @"release { item: Int53, next: Rec<0>? }")
	ret void
}

define linkonce_odr hidden void @"release Rec<0>?"(ptr %.first) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	call void @"release Rec<0>"(ptr %.2)
	br label %.3
.5:
	br label %.3
.3:
	ret void
}

define linkonce_odr hidden void @"copy { item: Int53, next: Rec<0>? } to { item: Int53, next: Rec<0>? }"(ptr %.first, ptr %.second) #0 {
	%.1 = load i64, ptr %.first
	store i64 %.1, ptr %.second
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	%.3 = getelementptr inbounds i8, ptr %.second, i64 8
	call void @"copy Rec<0>? to Rec<0>?"(ptr %.2, ptr %.3)
	ret void
}

define linkonce_odr hidden void @"copy Rec<0> to Rec<0>"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = call ptr @fa_allocate(i64 24)
	store ptr %.2, ptr %.second
	call void @fa_recursive_transfer(ptr %.1, ptr %.2, ptr @"copy { item: Int53, next: Rec<0>? } to { item: Int53, next: Rec<0>? }")
	ret void
}

define linkonce_odr hidden void @"copy Rec<0> to Rec<0>?"(ptr %.first, ptr %.second) #0 {
	store i8 0, ptr %.second
	%.1 = getelementptr inbounds i8, ptr %.second, i64 8
	call void @"copy Rec<0> to Rec<0>"(ptr %.first, ptr %.1)
	ret void
}

define linkonce_odr hidden void @"copy None to Rec<0>?"(ptr %.first, ptr %.second) #0 {
	store i8 1, ptr %.second
	%.1 = getelementptr inbounds i8, ptr %.second, i64 8
	ret void
}

define linkonce_odr hidden void @"copy Rec<0>? to Rec<0>?"(ptr %.first, ptr %.second) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	call void @"copy Rec<0> to Rec<0>?"(ptr %.2, ptr %.second)
	br label %.3
.5:
	call void @"copy None to Rec<0>?"(ptr %.2, ptr %.second)
	br label %.3
.3:
	ret void
}

define linkonce_odr hidden zeroext i1 @"equal { item: Int53, next: Rec<0>? } and { item: Int53, next: Rec<0>? }"(ptr %.first, ptr %.second) #0 {
	%.2 = load i64, ptr %.first
	%.3 = load i64, ptr %.second
	%.4 = icmp eq i64 %.2, %.3
	br i1 %.4, label %.5, label %.1
.5:
	%.6 = getelementptr inbounds i8, ptr %.first, i64 8
	%.7 = getelementptr inbounds i8, ptr %.second, i64 8
	%.8 = call zeroext i1 @"equal Rec<0>? and Rec<0>?"(ptr %.6, ptr %.7)
	br i1 %.8, label %.9, label %.1
.9:
	ret i1 true
.1:
	ret i1 false
}

define linkonce_odr hidden zeroext i1 @"equal Rec<0> and Rec<0>"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = load ptr, ptr %.second
	%.3 = call zeroext i1 @fa_recursive_equal(ptr %.1, ptr %.2, ptr @"equal { item: Int53, next: Rec<0>? } and { item: Int53, next: Rec<0>? }")
	ret i1 %.3
}

define linkonce_odr hidden zeroext i1 @"equal None and None"(ptr %.first, ptr %.second) #0 {
	ret i1 true
}

define linkonce_odr hidden zeroext i1 @"equal Rec<0>? and Rec<0>?"(ptr %.first, ptr %.second) #0 {
	%.1 = load i8, ptr %.first
	%.2 = icmp eq i8 %.1, 0
	%.3 = load i8, ptr %.second
	%.4 = icmp eq i8 %.3, 0
	%.5 = and i1 %.2, %.4
	br i1 %.5, label %.6, label %.7
.6:
	%.8 = getelementptr inbounds i8, ptr %.first, i64 8
	%.9 = getelementptr inbounds i8, ptr %.second, i64 8
	%.10 = call zeroext i1 @"equal Rec<0> and Rec<0>"(ptr %.8, ptr %.9)
	ret i1 %.10
.7:
	%.11 = load i8, ptr %.first
	%.12 = icmp eq i8 %.11, 1
	%.13 = load i8, ptr %.second
	%.14 = icmp eq i8 %.13, 1
	%.15 = and i1 %.12, %.14
	br i1 %.15, label %.16, label %.17
.16:
	%.18 = getelementptr inbounds i8, ptr %.first, i64 8
	%.19 = getelementptr inbounds i8, ptr %.second, i64 8
	%.20 = call zeroext i1 @"equal None and None"(ptr %.18, ptr %.19)
	ret i1 %.20
.17:
	ret i1 false
}

define linkonce_odr hidden void @"print inside { item: Int53, next: Rec<0>? }"(ptr %.first) #0 {
	call void @fa_print_literal(ptr @.0, i64 9)
	%.1 = load i64, ptr %.first
	call void @fa_print_integer(i64 %.1)
	call void @fa_print_literal(ptr @.1, i64 9)
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	call void @"print inside Rec<0>?"(ptr %.2)
	call void @fa_print_literal(ptr @.2, i64 2)
	ret void
}

define linkonce_odr hidden void @"print inside Rec<0>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @fa_recursive_print(ptr %.1, ptr @"print inside { item: Int53, next: Rec<0>? }")
	ret void
}

define linkonce_odr hidden void @"print inside None"(ptr %.first) #0 {
	call void @fa_print_literal(ptr @.3, i64 4)
	ret void
}

define linkonce_odr hidden void @"print inside Rec<0>?"(ptr %.first) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	call void @"print inside Rec<0>"(ptr %.2)
	br label %.3
.5:
	call void @"print inside None"(ptr %.2)
	br label %.3
.3:
	ret void
}

define linkonce_odr hidden void @"print { item: Int53, next: Rec<0>? }"(ptr %.first) #0 {
	call void @fa_print_literal(ptr @.0, i64 9)
	%.1 = load i64, ptr %.first
	call void @fa_print_integer(i64 %.1)
	call void @fa_print_literal(ptr @.1, i64 9)
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	call void @"print inside Rec<0>?"(ptr %.2)
	call void @fa_print_literal(ptr @.2, i64 2)
	ret void
}

define linkonce_odr hidden void @"print Rec<0>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @fa_recursive_print(ptr %.1, ptr @"print { item: Int53, next: Rec<0>? }")
	ret void
}

define linkonce_odr hidden void @"print None"(ptr %.first) #0 {
	call void @fa_print_literal(ptr @.3, i64 4)
	ret void
}

define linkonce_odr hidden void @"print Rec<0>?"(ptr %.first) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	call void @"print Rec<0>"(ptr %.2)
	br label %.3
.5:
	call void @"print None"(ptr %.2)
	br label %.3
.3:
	ret void
}

define linkonce_odr hidden void @"copy { item: Int53, next: Rec<0>? } to { item: Int64, next: Rec<1>? }"(ptr %.first, ptr %.second) #0 {
	%.1 = load i64, ptr %.first
	store i64 %.1, ptr %.second
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	%.3 = getelementptr inbounds i8, ptr %.second, i64 8
	call void @"copy Rec<0>? to Rec<1>?"(ptr %.2, ptr %.3)
	ret void
}

define linkonce_odr hidden void @"copy Rec<0> to Rec<1>"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = call ptr @fa_allocate(i64 24)
	store ptr %.2, ptr %.second
	call void @fa_recursive_transfer(ptr %.1, ptr %.2, ptr @"copy { item: Int53, next: Rec<0>? } to { item: Int64, next: Rec<1>? }")
	ret void
}

define linkonce_odr hidden void @"copy Rec<0> to Rec<1>?"(ptr %.first, ptr %.second) #0 {
	store i8 0, ptr %.second
	%.1 = getelementptr inbounds i8, ptr %.second, i64 8
	call void @"copy Rec<0> to Rec<1>"(ptr %.first, ptr %.1)
	ret void
}

define linkonce_odr hidden void @"copy None to Rec<1>?"(ptr %.first, ptr %.second) #0 {
	store i8 1, ptr %.second
	%.1 = getelementptr inbounds i8, ptr %.second, i64 8
	ret void
}

define linkonce_odr hidden void @"copy Rec<0>? to Rec<1>?"(ptr %.first, ptr %.second) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	call void @"copy Rec<0> to Rec<1>?"(ptr %.2, ptr %.second)
	br label %.3
.5:
	call void @"copy None to Rec<1>?"(ptr %.2, ptr %.second)
	br label %.3
.3:
	ret void
}

define linkonce_odr hidden zeroext i1 @"equal { item: Int53, next: Rec<0>? } and { item: Int64, next: Rec<1>? }"(ptr %.first, ptr %.second) #0 {
	%.2 = load i64, ptr %.first
	%.3 = load i64, ptr %.second
	%.4 = icmp eq i64 %.2, %.3
	br i1 %.4, label %.5, label %.1
.5:
	%.6 = getelementptr inbounds i8, ptr %.first, i64 8
	%.7 = getelementptr inbounds i8, ptr %.second, i64 8
	%.8 = call zeroext i1 @"equal Rec<0>? and Rec<1>?"(ptr %.6, ptr %.7)
	br i1 %.8, label %.9, label %.1
.9:
	ret i1 true
.1:
	ret i1 false
}

define linkonce_odr hidden zeroext i1 @"equal Rec<0> and Rec<1>"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = load ptr, ptr %.second
	%.3 = call zeroext i1 @fa_recursive_equal(ptr %.1, ptr %.2, ptr @"equal { item: Int53, next: Rec<0>? } and { item: Int64, next: Rec<1>? }")
	ret i1 %.3
}

define linkonce_odr hidden zeroext i1 @"equal Rec<0>? and Rec<1>?"(ptr %.first, ptr %.second) #0 {
	%.1 = load i8, ptr %.first
	%.2 = icmp eq i8 %.1, 0
	%.3 = load i8, ptr %.second
	%.4 = icmp eq i8 %.3, 0
	%.5 = and i1 %.2, %.4
	br i1 %.5, label %.6, label %.7
.6:
	%.8 = getelementptr inbounds i8, ptr %.first, i64 8
	%.9 = getelementptr inbounds i8, ptr %.second, i64 8
	%.10 = call zeroext i1 @"equal Rec<0> and Rec<1>"(ptr %.8, ptr %.9)
	ret i1 %.10
.7:
	%.11 = load i8, ptr %.first
	%.12 = icmp eq i8 %.11, 1
	%.13 = load i8, ptr %.second
	%.14 = icmp eq i8 %.13, 1
	%.15 = and i1 %.12, %.14
	br i1 %.15, label %.16, label %.17
.16:
	%.18 = getelementptr inbounds i8, ptr %.first, i64 8
	%.19 = getelementptr inbounds i8, ptr %.second, i64 8
	%.20 = call zeroext i1 @"equal None and None"(ptr %.18, ptr %.19)
	ret i1 %.20
.17:
	ret i1 false
}

define linkonce_odr hidden void @"copy { item: Int64, next: Rec<1>? } to { item: Int64, next: Rec<1>? }"(ptr %.first, ptr %.second) #0 {
	%.1 = load i64, ptr %.first
	store i64 %.1, ptr %.second
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	%.3 = getelementptr inbounds i8, ptr %.second, i64 8
	call void @"copy Rec<1>? to Rec<1>?"(ptr %.2, ptr %.3)
	ret void
}

define linkonce_odr hidden void @"copy Rec<1> to Rec<1>"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = call ptr @fa_allocate(i64 24)
	store ptr %.2, ptr %.second
	call void @fa_recursive_transfer(ptr %.1, ptr %.2, ptr @"copy { item: Int64, next: Rec<1>? } to { item: Int64, next: Rec<1>? }")
	ret void
}

define linkonce_odr hidden void @"copy Rec<1> to Rec<1>?"(ptr %.first, ptr %.second) #0 {
	store i8 0, ptr %.second
	%.1 = getelementptr inbounds i8, ptr %.second, i64 8
	call void @"copy Rec<1> to Rec<1>"(ptr %.first, ptr %.1)
	ret void
}

define linkonce_odr hidden void @"copy Rec<1>? to Rec<1>?"(ptr %.first, ptr %.second) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	call void @"copy Rec<1> to Rec<1>?"(ptr %.2, ptr %.second)
	br label %.3
.5:
	call void @"copy None to Rec<1>?"(ptr %.2, ptr %.second)
	br label %.3
.3:
	ret void
}

define linkonce_odr hidden i64 @"hash { item: Int64, next: Rec<1>? }"(ptr %.first) #0 {
	%".1" = alloca i64, align 8
	store i64 0, ptr %".1"
	%.2 = load i64, ptr %.first
	%.3 = lshr i64 %.2, 0
	%.4 = load i64, ptr %".1"
	%.5 = call i64 @fa_hash_pair(i64 %.4, i64 %.3)
	store i64 %.5, ptr %".1"
	%.6 = getelementptr inbounds i8, ptr %.first, i64 8
	%.7 = call i64 @"hash Rec<1>?"(ptr %.6)
	%.8 = load i64, ptr %".1"
	%.9 = call i64 @fa_hash_pair(i64 %.8, i64 %.7)
	store i64 %.9, ptr %".1"
	%.10 = load i64, ptr %".1"
	ret i64 %.10
}

define linkonce_odr hidden i64 @"hash Rec<1>"(ptr %.first) #0 {
	%".1" = alloca i64, align 8
	store i64 0, ptr %".1"
	%.2 = load ptr, ptr %.first
	%.3 = call i64 @fa_recursive_hash(ptr %.2, ptr @"hash { item: Int64, next: Rec<1>? }")
	store i64 %.3, ptr %".1"
	%.4 = load i64, ptr %".1"
	ret i64 %.4
}

define linkonce_odr hidden i64 @"hash None"(ptr %.first) #0 {
	%".1" = alloca i64, align 8
	store i64 0, ptr %".1"
	%.2 = load i64, ptr %".1"
	ret i64 %.2
}

define linkonce_odr hidden i64 @"hash Rec<1>?"(ptr %.first) #0 {
	%".1" = alloca i64, align 8
	store i64 0, ptr %".1"
	%.2 = load i8, ptr %.first
	%.3 = zext i8 %.2 to i64
	%.4 = load i8, ptr %.first
	%.5 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.4, label %.9 [ i8 0, label %.7 i8 1, label %.8 ]
.9:
	unreachable
.7:
	%.10 = call i64 @"hash Rec<1>"(ptr %.5)
	%.11 = call i64 @fa_hash_pair(i64 %.3, i64 %.10)
	store i64 %.11, ptr %".1"
	br label %.6
.8:
	%.12 = call i64 @"hash None"(ptr %.5)
	%.13 = call i64 @fa_hash_pair(i64 %.3, i64 %.12)
	store i64 %.13, ptr %".1"
	br label %.6
.6:
	%.14 = load i64, ptr %".1"
	ret i64 %.14
}

define linkonce_odr hidden zeroext i1 @"same key { item: Int64, next: Rec<1>? } and { item: Int64, next: Rec<1>? }"(ptr %.first, ptr %.second) #0 {
	%.2 = load i64, ptr %.first
	%.3 = load i64, ptr %.second
	%.4 = icmp eq i64 %.2, %.3
	br i1 %.4, label %.5, label %.1
.5:
	%.6 = getelementptr inbounds i8, ptr %.first, i64 8
	%.7 = getelementptr inbounds i8, ptr %.second, i64 8
	%.8 = call zeroext i1 @"same key Rec<1>? and Rec<1>?"(ptr %.6, ptr %.7)
	br i1 %.8, label %.9, label %.1
.9:
	ret i1 true
.1:
	ret i1 false
}

define linkonce_odr hidden zeroext i1 @"same key Rec<1> and Rec<1>"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = load ptr, ptr %.second
	%.3 = call zeroext i1 @fa_recursive_equal(ptr %.1, ptr %.2, ptr @"same key { item: Int64, next: Rec<1>? } and { item: Int64, next: Rec<1>? }")
	ret i1 %.3
}

define linkonce_odr hidden zeroext i1 @"same key None and None"(ptr %.first, ptr %.second) #0 {
	ret i1 true
}

define linkonce_odr hidden zeroext i1 @"same key Rec<1>? and Rec<1>?"(ptr %.first, ptr %.second) #0 {
	%.1 = load i8, ptr %.first
	%.2 = icmp eq i8 %.1, 0
	%.3 = load i8, ptr %.second
	%.4 = icmp eq i8 %.3, 0
	%.5 = and i1 %.2, %.4
	br i1 %.5, label %.6, label %.7
.6:
	%.8 = getelementptr inbounds i8, ptr %.first, i64 8
	%.9 = getelementptr inbounds i8, ptr %.second, i64 8
	%.10 = call zeroext i1 @"same key Rec<1> and Rec<1>"(ptr %.8, ptr %.9)
	ret i1 %.10
.7:
	%.11 = load i8, ptr %.first
	%.12 = icmp eq i8 %.11, 1
	%.13 = load i8, ptr %.second
	%.14 = icmp eq i8 %.13, 1
	%.15 = and i1 %.12, %.14
	br i1 %.15, label %.16, label %.17
.16:
	%.18 = getelementptr inbounds i8, ptr %.first, i64 8
	%.19 = getelementptr inbounds i8, ptr %.second, i64 8
	%.20 = call zeroext i1 @"same key None and None"(ptr %.18, ptr %.19)
	ret i1 %.20
.17:
	ret i1 false
}

define linkonce_odr hidden void @"release { item: Int64, next: Rec<1>? }"(ptr %.first) #0 {
	%.1 = getelementptr inbounds i8, ptr %.first, i64 8
	call void @"release Rec<1>?"(ptr %.1)
	ret void
}

define linkonce_odr hidden void @"release Rec<1>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @fa_recursive_release(ptr %.1, ptr @"release { item: Int64, next: Rec<1>? }")
	ret void
}

define linkonce_odr hidden void @"release Rec<1>?"(ptr %.first) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	call void @"release Rec<1>"(ptr %.2)
	br label %.3
.5:
	br label %.3
.3:
	ret void
}

define linkonce_odr hidden zeroext i1 @"put Set<Rec<1>?>"(ptr %.first, ptr %.second) #0 {
	%.1 = call i64 @fa_hash_key(ptr %.second, ptr @"hash Rec<1>?")
	%.2 = call i64 @fa_hash_pair(i64 %.1, i64 0)
	%.3 = call i64 @fa_table_find(ptr %.first, ptr %.second, i64 %.2, ptr @"same key Rec<1>? and Rec<1>?")
	%.4 = icmp slt i64 %.3, 0
	br i1 %.4, label %.5, label %.6
.5:
	%.8 = call ptr @fa_table_push(ptr %.first, i64 %.2, i64 16)
	call void @llvm.memcpy.p0.p0.i64(ptr %.8, ptr %.second, i64 16, i1 false)
	br label %.7
.6:
	call void @"release Rec<1>?"(ptr %.second)
	br label %.7
.7:
	ret i1 %.4
}

define linkonce_odr hidden void @"lend { item: Int53, next: Rec<0>? } as { item: Int53 }"(ptr %.first, ptr %.second) #0 {
	%.1 = load i64, ptr %.first
	store i64 %.1, ptr %.second
	ret void
}

define linkonce_odr hidden void @"lend Rec<0> as { item: Int53 }"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	call void @"lend { item: Int53, next: Rec<0>? } as { item: Int53 }"(ptr %.1, ptr %.second)
	ret void
}

define linkonce_odr hidden void @"lend Rec<0> as { item: Int53 }?"(ptr %.first, ptr %.second) #0 {
	store i8 0, ptr %.second
	%.1 = getelementptr inbounds i8, ptr %.second, i64 8
	call void @"lend Rec<0> as { item: Int53 }"(ptr %.first, ptr %.1)
	ret void
}

define linkonce_odr hidden void @"lend None as { item: Int53 }?"(ptr %.first, ptr %.second) #0 {
	store i8 1, ptr %.second
	%.1 = getelementptr inbounds i8, ptr %.second, i64 8
	ret void
}

define linkonce_odr hidden void @"lend Rec<0>? as { item: Int53 }?"(ptr %.first, ptr %.second) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	call void @"lend Rec<0> as { item: Int53 }?"(ptr %.2, ptr %.second)
	br label %.3
.5:
	call void @"lend None as { item: Int53 }?"(ptr %.2, ptr %.second)
	br label %.3
.3:
	ret void
}

define linkonce_odr hidden void @"return { item: Int53 } as { item: Int53, next: Rec<0>? }"(ptr %.first, ptr %.second) #0 {
	%.1 = load i64, ptr %.first
	store i64 %.1, ptr %.second
	ret void
}

define linkonce_odr hidden void @"return { item: Int53 } as Rec<0>"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.second
	call void @fa_recursive_transfer(ptr %.first, ptr %.1, ptr @"return { item: Int53 } as { item: Int53, next: Rec<0>? }")
	ret void
}

define linkonce_odr hidden void @"return { item: Int53 } as Rec<0>?"(ptr %.first, ptr %.second) #0 {
	store i8 0, ptr %.second
	%.1 = getelementptr inbounds i8, ptr %.second, i64 8
	call void @"return { item: Int53 } as Rec<0>"(ptr %.first, ptr %.1)
	ret void
}

define linkonce_odr hidden void @"return None as Rec<0>?"(ptr %.first, ptr %.second) #0 {
	store i8 1, ptr %.second
	%.1 = getelementptr inbounds i8, ptr %.second, i64 8
	ret void
}

define linkonce_odr hidden void @"return { item: Int53 }? as Rec<0>?"(ptr %.first, ptr %.second) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	call void @"return { item: Int53 } as Rec<0>?"(ptr %.2, ptr %.second)
	br label %.3
.5:
	call void @"return None as Rec<0>?"(ptr %.2, ptr %.second)
	br label %.3
.3:
	ret void
}

define linkonce_odr hidden void @"release Set<Rec<1>?>"(ptr %.first) #0 {
	%".3" = alloca i64, align 8
	%.1 = getelementptr inbounds i8, ptr %.first, i64 8
	%.2 = load i64, ptr %.1
	store i64 0, ptr %".3"
	br label %.4
.4:
	%.7 = load i64, ptr %".3"
	%.8 = icmp ult i64 %.7, %.2
	br i1 %.8, label %.5, label %.6
.5:
	%.9 = load ptr, ptr %.first
	%.10 = getelementptr inbounds ptr, ptr %.9, i64 %.7
	%.11 = load ptr, ptr %.10
	call void @"release Rec<1>?"(ptr %.11)
	%.12 = add i64 %.7, 1
	store i64 %.12, ptr %".3"
	br label %.4
.6:
	call void @fa_table_release(ptr %.first)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"list" = alloca { i8, [1 x i64] }, align 8
	%"count" = alloca i64, align 8
	%"more" = alloca i1, align 1
	%".10" = alloca { i8, [1 x i64] }, align 8
	%".15" = alloca i64, align 8
	%"other" = alloca { i8, [1 x i64] }, align 8
	%"same" = alloca i1, align 1
	%".20" = alloca i64, align 8
	%"changed" = alloca i1, align 1
	%"text" = alloca ptr, align 8
	%"size" = alloca i64, align 8
	%"wide" = alloca { i8, [1 x i64] }, align 8
	%".33" = alloca i1, align 1
	%"key" = alloca { i8, [1 x i64] }, align 8
	%"lists" = alloca { ptr, i64, i64, ptr }, align 8
	%".35" = alloca { ptr, i64, i64 }, align 8
	%".43" = alloca i64, align 8
	%".54" = alloca i64, align 8
	%".60" = alloca { i8, [1 x i64] }, align 8
	%".61" = alloca i1, align 1
	store i8 1, ptr %"list"
	store i64 0, ptr %"count"
	br label %.1
.1:
	%.3 = load i64, ptr %"count"
	%.4 = zext i32 200000 to i64
	%.5 = icmp slt i64 %.3, %.4
	store i1 %.5, ptr %"more"
	%.6 = load i1, ptr %"more"
	br i1 %.6, label %.7, label %.8
.7:
	store i8 0, ptr %".10"
	%.11 = getelementptr inbounds i8, ptr %".10", i64 8
	%.12 = call ptr @fa_allocate(i64 24)
	store ptr %.12, ptr %.11
	%.13 = load i64, ptr %"count"
	store i64 %.13, ptr %.12
	%.14 = getelementptr inbounds i8, ptr %.12, i64 8
	call void @llvm.memcpy.p0.p0.i64(ptr %.14, ptr %"list", i64 16, i1 false)
	call void @llvm.memset.p0.i64(ptr %"list", i8 0, i64 16, i1 false)
	call void @"release Rec<0>?"(ptr %"list")
	call void @llvm.memcpy.p0.p0.i64(ptr %"list", ptr %".10", i64 16, i1 false)
	%.16 = load i64, ptr %"count"
	%.17 = zext i8 1 to i64
	%.18 = add i64 %.16, %.17
	store i64 %.18, ptr %".15"
	call void @llvm.memcpy.p0.p0.i64(ptr %"count", ptr %".15", i64 8, i1 false)
	br label %.1
.8:
	br label %.9
.9:
	br label %.2
.2:
	call void @"copy Rec<0>? to Rec<0>?"(ptr %"list", ptr %"other")
	%.19 = call zeroext i1 @"equal Rec<0>? and Rec<0>?"(ptr %"list", ptr %"other")
	store i1 %.19, ptr %"same"
	store i64 0, ptr %".20"
	%.21 = getelementptr inbounds i8, ptr %"other", i64 8
	%.22 = load ptr, ptr %.21
	call void @llvm.memcpy.p0.p0.i64(ptr %.22, ptr %".20", i64 8, i1 false)
	%.23 = call zeroext i1 @"equal Rec<0>? and Rec<0>?"(ptr %"list", ptr %"other")
	store i1 %.23, ptr %"changed"
	call void @"print Rec<0>?"(ptr %"list")
	%.24 = call ptr @fa_printed_text()
	store ptr %.24, ptr %"text"
	%.25 = load ptr, ptr %"text"
	%.26 = getelementptr inbounds i8, ptr %.25, i64 16
	%.27 = load i64, ptr %.26
	store i64 %.27, ptr %"size"
	%.28 = load i1, ptr %"same"
	%.29 = select i1 %.28, ptr @.4, ptr @.5
	call void @fa_print_text(ptr %.29)
	call void @fa_print_literal(ptr @.6, i64 1)
	%.30 = load i1, ptr %"changed"
	%.31 = select i1 %.30, ptr @.4, ptr @.5
	call void @fa_print_text(ptr %.31)
	call void @fa_print_literal(ptr @.6, i64 1)
	%.32 = load i64, ptr %"size"
	call void @fa_print_integer(i64 %.32)
	call void @fa_write_line(i1 zeroext false)
	call void @"copy Rec<0>? to Rec<1>?"(ptr %"list", ptr %"wide")
	%.34 = call zeroext i1 @"equal Rec<0>? and Rec<1>?"(ptr %"list", ptr %"wide")
	store i1 %.34, ptr %".33"
	call void @llvm.memcpy.p0.p0.i64(ptr %"same", ptr %".33", i64 1, i1 false)
	call void @"copy Rec<1>? to Rec<1>?"(ptr %"wide", ptr %"key")
	%.36 = call ptr @fa_allocate_items(i64 2, i64 16)
	store ptr %.36, ptr %".35"
	%.37 = getelementptr inbounds i8, ptr %".35", i64 8
	store i64 2, ptr %.37
	%.38 = getelementptr inbounds i8, ptr %".35", i64 16
	store i64 2, ptr %.38
	%.39 = load ptr, ptr %".35"
	%.40 = getelementptr inbounds { i8, [1 x i64] }, ptr %.39, i64 0
	call void @llvm.memcpy.p0.p0.i64(ptr %.40, ptr %"wide", i64 16, i1 false)
	call void @llvm.memset.p0.i64(ptr %"wide", i8 0, i64 16, i1 false)
	%.41 = load ptr, ptr %".35"
	%.42 = getelementptr inbounds { i8, [1 x i64] }, ptr %.41, i64 1
	call void @llvm.memcpy.p0.p0.i64(ptr %.42, ptr %"key", i64 16, i1 false)
	call void @llvm.memset.p0.i64(ptr %"key", i8 0, i64 16, i1 false)
	call void @llvm.memset.p0.i64(ptr %"lists", i8 0, i64 32, i1 false)
	store i64 0, ptr %".43"
	br label %.44
.44:
	%.47 = load i64, ptr %".43"
	%.48 = icmp ult i64 %.47, 2
	br i1 %.48, label %.45, label %.46
.45:
	%.49 = load ptr, ptr %".35"
	%.50 = getelementptr inbounds { i8, [1 x i64] }, ptr %.49, i64 %.47
	%.51 = call zeroext i1 @"put Set<Rec<1>?>"(ptr %"lists", ptr %.50)
	%.52 = add i64 %.47, 1
	store i64 %.52, ptr %".43"
	br label %.44
.46:
	%.53 = load ptr, ptr %".35"
	call void @fa_release(ptr %.53)
	%.55 = getelementptr inbounds i8, ptr %"lists", i64 8
	%.56 = load i64, ptr %.55
	store i64 %.56, ptr %".54"
	call void @llvm.memcpy.p0.p0.i64(ptr %"count", ptr %".54", i64 8, i1 false)
	%.57 = load i64, ptr %"count"
	call void @fa_print_integer(i64 %.57)
	call void @fa_print_literal(ptr @.6, i64 1)
	%.58 = load i1, ptr %"same"
	%.59 = select i1 %.58, ptr @.4, ptr @.5
	call void @fa_print_text(ptr %.59)
	call void @fa_write_line(i1 zeroext false)
	call void @"lend Rec<0>? as { item: Int53 }?"(ptr %"list", ptr %".60")
	call void @"fa.change"(ptr %".60")
	call void @"return { item: Int53 }? as Rec<0>?"(ptr %".60", ptr %"list")
	%.62 = getelementptr inbounds i8, ptr %"list", i64 8
	%.63 = load ptr, ptr %.62
	%.64 = load i64, ptr %.63
	%.65 = zext i8 5 to i64
	%.66 = icmp sgt i64 %.64, %.65
	store i1 %.66, ptr %".61"
	call void @llvm.memcpy.p0.p0.i64(ptr %"same", ptr %".61", i64 1, i1 false)
	%.67 = load i1, ptr %"same"
	%.68 = select i1 %.67, ptr @.4, ptr @.5
	call void @fa_print_text(ptr %.68)
	call void @fa_write_line(i1 zeroext false)
	call void @"release Set<Rec<1>?>"(ptr %"lists")
	call void @"release Rec<1>?"(ptr %"key")
	call void @"release Rec<1>?"(ptr %"wide")
	%.69 = load ptr, ptr %"text"
	call void @fa_text_release(ptr %.69)
	call void @"release Rec<0>?"(ptr %"other")
	call void @"release Rec<0>?"(ptr %"list")
	ret void
}

define hidden void @"fa.change"(ptr %.argument0) #0 {
	%".1" = alloca i64, align 8
	store i64 6, ptr %".1"
	%.2 = getelementptr inbounds i8, ptr %.argument0, i64 8
	call void @llvm.memcpy.p0.p0.i64(ptr %.2, ptr %".1", i64 8, i1 false)
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
