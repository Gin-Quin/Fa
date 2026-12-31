@.0 = private unnamed_addr constant [9 x i8] c"{ item = "
@.1 = private unnamed_addr constant [9 x i8] c", next = "
@.2 = private unnamed_addr constant [2 x i8] c" }"
@.3 = private unnamed_addr constant [4 x i8] c"none"
@.4 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"true" }
@.5 = private unnamed_addr constant { i64, i64, i64, [5 x i8] } { i64 -1, i64 5, i64 5, [5 x i8] c"false" }
@.6 = private unnamed_addr constant [1 x i8] c" "

declare ptr @fa_allocate(i64) nounwind
declare ptr @fa_allocate_items(i64, i64) nounwind
define linkonce_odr hidden ptr @"short fa_allocate_items"(i64 %0, i64 %1) alwaysinline nounwind {
	%skips = icmp eq i64 %0, 0
	br i1 %skips, label %end, label %call
end:
	ret ptr null
call:
	%result = call ptr @fa_allocate_items(i64 %0, i64 %1)
	ret ptr %result
}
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
define linkonce_odr hidden void @"short fa_recursive_release"(ptr %0, ptr %1) alwaysinline nounwind {
	%skips = icmp eq ptr %0, null
	br i1 %skips, label %end, label %call
end:
	ret void
call:
	call void @fa_recursive_release(ptr %0, ptr %1)
	ret void
}
declare void @fa_recursive_transfer(ptr, ptr, ptr) nounwind
declare void @fa_release(ptr) nounwind
define linkonce_odr hidden void @"short fa_release"(ptr %0) alwaysinline nounwind {
	%skips = icmp eq ptr %0, null
	br i1 %skips, label %end, label %call
end:
	ret void
call:
	call void @fa_release(ptr %0)
	ret void
}
declare i64 @fa_table_find(ptr, ptr, i64, ptr) nounwind
declare ptr @fa_table_push(ptr, i64, i64) nounwind
declare void @fa_table_release(ptr) nounwind
define linkonce_odr hidden void @"short fa_table_release"(ptr %0) alwaysinline nounwind {
	%place = getelementptr i8, ptr %0, i64 24
	%index = load ptr, ptr %place
	%skips = icmp eq ptr %index, null
	br i1 %skips, label %end, label %call
end:
	ret void
call:
	call void @fa_table_release(ptr %0)
	ret void
}
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden void @"release { item: Int53, next: Rec<0>? }"(ptr %.first) #0 {
	%.1 = getelementptr inbounds i8, ptr %.first, i64 8
	call void @"release Rec<0>?"(ptr %.1)
	ret void
}

define linkonce_odr hidden void @"release Rec<0>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @"short fa_recursive_release"(ptr %.1, ptr @"release { item: Int53, next: Rec<0>? }")
	ret void
}

define linkonce_odr hidden void @"release Rec<0>?"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = icmp eq ptr %.1, null
	%.3 = zext i1 %.2 to i8
	switch i8 %.3, label %.7 [ i8 0, label %.5 i8 1, label %.6 ]
.7:
	unreachable
.5:
	call void @"release Rec<0>"(ptr %.first)
	br label %.4
.6:
	br label %.4
.4:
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
	%.2 = call ptr @fa_allocate(i64 16)
	store ptr %.2, ptr %.second
	call void @fa_recursive_transfer(ptr %.1, ptr %.2, ptr @"copy { item: Int53, next: Rec<0>? } to { item: Int53, next: Rec<0>? }")
	ret void
}

define linkonce_odr hidden void @"copy Rec<0> to Rec<0>?"(ptr %.first, ptr %.second) #0 {
	call void @"copy Rec<0> to Rec<0>"(ptr %.first, ptr %.second)
	ret void
}

define linkonce_odr hidden void @"copy None to Rec<0>?"(ptr %.first, ptr %.second) #0 {
	store ptr null, ptr %.second
	ret void
}

define linkonce_odr hidden void @"copy Rec<0>? to Rec<0>?"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = icmp eq ptr %.1, null
	%.3 = zext i1 %.2 to i8
	switch i8 %.3, label %.7 [ i8 0, label %.5 i8 1, label %.6 ]
.7:
	unreachable
.5:
	call void @"copy Rec<0> to Rec<0>?"(ptr %.first, ptr %.second)
	br label %.4
.6:
	call void @"copy None to Rec<0>?"(ptr %.first, ptr %.second)
	br label %.4
.4:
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
	%.1 = load ptr, ptr %.first
	%.2 = icmp eq ptr %.1, null
	%.3 = zext i1 %.2 to i8
	%.4 = icmp eq i8 %.3, 0
	%.5 = load ptr, ptr %.second
	%.6 = icmp eq ptr %.5, null
	%.7 = zext i1 %.6 to i8
	%.8 = icmp eq i8 %.7, 0
	%.9 = and i1 %.4, %.8
	br i1 %.9, label %.10, label %.11
.10:
	%.12 = call zeroext i1 @"equal Rec<0> and Rec<0>"(ptr %.first, ptr %.second)
	ret i1 %.12
.11:
	%.13 = load ptr, ptr %.first
	%.14 = icmp eq ptr %.13, null
	%.15 = zext i1 %.14 to i8
	%.16 = icmp eq i8 %.15, 1
	%.17 = load ptr, ptr %.second
	%.18 = icmp eq ptr %.17, null
	%.19 = zext i1 %.18 to i8
	%.20 = icmp eq i8 %.19, 1
	%.21 = and i1 %.16, %.20
	br i1 %.21, label %.22, label %.23
.22:
	%.24 = call zeroext i1 @"equal None and None"(ptr %.first, ptr %.second)
	ret i1 %.24
.23:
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
	%.1 = load ptr, ptr %.first
	%.2 = icmp eq ptr %.1, null
	%.3 = zext i1 %.2 to i8
	switch i8 %.3, label %.7 [ i8 0, label %.5 i8 1, label %.6 ]
.7:
	unreachable
.5:
	call void @"print inside Rec<0>"(ptr %.first)
	br label %.4
.6:
	call void @"print inside None"(ptr %.first)
	br label %.4
.4:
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
	%.1 = load ptr, ptr %.first
	%.2 = icmp eq ptr %.1, null
	%.3 = zext i1 %.2 to i8
	switch i8 %.3, label %.7 [ i8 0, label %.5 i8 1, label %.6 ]
.7:
	unreachable
.5:
	call void @"print Rec<0>"(ptr %.first)
	br label %.4
.6:
	call void @"print None"(ptr %.first)
	br label %.4
.4:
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
	%.2 = call ptr @fa_allocate(i64 16)
	store ptr %.2, ptr %.second
	call void @fa_recursive_transfer(ptr %.1, ptr %.2, ptr @"copy { item: Int53, next: Rec<0>? } to { item: Int64, next: Rec<1>? }")
	ret void
}

define linkonce_odr hidden void @"copy Rec<0> to Rec<1>?"(ptr %.first, ptr %.second) #0 {
	call void @"copy Rec<0> to Rec<1>"(ptr %.first, ptr %.second)
	ret void
}

define linkonce_odr hidden void @"copy None to Rec<1>?"(ptr %.first, ptr %.second) #0 {
	store ptr null, ptr %.second
	ret void
}

define linkonce_odr hidden void @"copy Rec<0>? to Rec<1>?"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = icmp eq ptr %.1, null
	%.3 = zext i1 %.2 to i8
	switch i8 %.3, label %.7 [ i8 0, label %.5 i8 1, label %.6 ]
.7:
	unreachable
.5:
	call void @"copy Rec<0> to Rec<1>?"(ptr %.first, ptr %.second)
	br label %.4
.6:
	call void @"copy None to Rec<1>?"(ptr %.first, ptr %.second)
	br label %.4
.4:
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
	%.1 = load ptr, ptr %.first
	%.2 = icmp eq ptr %.1, null
	%.3 = zext i1 %.2 to i8
	%.4 = icmp eq i8 %.3, 0
	%.5 = load ptr, ptr %.second
	%.6 = icmp eq ptr %.5, null
	%.7 = zext i1 %.6 to i8
	%.8 = icmp eq i8 %.7, 0
	%.9 = and i1 %.4, %.8
	br i1 %.9, label %.10, label %.11
.10:
	%.12 = call zeroext i1 @"equal Rec<0> and Rec<1>"(ptr %.first, ptr %.second)
	ret i1 %.12
.11:
	%.13 = load ptr, ptr %.first
	%.14 = icmp eq ptr %.13, null
	%.15 = zext i1 %.14 to i8
	%.16 = icmp eq i8 %.15, 1
	%.17 = load ptr, ptr %.second
	%.18 = icmp eq ptr %.17, null
	%.19 = zext i1 %.18 to i8
	%.20 = icmp eq i8 %.19, 1
	%.21 = and i1 %.16, %.20
	br i1 %.21, label %.22, label %.23
.22:
	%.24 = call zeroext i1 @"equal None and None"(ptr %.first, ptr %.second)
	ret i1 %.24
.23:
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
	%.2 = call ptr @fa_allocate(i64 16)
	store ptr %.2, ptr %.second
	call void @fa_recursive_transfer(ptr %.1, ptr %.2, ptr @"copy { item: Int64, next: Rec<1>? } to { item: Int64, next: Rec<1>? }")
	ret void
}

define linkonce_odr hidden void @"copy Rec<1> to Rec<1>?"(ptr %.first, ptr %.second) #0 {
	call void @"copy Rec<1> to Rec<1>"(ptr %.first, ptr %.second)
	ret void
}

define linkonce_odr hidden void @"copy Rec<1>? to Rec<1>?"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = icmp eq ptr %.1, null
	%.3 = zext i1 %.2 to i8
	switch i8 %.3, label %.7 [ i8 0, label %.5 i8 1, label %.6 ]
.7:
	unreachable
.5:
	call void @"copy Rec<1> to Rec<1>?"(ptr %.first, ptr %.second)
	br label %.4
.6:
	call void @"copy None to Rec<1>?"(ptr %.first, ptr %.second)
	br label %.4
.4:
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
	%.2 = load ptr, ptr %.first
	%.3 = icmp eq ptr %.2, null
	%.4 = zext i1 %.3 to i8
	%.5 = zext i8 %.4 to i64
	%.6 = load ptr, ptr %.first
	%.7 = icmp eq ptr %.6, null
	%.8 = zext i1 %.7 to i8
	switch i8 %.8, label %.12 [ i8 0, label %.10 i8 1, label %.11 ]
.12:
	unreachable
.10:
	%.13 = call i64 @"hash Rec<1>"(ptr %.first)
	%.14 = call i64 @fa_hash_pair(i64 %.5, i64 %.13)
	store i64 %.14, ptr %".1"
	br label %.9
.11:
	%.15 = call i64 @"hash None"(ptr %.first)
	%.16 = call i64 @fa_hash_pair(i64 %.5, i64 %.15)
	store i64 %.16, ptr %".1"
	br label %.9
.9:
	%.17 = load i64, ptr %".1"
	ret i64 %.17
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
	%.1 = load ptr, ptr %.first
	%.2 = icmp eq ptr %.1, null
	%.3 = zext i1 %.2 to i8
	%.4 = icmp eq i8 %.3, 0
	%.5 = load ptr, ptr %.second
	%.6 = icmp eq ptr %.5, null
	%.7 = zext i1 %.6 to i8
	%.8 = icmp eq i8 %.7, 0
	%.9 = and i1 %.4, %.8
	br i1 %.9, label %.10, label %.11
.10:
	%.12 = call zeroext i1 @"same key Rec<1> and Rec<1>"(ptr %.first, ptr %.second)
	ret i1 %.12
.11:
	%.13 = load ptr, ptr %.first
	%.14 = icmp eq ptr %.13, null
	%.15 = zext i1 %.14 to i8
	%.16 = icmp eq i8 %.15, 1
	%.17 = load ptr, ptr %.second
	%.18 = icmp eq ptr %.17, null
	%.19 = zext i1 %.18 to i8
	%.20 = icmp eq i8 %.19, 1
	%.21 = and i1 %.16, %.20
	br i1 %.21, label %.22, label %.23
.22:
	%.24 = call zeroext i1 @"same key None and None"(ptr %.first, ptr %.second)
	ret i1 %.24
.23:
	ret i1 false
}

define linkonce_odr hidden void @"release { item: Int64, next: Rec<1>? }"(ptr %.first) #0 {
	%.1 = getelementptr inbounds i8, ptr %.first, i64 8
	call void @"release Rec<1>?"(ptr %.1)
	ret void
}

define linkonce_odr hidden void @"release Rec<1>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @"short fa_recursive_release"(ptr %.1, ptr @"release { item: Int64, next: Rec<1>? }")
	ret void
}

define linkonce_odr hidden void @"release Rec<1>?"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = icmp eq ptr %.1, null
	%.3 = zext i1 %.2 to i8
	switch i8 %.3, label %.7 [ i8 0, label %.5 i8 1, label %.6 ]
.7:
	unreachable
.5:
	call void @"release Rec<1>"(ptr %.first)
	br label %.4
.6:
	br label %.4
.4:
	ret void
}

define linkonce_odr hidden zeroext i1 @"put Set<Rec<1>?>"(ptr %.first, ptr %.second) #0 {
	%.1 = call i64 @fa_hash_key(ptr %.second, ptr @"hash Rec<1>?")
	%.2 = call i64 @fa_hash_pair(i64 %.1, i64 0)
	%.3 = call i64 @fa_table_find(ptr %.first, ptr %.second, i64 %.2, ptr @"same key Rec<1>? and Rec<1>?")
	%.4 = icmp slt i64 %.3, 0
	br i1 %.4, label %.5, label %.6
.5:
	%.8 = call ptr @fa_table_push(ptr %.first, i64 %.2, i64 8)
	call void @llvm.memcpy.p0.p0.i64(ptr %.8, ptr %.second, i64 8, i1 false)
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
	%.1 = load ptr, ptr %.first
	%.2 = icmp eq ptr %.1, null
	%.3 = zext i1 %.2 to i8
	switch i8 %.3, label %.7 [ i8 0, label %.5 i8 1, label %.6 ]
.7:
	unreachable
.5:
	call void @"lend Rec<0> as { item: Int53 }?"(ptr %.first, ptr %.second)
	br label %.4
.6:
	call void @"lend None as { item: Int53 }?"(ptr %.first, ptr %.second)
	br label %.4
.4:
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
	call void @"return { item: Int53 } as Rec<0>"(ptr %.first, ptr %.second)
	ret void
}

define linkonce_odr hidden void @"return None as Rec<0>?"(ptr %.first, ptr %.second) #0 {
	store ptr null, ptr %.second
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
	call void @"short fa_table_release"(ptr %.first)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"list" = alloca ptr, align 8
	%"count" = alloca i64, align 8
	%"more" = alloca i1, align 1
	%".10" = alloca ptr, align 8
	%".14" = alloca i64, align 8
	%"other" = alloca ptr, align 8
	%"same" = alloca i1, align 1
	%".19" = alloca i64, align 8
	%"changed" = alloca i1, align 1
	%"text" = alloca ptr, align 8
	%"size" = alloca i64, align 8
	%"wide" = alloca ptr, align 8
	%".31" = alloca i1, align 1
	%"key" = alloca ptr, align 8
	%"lists" = alloca { ptr, i64, i64, ptr }, align 8
	%".33" = alloca { ptr, i64, i64 }, align 8
	%".41" = alloca i64, align 8
	%".52" = alloca i64, align 8
	%".58" = alloca { i8, [1 x i64] }, align 8
	%".59" = alloca i1, align 1
	store ptr null, ptr %"list"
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
	%.11 = call ptr @fa_allocate(i64 16)
	store ptr %.11, ptr %".10"
	%.12 = load i64, ptr %"count"
	store i64 %.12, ptr %.11
	%.13 = getelementptr inbounds i8, ptr %.11, i64 8
	call void @llvm.memcpy.p0.p0.i64(ptr %.13, ptr %"list", i64 8, i1 false)
	call void @llvm.memset.p0.i64(ptr %"list", i8 0, i64 8, i1 false)
	call void @"release Rec<0>?"(ptr %"list")
	call void @llvm.memcpy.p0.p0.i64(ptr %"list", ptr %".10", i64 8, i1 false)
	%.15 = load i64, ptr %"count"
	%.16 = zext i8 1 to i64
	%.17 = add i64 %.15, %.16
	store i64 %.17, ptr %".14"
	call void @llvm.memcpy.p0.p0.i64(ptr %"count", ptr %".14", i64 8, i1 false)
	br label %.1
.8:
	br label %.9
.9:
	br label %.2
.2:
	call void @"copy Rec<0>? to Rec<0>?"(ptr %"list", ptr %"other")
	%.18 = call zeroext i1 @"equal Rec<0>? and Rec<0>?"(ptr %"list", ptr %"other")
	store i1 %.18, ptr %"same"
	store i64 0, ptr %".19"
	%.20 = load ptr, ptr %"other"
	call void @llvm.memcpy.p0.p0.i64(ptr %.20, ptr %".19", i64 8, i1 false)
	%.21 = call zeroext i1 @"equal Rec<0>? and Rec<0>?"(ptr %"list", ptr %"other")
	store i1 %.21, ptr %"changed"
	call void @"print Rec<0>?"(ptr %"list")
	%.22 = call ptr @fa_printed_text()
	store ptr %.22, ptr %"text"
	%.23 = load ptr, ptr %"text"
	%.24 = getelementptr inbounds i8, ptr %.23, i64 16
	%.25 = load i64, ptr %.24
	store i64 %.25, ptr %"size"
	%.26 = load i1, ptr %"same"
	%.27 = select i1 %.26, ptr @.4, ptr @.5
	call void @fa_print_text(ptr %.27)
	call void @fa_print_literal(ptr @.6, i64 1)
	%.28 = load i1, ptr %"changed"
	%.29 = select i1 %.28, ptr @.4, ptr @.5
	call void @fa_print_text(ptr %.29)
	call void @fa_print_literal(ptr @.6, i64 1)
	%.30 = load i64, ptr %"size"
	call void @fa_print_integer(i64 %.30)
	call void @fa_write_line(i1 zeroext false)
	call void @"copy Rec<0>? to Rec<1>?"(ptr %"list", ptr %"wide")
	%.32 = call zeroext i1 @"equal Rec<0>? and Rec<1>?"(ptr %"list", ptr %"wide")
	store i1 %.32, ptr %".31"
	call void @llvm.memcpy.p0.p0.i64(ptr %"same", ptr %".31", i64 1, i1 false)
	call void @"copy Rec<1>? to Rec<1>?"(ptr %"wide", ptr %"key")
	%.34 = call ptr @"short fa_allocate_items"(i64 2, i64 8)
	store ptr %.34, ptr %".33"
	%.35 = getelementptr inbounds i8, ptr %".33", i64 8
	store i64 2, ptr %.35
	%.36 = getelementptr inbounds i8, ptr %".33", i64 16
	store i64 2, ptr %.36
	%.37 = load ptr, ptr %".33"
	%.38 = getelementptr inbounds ptr, ptr %.37, i64 0
	call void @llvm.memcpy.p0.p0.i64(ptr %.38, ptr %"wide", i64 8, i1 false)
	call void @llvm.memset.p0.i64(ptr %"wide", i8 0, i64 8, i1 false)
	%.39 = load ptr, ptr %".33"
	%.40 = getelementptr inbounds ptr, ptr %.39, i64 1
	call void @llvm.memcpy.p0.p0.i64(ptr %.40, ptr %"key", i64 8, i1 false)
	call void @llvm.memset.p0.i64(ptr %"key", i8 0, i64 8, i1 false)
	call void @llvm.memset.p0.i64(ptr %"lists", i8 0, i64 32, i1 false)
	store i64 0, ptr %".41"
	br label %.42
.42:
	%.45 = load i64, ptr %".41"
	%.46 = icmp ult i64 %.45, 2
	br i1 %.46, label %.43, label %.44
.43:
	%.47 = load ptr, ptr %".33"
	%.48 = getelementptr inbounds ptr, ptr %.47, i64 %.45
	%.49 = call zeroext i1 @"put Set<Rec<1>?>"(ptr %"lists", ptr %.48)
	%.50 = add i64 %.45, 1
	store i64 %.50, ptr %".41"
	br label %.42
.44:
	%.51 = load ptr, ptr %".33"
	call void @"short fa_release"(ptr %.51)
	%.53 = getelementptr inbounds i8, ptr %"lists", i64 8
	%.54 = load i64, ptr %.53
	store i64 %.54, ptr %".52"
	call void @llvm.memcpy.p0.p0.i64(ptr %"count", ptr %".52", i64 8, i1 false)
	%.55 = load i64, ptr %"count"
	call void @fa_print_integer(i64 %.55)
	call void @fa_print_literal(ptr @.6, i64 1)
	%.56 = load i1, ptr %"same"
	%.57 = select i1 %.56, ptr @.4, ptr @.5
	call void @fa_print_text(ptr %.57)
	call void @fa_write_line(i1 zeroext false)
	call void @"lend Rec<0>? as { item: Int53 }?"(ptr %"list", ptr %".58")
	call void @"fa.change"(ptr %".58")
	call void @"return { item: Int53 }? as Rec<0>?"(ptr %".58", ptr %"list")
	%.60 = load ptr, ptr %"list"
	%.61 = load i64, ptr %.60
	%.62 = zext i8 5 to i64
	%.63 = icmp sgt i64 %.61, %.62
	store i1 %.63, ptr %".59"
	call void @llvm.memcpy.p0.p0.i64(ptr %"same", ptr %".59", i64 1, i1 false)
	%.64 = load i1, ptr %"same"
	%.65 = select i1 %.64, ptr @.4, ptr @.5
	call void @fa_print_text(ptr %.65)
	call void @fa_write_line(i1 zeroext false)
	call void @"release Set<Rec<1>?>"(ptr %"lists")
	call void @"release Rec<1>?"(ptr %"key")
	call void @"release Rec<1>?"(ptr %"wide")
	%.66 = load ptr, ptr %"text"
	call void @fa_text_release(ptr %.66)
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
