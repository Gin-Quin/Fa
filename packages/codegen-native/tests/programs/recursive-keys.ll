@.0 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"a" }
@.1 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"b" }
@.2 = private unnamed_addr constant { i64, i64, i64, [1 x i8] } { i64 -1, i64 1, i64 1, [1 x i8] c"c" }
@.3 = private unnamed_addr constant { i64, i64, i64, [4 x i8] } { i64 -1, i64 4, i64 4, [4 x i8] c"true" }
@.4 = private unnamed_addr constant { i64, i64, i64, [5 x i8] } { i64 -1, i64 5, i64 5, [5 x i8] c"false" }
@.5 = private unnamed_addr constant [1 x i8] c" "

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
declare i64 @fa_hash_text(ptr) nounwind
declare void @fa_print_integer(i64) nounwind
declare void @fa_print_literal(ptr, i64) nounwind
declare void @fa_print_text(ptr) nounwind
declare zeroext i1 @fa_recursive_equal(ptr, ptr, ptr) nounwind
declare i64 @fa_recursive_hash(ptr, ptr) nounwind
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
declare void @fa_table_copy(ptr, ptr, i64) nounwind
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
declare ptr @fa_text_copy(ptr) nounwind
declare zeroext i1 @fa_text_equal(ptr, ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define linkonce_odr hidden i64 @"hash None"(ptr %.first) #0 {
	%".1" = alloca i64, align 8
	store i64 0, ptr %".1"
	%.2 = load i64, ptr %".1"
	ret i64 %.2
}

define linkonce_odr hidden i64 @"hash Rec<0>?"(ptr %.first) #0 {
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
	%.13 = call i64 @"hash Rec<0>"(ptr %.first)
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

define linkonce_odr hidden i64 @"hash (Rec<0>, Rec<0>?)"(ptr %.first) #0 {
	%".1" = alloca i64, align 8
	store i64 0, ptr %".1"
	%.2 = call i64 @"hash Rec<0>"(ptr %.first)
	%.3 = load i64, ptr %".1"
	%.4 = call i64 @fa_hash_pair(i64 %.3, i64 %.2)
	store i64 %.4, ptr %".1"
	%.5 = getelementptr inbounds i8, ptr %.first, i64 8
	%.6 = call i64 @"hash Rec<0>?"(ptr %.5)
	%.7 = load i64, ptr %".1"
	%.8 = call i64 @fa_hash_pair(i64 %.7, i64 %.6)
	store i64 %.8, ptr %".1"
	%.9 = load i64, ptr %".1"
	ret i64 %.9
}

define linkonce_odr hidden i64 @"hash Map<Rec<0>, Rec<0>?>"(ptr %.first) #0 {
	%".1" = alloca i64, align 8
	%".4" = alloca i64, align 8
	store i64 0, ptr %".1"
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	%.3 = load i64, ptr %.2
	store i64 0, ptr %".4"
	br label %.5
.5:
	%.8 = load i64, ptr %".4"
	%.9 = icmp ult i64 %.8, %.3
	br i1 %.9, label %.6, label %.7
.6:
	%.10 = load ptr, ptr %.first
	%.11 = getelementptr inbounds ptr, ptr %.10, i64 %.8
	%.12 = load ptr, ptr %.11
	%.13 = call i64 @fa_hash_key(ptr %.12, ptr @"hash (Rec<0>, Rec<0>?)")
	%.14 = call i64 @fa_hash_pair(i64 %.13, i64 0)
	%.15 = load i64, ptr %".1"
	%.16 = add i64 %.15, %.14
	store i64 %.16, ptr %".1"
	%.17 = add i64 %.8, 1
	store i64 %.17, ptr %".4"
	br label %.5
.7:
	%.18 = load i64, ptr %".1"
	ret i64 %.18
}

define linkonce_odr hidden i64 @"hash { name: String, links: Map<Rec<0>, Rec<0>?> }"(ptr %.first) #0 {
	%".1" = alloca i64, align 8
	store i64 0, ptr %".1"
	%.2 = load ptr, ptr %.first
	%.3 = call i64 @fa_hash_text(ptr %.2)
	%.4 = load i64, ptr %".1"
	%.5 = call i64 @fa_hash_pair(i64 %.4, i64 %.3)
	store i64 %.5, ptr %".1"
	%.6 = getelementptr inbounds i8, ptr %.first, i64 8
	%.7 = call i64 @"hash Map<Rec<0>, Rec<0>?>"(ptr %.6)
	%.8 = load i64, ptr %".1"
	%.9 = call i64 @fa_hash_pair(i64 %.8, i64 %.7)
	store i64 %.9, ptr %".1"
	%.10 = load i64, ptr %".1"
	ret i64 %.10
}

define linkonce_odr hidden i64 @"hash Rec<0>"(ptr %.first) #0 {
	%".1" = alloca i64, align 8
	store i64 0, ptr %".1"
	%.2 = load ptr, ptr %.first
	%.3 = call i64 @fa_recursive_hash(ptr %.2, ptr @"hash { name: String, links: Map<Rec<0>, Rec<0>?> }")
	store i64 %.3, ptr %".1"
	%.4 = load i64, ptr %".1"
	ret i64 %.4
}

define linkonce_odr hidden zeroext i1 @"same key None and None"(ptr %.first, ptr %.second) #0 {
	ret i1 true
}

define linkonce_odr hidden zeroext i1 @"same key Rec<0>? and Rec<0>?"(ptr %.first, ptr %.second) #0 {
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
	%.12 = call zeroext i1 @"same key Rec<0> and Rec<0>"(ptr %.first, ptr %.second)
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

define linkonce_odr hidden zeroext i1 @"same key Map<Rec<0>, Rec<0>?> and Map<Rec<0>, Rec<0>?>"(ptr %.first, ptr %.second) #0 {
	%".8" = alloca i64, align 8
	%.1 = getelementptr inbounds i8, ptr %.first, i64 8
	%.2 = load i64, ptr %.1
	%.3 = getelementptr inbounds i8, ptr %.second, i64 8
	%.4 = load i64, ptr %.3
	%.6 = icmp eq i64 %.2, %.4
	br i1 %.6, label %.7, label %.5
.7:
	store i64 0, ptr %".8"
	br label %.9
.9:
	%.12 = load i64, ptr %".8"
	%.13 = icmp ult i64 %.12, %.2
	br i1 %.13, label %.10, label %.11
.10:
	%.14 = load ptr, ptr %.first
	%.15 = getelementptr inbounds ptr, ptr %.14, i64 %.12
	%.16 = load ptr, ptr %.15
	%.17 = call i64 @fa_hash_key(ptr %.16, ptr @"hash Rec<0>")
	%.18 = call i64 @fa_hash_pair(i64 %.17, i64 0)
	%.19 = call i64 @fa_table_find(ptr %.second, ptr %.16, i64 %.18, ptr @"same key Rec<0> and Rec<0>")
	%.20 = icmp sge i64 %.19, 0
	br i1 %.20, label %.21, label %.5
.21:
	%.22 = load ptr, ptr %.second
	%.23 = getelementptr inbounds ptr, ptr %.22, i64 %.19
	%.24 = load ptr, ptr %.23
	%.25 = getelementptr inbounds i8, ptr %.16, i64 8
	%.26 = getelementptr inbounds i8, ptr %.24, i64 8
	%.27 = call zeroext i1 @"same key Rec<0>? and Rec<0>?"(ptr %.25, ptr %.26)
	br i1 %.27, label %.28, label %.5
.28:
	%.29 = add i64 %.12, 1
	store i64 %.29, ptr %".8"
	br label %.9
.11:
	ret i1 true
.5:
	ret i1 false
}

define linkonce_odr hidden zeroext i1 @"same key { name: String, links: Map<Rec<0>, Rec<0>?> } and { name: String, links: Map<Rec<0>, Rec<0>?> }"(ptr %.first, ptr %.second) #0 {
	%.2 = load ptr, ptr %.first
	%.3 = load ptr, ptr %.second
	%.4 = call zeroext i1 @fa_text_equal(ptr %.2, ptr %.3)
	br i1 %.4, label %.5, label %.1
.5:
	%.6 = getelementptr inbounds i8, ptr %.first, i64 8
	%.7 = getelementptr inbounds i8, ptr %.second, i64 8
	%.8 = call zeroext i1 @"same key Map<Rec<0>, Rec<0>?> and Map<Rec<0>, Rec<0>?>"(ptr %.6, ptr %.7)
	br i1 %.8, label %.9, label %.1
.9:
	ret i1 true
.1:
	ret i1 false
}

define linkonce_odr hidden zeroext i1 @"same key Rec<0> and Rec<0>"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = load ptr, ptr %.second
	%.3 = call zeroext i1 @fa_recursive_equal(ptr %.1, ptr %.2, ptr @"same key { name: String, links: Map<Rec<0>, Rec<0>?> } and { name: String, links: Map<Rec<0>, Rec<0>?> }")
	ret i1 %.3
}

define linkonce_odr hidden void @"release Map<Rec<0>, Rec<0>?>"(ptr %.first) #0 {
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
	call void @"release (Rec<0>, Rec<0>?)"(ptr %.11)
	%.12 = add i64 %.7, 1
	store i64 %.12, ptr %".3"
	br label %.4
.6:
	call void @"short fa_table_release"(ptr %.first)
	ret void
}

define linkonce_odr hidden void @"release { name: String, links: Map<Rec<0>, Rec<0>?> }"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @fa_text_release(ptr %.1)
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	call void @"release Map<Rec<0>, Rec<0>?>"(ptr %.2)
	ret void
}

define linkonce_odr hidden void @"release Rec<0>"(ptr %.first) #0 {
	%.1 = load ptr, ptr %.first
	call void @"short fa_recursive_release"(ptr %.1, ptr @"release { name: String, links: Map<Rec<0>, Rec<0>?> }")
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

define linkonce_odr hidden void @"release (Rec<0>, Rec<0>?)"(ptr %.first) #0 {
	call void @"release Rec<0>"(ptr %.first)
	%.1 = getelementptr inbounds i8, ptr %.first, i64 8
	call void @"release Rec<0>?"(ptr %.1)
	ret void
}

define linkonce_odr hidden zeroext i1 @"put Map<Rec<0>, Rec<0>?>"(ptr %.first, ptr %.second) #0 {
	%.1 = call i64 @fa_hash_key(ptr %.second, ptr @"hash Rec<0>")
	%.2 = call i64 @fa_hash_pair(i64 %.1, i64 0)
	%.3 = call i64 @fa_table_find(ptr %.first, ptr %.second, i64 %.2, ptr @"same key Rec<0> and Rec<0>")
	%.4 = icmp slt i64 %.3, 0
	br i1 %.4, label %.5, label %.6
.5:
	%.8 = call ptr @fa_table_push(ptr %.first, i64 %.2, i64 16)
	call void @llvm.memcpy.p0.p0.i64(ptr %.8, ptr %.second, i64 16, i1 false)
	br label %.7
.6:
	%.9 = load ptr, ptr %.first
	%.10 = getelementptr inbounds ptr, ptr %.9, i64 %.3
	%.11 = load ptr, ptr %.10
	call void @"release (Rec<0>, Rec<0>?)"(ptr %.11)
	call void @llvm.memcpy.p0.p0.i64(ptr %.11, ptr %.second, i64 16, i1 false)
	br label %.7
.7:
	ret i1 %.4
}

define linkonce_odr hidden void @"copy { name: String, links: Map<Rec<0>, Rec<0>?> } to { name: String, links: Map<Rec<0>, Rec<0>?> }"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = call ptr @fa_text_copy(ptr %.1)
	store ptr %.2, ptr %.second
	%.3 = getelementptr inbounds i8, ptr %.first, i64 8
	%.4 = getelementptr inbounds i8, ptr %.second, i64 8
	call void @"copy Map<Rec<0>, Rec<0>?> to Map<Rec<0>, Rec<0>?>"(ptr %.3, ptr %.4)
	ret void
}

define linkonce_odr hidden void @"copy Rec<0> to Rec<0>"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = call ptr @fa_allocate(i64 40)
	store ptr %.2, ptr %.second
	call void @fa_recursive_transfer(ptr %.1, ptr %.2, ptr @"copy { name: String, links: Map<Rec<0>, Rec<0>?> } to { name: String, links: Map<Rec<0>, Rec<0>?> }")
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

define linkonce_odr hidden void @"copy (Rec<0>, Rec<0>?) to (Rec<0>, Rec<0>?)"(ptr %.first, ptr %.second) #0 {
	call void @"copy Rec<0> to Rec<0>"(ptr %.first, ptr %.second)
	%.1 = getelementptr inbounds i8, ptr %.first, i64 8
	%.2 = getelementptr inbounds i8, ptr %.second, i64 8
	call void @"copy Rec<0>? to Rec<0>?"(ptr %.1, ptr %.2)
	ret void
}

define linkonce_odr hidden void @"copy Map<Rec<0>, Rec<0>?> to Map<Rec<0>, Rec<0>?>"(ptr %.first, ptr %.second) #0 {
	%".3" = alloca i64, align 8
	call void @fa_table_copy(ptr %.first, ptr %.second, i64 16)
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
	%.12 = load ptr, ptr %.second
	%.13 = getelementptr inbounds ptr, ptr %.12, i64 %.7
	%.14 = load ptr, ptr %.13
	call void @"copy (Rec<0>, Rec<0>?) to (Rec<0>, Rec<0>?)"(ptr %.11, ptr %.14)
	%.15 = add i64 %.7, 1
	store i64 %.15, ptr %".3"
	br label %.4
.6:
	ret void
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

define linkonce_odr hidden zeroext i1 @"equal Map<Rec<0>, Rec<0>?> and Map<Rec<0>, Rec<0>?>"(ptr %.first, ptr %.second) #0 {
	%".8" = alloca i64, align 8
	%.1 = getelementptr inbounds i8, ptr %.first, i64 8
	%.2 = load i64, ptr %.1
	%.3 = getelementptr inbounds i8, ptr %.second, i64 8
	%.4 = load i64, ptr %.3
	%.6 = icmp eq i64 %.2, %.4
	br i1 %.6, label %.7, label %.5
.7:
	store i64 0, ptr %".8"
	br label %.9
.9:
	%.12 = load i64, ptr %".8"
	%.13 = icmp ult i64 %.12, %.2
	br i1 %.13, label %.10, label %.11
.10:
	%.14 = load ptr, ptr %.first
	%.15 = getelementptr inbounds ptr, ptr %.14, i64 %.12
	%.16 = load ptr, ptr %.15
	%.17 = call i64 @fa_hash_key(ptr %.16, ptr @"hash Rec<0>")
	%.18 = call i64 @fa_hash_pair(i64 %.17, i64 0)
	%.19 = call i64 @fa_table_find(ptr %.second, ptr %.16, i64 %.18, ptr @"same key Rec<0> and Rec<0>")
	%.20 = icmp sge i64 %.19, 0
	br i1 %.20, label %.21, label %.5
.21:
	%.22 = load ptr, ptr %.second
	%.23 = getelementptr inbounds ptr, ptr %.22, i64 %.19
	%.24 = load ptr, ptr %.23
	%.25 = getelementptr inbounds i8, ptr %.16, i64 8
	%.26 = getelementptr inbounds i8, ptr %.24, i64 8
	%.27 = call zeroext i1 @"equal Rec<0>? and Rec<0>?"(ptr %.25, ptr %.26)
	br i1 %.27, label %.28, label %.5
.28:
	%.29 = add i64 %.12, 1
	store i64 %.29, ptr %".8"
	br label %.9
.11:
	ret i1 true
.5:
	ret i1 false
}

define linkonce_odr hidden zeroext i1 @"equal { name: String, links: Map<Rec<0>, Rec<0>?> } and { name: String, links: Map<Rec<0>, Rec<0>?> }"(ptr %.first, ptr %.second) #0 {
	%.2 = load ptr, ptr %.first
	%.3 = load ptr, ptr %.second
	%.4 = call zeroext i1 @fa_text_equal(ptr %.2, ptr %.3)
	br i1 %.4, label %.5, label %.1
.5:
	%.6 = getelementptr inbounds i8, ptr %.first, i64 8
	%.7 = getelementptr inbounds i8, ptr %.second, i64 8
	%.8 = call zeroext i1 @"equal Map<Rec<0>, Rec<0>?> and Map<Rec<0>, Rec<0>?>"(ptr %.6, ptr %.7)
	br i1 %.8, label %.9, label %.1
.9:
	ret i1 true
.1:
	ret i1 false
}

define linkonce_odr hidden zeroext i1 @"equal Rec<0> and Rec<0>"(ptr %.first, ptr %.second) #0 {
	%.1 = load ptr, ptr %.first
	%.2 = load ptr, ptr %.second
	%.3 = call zeroext i1 @fa_recursive_equal(ptr %.1, ptr %.2, ptr @"equal { name: String, links: Map<Rec<0>, Rec<0>?> } and { name: String, links: Map<Rec<0>, Rec<0>?> }")
	ret i1 %.3
}

define linkonce_odr hidden zeroext i1 @"put Set<Rec<0>>"(ptr %.first, ptr %.second) #0 {
	%.1 = call i64 @fa_hash_key(ptr %.second, ptr @"hash Rec<0>")
	%.2 = call i64 @fa_hash_pair(i64 %.1, i64 0)
	%.3 = call i64 @fa_table_find(ptr %.first, ptr %.second, i64 %.2, ptr @"same key Rec<0> and Rec<0>")
	%.4 = icmp slt i64 %.3, 0
	br i1 %.4, label %.5, label %.6
.5:
	%.8 = call ptr @fa_table_push(ptr %.first, i64 %.2, i64 8)
	call void @llvm.memcpy.p0.p0.i64(ptr %.8, ptr %.second, i64 8, i1 false)
	br label %.7
.6:
	call void @"release Rec<0>"(ptr %.second)
	br label %.7
.7:
	ret i1 %.4
}

define linkonce_odr hidden void @"release Set<Rec<0>>"(ptr %.first) #0 {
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
	call void @"release Rec<0>"(ptr %.11)
	%.12 = add i64 %.7, 1
	store i64 %.12, ptr %".3"
	br label %.4
.6:
	call void @"short fa_table_release"(ptr %.first)
	ret void
}

define hidden void @"fa.main"() #0 {
	%"links" = alloca { ptr, i64, i64, ptr }, align 8
	%".1" = alloca { ptr, i64, i64 }, align 8
	%".5" = alloca i64, align 8
	%"a" = alloca ptr, align 8
	%"to_none" = alloca { ptr, ptr }, align 8
	%".19" = alloca { ptr, i64, i64, ptr }, align 8
	%".20" = alloca { ptr, i64, i64 }, align 8
	%".26" = alloca i64, align 8
	%"b" = alloca ptr, align 8
	%"to_a" = alloca { ptr, ptr }, align 8
	%".40" = alloca { ptr, i64, i64, ptr }, align 8
	%".41" = alloca { ptr, i64, i64 }, align 8
	%".49" = alloca i64, align 8
	%"first" = alloca ptr, align 8
	%".62" = alloca { ptr, i64, i64, ptr }, align 8
	%".63" = alloca { ptr, i64, i64 }, align 8
	%".71" = alloca i64, align 8
	%"second" = alloca ptr, align 8
	%"same" = alloca i1, align 1
	%".85" = alloca ptr, align 8
	%".87" = alloca { ptr, i64, i64, ptr }, align 8
	%".88" = alloca { ptr, i64, i64 }, align 8
	%".96" = alloca i64, align 8
	%"third" = alloca ptr, align 8
	%"changed" = alloca i1, align 1
	%"keys" = alloca { ptr, i64, i64, ptr }, align 8
	%".110" = alloca { ptr, i64, i64 }, align 8
	%".120" = alloca i64, align 8
	%"count" = alloca i64, align 8
	%.2 = call ptr @"short fa_allocate_items"(i64 0, i64 16)
	store ptr %.2, ptr %".1"
	%.3 = getelementptr inbounds i8, ptr %".1", i64 8
	store i64 0, ptr %.3
	%.4 = getelementptr inbounds i8, ptr %".1", i64 16
	store i64 0, ptr %.4
	call void @llvm.memset.p0.i64(ptr %"links", i8 0, i64 32, i1 false)
	store i64 0, ptr %".5"
	br label %.6
.6:
	%.9 = load i64, ptr %".5"
	%.10 = icmp ult i64 %.9, 0
	br i1 %.10, label %.7, label %.8
.7:
	%.11 = load ptr, ptr %".1"
	%.12 = getelementptr inbounds { ptr, ptr }, ptr %.11, i64 %.9
	%.13 = call zeroext i1 @"put Map<Rec<0>, Rec<0>?>"(ptr %"links", ptr %.12)
	%.14 = add i64 %.9, 1
	store i64 %.14, ptr %".5"
	br label %.6
.8:
	%.15 = load ptr, ptr %".1"
	call void @"short fa_release"(ptr %.15)
	%.16 = call ptr @fa_allocate(i64 40)
	store ptr %.16, ptr %"a"
	store ptr @.0, ptr %.16
	%.17 = getelementptr inbounds i8, ptr %.16, i64 8
	call void @"copy Map<Rec<0>, Rec<0>?> to Map<Rec<0>, Rec<0>?>"(ptr %"links", ptr %.17)
	call void @"copy Rec<0> to Rec<0>"(ptr %"a", ptr %"to_none")
	%.18 = getelementptr inbounds i8, ptr %"to_none", i64 8
	store ptr null, ptr %.18
	%.21 = call ptr @"short fa_allocate_items"(i64 1, i64 16)
	store ptr %.21, ptr %".20"
	%.22 = getelementptr inbounds i8, ptr %".20", i64 8
	store i64 1, ptr %.22
	%.23 = getelementptr inbounds i8, ptr %".20", i64 16
	store i64 1, ptr %.23
	%.24 = load ptr, ptr %".20"
	%.25 = getelementptr inbounds { ptr, ptr }, ptr %.24, i64 0
	call void @"copy (Rec<0>, Rec<0>?) to (Rec<0>, Rec<0>?)"(ptr %"to_none", ptr %.25)
	call void @llvm.memset.p0.i64(ptr %".19", i8 0, i64 32, i1 false)
	store i64 0, ptr %".26"
	br label %.27
.27:
	%.30 = load i64, ptr %".26"
	%.31 = icmp ult i64 %.30, 1
	br i1 %.31, label %.28, label %.29
.28:
	%.32 = load ptr, ptr %".20"
	%.33 = getelementptr inbounds { ptr, ptr }, ptr %.32, i64 %.30
	%.34 = call zeroext i1 @"put Map<Rec<0>, Rec<0>?>"(ptr %".19", ptr %.33)
	%.35 = add i64 %.30, 1
	store i64 %.35, ptr %".26"
	br label %.27
.29:
	%.36 = load ptr, ptr %".20"
	call void @"short fa_release"(ptr %.36)
	call void @"release Map<Rec<0>, Rec<0>?>"(ptr %"links")
	call void @llvm.memcpy.p0.p0.i64(ptr %"links", ptr %".19", i64 32, i1 false)
	%.37 = call ptr @fa_allocate(i64 40)
	store ptr %.37, ptr %"b"
	store ptr @.1, ptr %.37
	%.38 = getelementptr inbounds i8, ptr %.37, i64 8
	call void @"copy Map<Rec<0>, Rec<0>?> to Map<Rec<0>, Rec<0>?>"(ptr %"links", ptr %.38)
	call void @"copy Rec<0> to Rec<0>"(ptr %"b", ptr %"to_a")
	%.39 = getelementptr inbounds i8, ptr %"to_a", i64 8
	call void @"copy Rec<0> to Rec<0>?"(ptr %"a", ptr %.39)
	%.42 = call ptr @"short fa_allocate_items"(i64 2, i64 16)
	store ptr %.42, ptr %".41"
	%.43 = getelementptr inbounds i8, ptr %".41", i64 8
	store i64 2, ptr %.43
	%.44 = getelementptr inbounds i8, ptr %".41", i64 16
	store i64 2, ptr %.44
	%.45 = load ptr, ptr %".41"
	%.46 = getelementptr inbounds { ptr, ptr }, ptr %.45, i64 0
	call void @"copy (Rec<0>, Rec<0>?) to (Rec<0>, Rec<0>?)"(ptr %"to_none", ptr %.46)
	%.47 = load ptr, ptr %".41"
	%.48 = getelementptr inbounds { ptr, ptr }, ptr %.47, i64 1
	call void @"copy (Rec<0>, Rec<0>?) to (Rec<0>, Rec<0>?)"(ptr %"to_a", ptr %.48)
	call void @llvm.memset.p0.i64(ptr %".40", i8 0, i64 32, i1 false)
	store i64 0, ptr %".49"
	br label %.50
.50:
	%.53 = load i64, ptr %".49"
	%.54 = icmp ult i64 %.53, 2
	br i1 %.54, label %.51, label %.52
.51:
	%.55 = load ptr, ptr %".41"
	%.56 = getelementptr inbounds { ptr, ptr }, ptr %.55, i64 %.53
	%.57 = call zeroext i1 @"put Map<Rec<0>, Rec<0>?>"(ptr %".40", ptr %.56)
	%.58 = add i64 %.53, 1
	store i64 %.58, ptr %".49"
	br label %.50
.52:
	%.59 = load ptr, ptr %".41"
	call void @"short fa_release"(ptr %.59)
	call void @"release Map<Rec<0>, Rec<0>?>"(ptr %"links")
	call void @llvm.memcpy.p0.p0.i64(ptr %"links", ptr %".40", i64 32, i1 false)
	%.60 = call ptr @fa_allocate(i64 40)
	store ptr %.60, ptr %"first"
	store ptr @.2, ptr %.60
	%.61 = getelementptr inbounds i8, ptr %.60, i64 8
	call void @"copy Map<Rec<0>, Rec<0>?> to Map<Rec<0>, Rec<0>?>"(ptr %"links", ptr %.61)
	%.64 = call ptr @"short fa_allocate_items"(i64 2, i64 16)
	store ptr %.64, ptr %".63"
	%.65 = getelementptr inbounds i8, ptr %".63", i64 8
	store i64 2, ptr %.65
	%.66 = getelementptr inbounds i8, ptr %".63", i64 16
	store i64 2, ptr %.66
	%.67 = load ptr, ptr %".63"
	%.68 = getelementptr inbounds { ptr, ptr }, ptr %.67, i64 0
	call void @"copy (Rec<0>, Rec<0>?) to (Rec<0>, Rec<0>?)"(ptr %"to_a", ptr %.68)
	%.69 = load ptr, ptr %".63"
	%.70 = getelementptr inbounds { ptr, ptr }, ptr %.69, i64 1
	call void @"copy (Rec<0>, Rec<0>?) to (Rec<0>, Rec<0>?)"(ptr %"to_none", ptr %.70)
	call void @llvm.memset.p0.i64(ptr %".62", i8 0, i64 32, i1 false)
	store i64 0, ptr %".71"
	br label %.72
.72:
	%.75 = load i64, ptr %".71"
	%.76 = icmp ult i64 %.75, 2
	br i1 %.76, label %.73, label %.74
.73:
	%.77 = load ptr, ptr %".63"
	%.78 = getelementptr inbounds { ptr, ptr }, ptr %.77, i64 %.75
	%.79 = call zeroext i1 @"put Map<Rec<0>, Rec<0>?>"(ptr %".62", ptr %.78)
	%.80 = add i64 %.75, 1
	store i64 %.80, ptr %".71"
	br label %.72
.74:
	%.81 = load ptr, ptr %".63"
	call void @"short fa_release"(ptr %.81)
	call void @"release Map<Rec<0>, Rec<0>?>"(ptr %"links")
	call void @llvm.memcpy.p0.p0.i64(ptr %"links", ptr %".62", i64 32, i1 false)
	%.82 = call ptr @fa_allocate(i64 40)
	store ptr %.82, ptr %"second"
	store ptr @.2, ptr %.82
	%.83 = getelementptr inbounds i8, ptr %.82, i64 8
	call void @"copy Map<Rec<0>, Rec<0>?> to Map<Rec<0>, Rec<0>?>"(ptr %"links", ptr %.83)
	%.84 = call zeroext i1 @"equal Rec<0> and Rec<0>"(ptr %"first", ptr %"second")
	store i1 %.84, ptr %"same"
	call void @"copy Rec<0> to Rec<0>?"(ptr %"b", ptr %".85")
	%.86 = getelementptr inbounds i8, ptr %"to_none", i64 8
	call void @"release Rec<0>?"(ptr %.86)
	call void @llvm.memcpy.p0.p0.i64(ptr %.86, ptr %".85", i64 8, i1 false)
	%.89 = call ptr @"short fa_allocate_items"(i64 2, i64 16)
	store ptr %.89, ptr %".88"
	%.90 = getelementptr inbounds i8, ptr %".88", i64 8
	store i64 2, ptr %.90
	%.91 = getelementptr inbounds i8, ptr %".88", i64 16
	store i64 2, ptr %.91
	%.92 = load ptr, ptr %".88"
	%.93 = getelementptr inbounds { ptr, ptr }, ptr %.92, i64 0
	call void @"copy (Rec<0>, Rec<0>?) to (Rec<0>, Rec<0>?)"(ptr %"to_none", ptr %.93)
	%.94 = load ptr, ptr %".88"
	%.95 = getelementptr inbounds { ptr, ptr }, ptr %.94, i64 1
	call void @"copy (Rec<0>, Rec<0>?) to (Rec<0>, Rec<0>?)"(ptr %"to_a", ptr %.95)
	call void @llvm.memset.p0.i64(ptr %".87", i8 0, i64 32, i1 false)
	store i64 0, ptr %".96"
	br label %.97
.97:
	%.100 = load i64, ptr %".96"
	%.101 = icmp ult i64 %.100, 2
	br i1 %.101, label %.98, label %.99
.98:
	%.102 = load ptr, ptr %".88"
	%.103 = getelementptr inbounds { ptr, ptr }, ptr %.102, i64 %.100
	%.104 = call zeroext i1 @"put Map<Rec<0>, Rec<0>?>"(ptr %".87", ptr %.103)
	%.105 = add i64 %.100, 1
	store i64 %.105, ptr %".96"
	br label %.97
.99:
	%.106 = load ptr, ptr %".88"
	call void @"short fa_release"(ptr %.106)
	call void @"release Map<Rec<0>, Rec<0>?>"(ptr %"links")
	call void @llvm.memcpy.p0.p0.i64(ptr %"links", ptr %".87", i64 32, i1 false)
	%.107 = call ptr @fa_allocate(i64 40)
	store ptr %.107, ptr %"third"
	store ptr @.2, ptr %.107
	%.108 = getelementptr inbounds i8, ptr %.107, i64 8
	call void @"copy Map<Rec<0>, Rec<0>?> to Map<Rec<0>, Rec<0>?>"(ptr %"links", ptr %.108)
	%.109 = call zeroext i1 @"equal Rec<0> and Rec<0>"(ptr %"first", ptr %"third")
	store i1 %.109, ptr %"changed"
	%.111 = call ptr @"short fa_allocate_items"(i64 3, i64 8)
	store ptr %.111, ptr %".110"
	%.112 = getelementptr inbounds i8, ptr %".110", i64 8
	store i64 3, ptr %.112
	%.113 = getelementptr inbounds i8, ptr %".110", i64 16
	store i64 3, ptr %.113
	%.114 = load ptr, ptr %".110"
	%.115 = getelementptr inbounds ptr, ptr %.114, i64 0
	call void @"copy Rec<0> to Rec<0>"(ptr %"first", ptr %.115)
	%.116 = load ptr, ptr %".110"
	%.117 = getelementptr inbounds ptr, ptr %.116, i64 1
	call void @"copy Rec<0> to Rec<0>"(ptr %"second", ptr %.117)
	%.118 = load ptr, ptr %".110"
	%.119 = getelementptr inbounds ptr, ptr %.118, i64 2
	call void @"copy Rec<0> to Rec<0>"(ptr %"third", ptr %.119)
	call void @llvm.memset.p0.i64(ptr %"keys", i8 0, i64 32, i1 false)
	store i64 0, ptr %".120"
	br label %.121
.121:
	%.124 = load i64, ptr %".120"
	%.125 = icmp ult i64 %.124, 3
	br i1 %.125, label %.122, label %.123
.122:
	%.126 = load ptr, ptr %".110"
	%.127 = getelementptr inbounds ptr, ptr %.126, i64 %.124
	%.128 = call zeroext i1 @"put Set<Rec<0>>"(ptr %"keys", ptr %.127)
	%.129 = add i64 %.124, 1
	store i64 %.129, ptr %".120"
	br label %.121
.123:
	%.130 = load ptr, ptr %".110"
	call void @"short fa_release"(ptr %.130)
	%.131 = getelementptr inbounds i8, ptr %"keys", i64 8
	%.132 = load i64, ptr %.131
	store i64 %.132, ptr %"count"
	%.133 = load i1, ptr %"same"
	%.134 = select i1 %.133, ptr @.3, ptr @.4
	call void @fa_print_text(ptr %.134)
	call void @fa_print_literal(ptr @.5, i64 1)
	%.135 = load i1, ptr %"changed"
	%.136 = select i1 %.135, ptr @.3, ptr @.4
	call void @fa_print_text(ptr %.136)
	call void @fa_print_literal(ptr @.5, i64 1)
	%.137 = load i64, ptr %"count"
	call void @fa_print_integer(i64 %.137)
	call void @fa_write_line(i1 zeroext false)
	call void @"release Set<Rec<0>>"(ptr %"keys")
	call void @"release Rec<0>"(ptr %"third")
	call void @"release Rec<0>"(ptr %"second")
	call void @"release Rec<0>"(ptr %"first")
	call void @"release (Rec<0>, Rec<0>?)"(ptr %"to_a")
	call void @"release Rec<0>"(ptr %"b")
	call void @"release (Rec<0>, Rec<0>?)"(ptr %"to_none")
	call void @"release Rec<0>"(ptr %"a")
	call void @"release Map<Rec<0>, Rec<0>?>"(ptr %"links")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
