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

define linkonce_odr hidden zeroext i1 @"same key { name: String, links: Map<Rec<0>, Rec<0>..%7443154130486759617"(ptr %.first, ptr %.second) #0 {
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
	%.3 = call zeroext i1 @fa_recursive_equal(ptr %.1, ptr %.2, ptr @"same key { name: String, links: Map<Rec<0>, Rec<0>..%7443154130486759617")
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

define linkonce_odr hidden void @"move Rec<0> to Rec<0>?"(ptr %.first, ptr %.second) #0 {
	call void @llvm.memcpy.p0.p0.i64(ptr %.second, ptr %.first, i64 8, i1 false)
	call void @llvm.memset.p0.i64(ptr %.first, i8 0, i64 8, i1 false)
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

define linkonce_odr hidden zeroext i1 @"equal { name: String, links: Map<Rec<0>, Rec<0>?> ..%16086534444327051494"(ptr %.first, ptr %.second) #0 {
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
	%.3 = call zeroext i1 @fa_recursive_equal(ptr %.1, ptr %.2, ptr @"equal { name: String, links: Map<Rec<0>, Rec<0>?> ..%16086534444327051494")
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
	%".19" = alloca { ptr, i64, i64 }, align 8
	%".25" = alloca i64, align 8
	%"b" = alloca ptr, align 8
	%"to_a" = alloca { ptr, ptr }, align 8
	%".39" = alloca { ptr, i64, i64 }, align 8
	%".47" = alloca i64, align 8
	%"first" = alloca ptr, align 8
	%".60" = alloca { ptr, i64, i64 }, align 8
	%".68" = alloca i64, align 8
	%"second" = alloca ptr, align 8
	%"same" = alloca i1, align 1
	%".82" = alloca ptr, align 8
	%".84" = alloca { ptr, i64, i64 }, align 8
	%".92" = alloca i64, align 8
	%"third" = alloca ptr, align 8
	%"changed" = alloca i1, align 1
	%"keys" = alloca { ptr, i64, i64, ptr }, align 8
	%".106" = alloca { ptr, i64, i64 }, align 8
	%".116" = alloca i64, align 8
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
	call void @llvm.memcpy.p0.p0.i64(ptr %.17, ptr %"links", i64 32, i1 false)
	call void @"copy Rec<0> to Rec<0>"(ptr %"a", ptr %"to_none")
	%.18 = getelementptr inbounds i8, ptr %"to_none", i64 8
	store ptr null, ptr %.18
	%.20 = call ptr @"short fa_allocate_items"(i64 1, i64 16)
	store ptr %.20, ptr %".19"
	%.21 = getelementptr inbounds i8, ptr %".19", i64 8
	store i64 1, ptr %.21
	%.22 = getelementptr inbounds i8, ptr %".19", i64 16
	store i64 1, ptr %.22
	%.23 = load ptr, ptr %".19"
	%.24 = getelementptr inbounds { ptr, ptr }, ptr %.23, i64 0
	call void @"copy (Rec<0>, Rec<0>?) to (Rec<0>, Rec<0>?)"(ptr %"to_none", ptr %.24)
	call void @llvm.memset.p0.i64(ptr %"links", i8 0, i64 32, i1 false)
	store i64 0, ptr %".25"
	br label %.26
.26:
	%.29 = load i64, ptr %".25"
	%.30 = icmp ult i64 %.29, 1
	br i1 %.30, label %.27, label %.28
.27:
	%.31 = load ptr, ptr %".19"
	%.32 = getelementptr inbounds { ptr, ptr }, ptr %.31, i64 %.29
	%.33 = call zeroext i1 @"put Map<Rec<0>, Rec<0>?>"(ptr %"links", ptr %.32)
	%.34 = add i64 %.29, 1
	store i64 %.34, ptr %".25"
	br label %.26
.28:
	%.35 = load ptr, ptr %".19"
	call void @"short fa_release"(ptr %.35)
	%.36 = call ptr @fa_allocate(i64 40)
	store ptr %.36, ptr %"b"
	store ptr @.1, ptr %.36
	%.37 = getelementptr inbounds i8, ptr %.36, i64 8
	call void @llvm.memcpy.p0.p0.i64(ptr %.37, ptr %"links", i64 32, i1 false)
	call void @"copy Rec<0> to Rec<0>"(ptr %"b", ptr %"to_a")
	%.38 = getelementptr inbounds i8, ptr %"to_a", i64 8
	call void @"move Rec<0> to Rec<0>?"(ptr %"a", ptr %.38)
	%.40 = call ptr @"short fa_allocate_items"(i64 2, i64 16)
	store ptr %.40, ptr %".39"
	%.41 = getelementptr inbounds i8, ptr %".39", i64 8
	store i64 2, ptr %.41
	%.42 = getelementptr inbounds i8, ptr %".39", i64 16
	store i64 2, ptr %.42
	%.43 = load ptr, ptr %".39"
	%.44 = getelementptr inbounds { ptr, ptr }, ptr %.43, i64 0
	call void @"copy (Rec<0>, Rec<0>?) to (Rec<0>, Rec<0>?)"(ptr %"to_none", ptr %.44)
	%.45 = load ptr, ptr %".39"
	%.46 = getelementptr inbounds { ptr, ptr }, ptr %.45, i64 1
	call void @"copy (Rec<0>, Rec<0>?) to (Rec<0>, Rec<0>?)"(ptr %"to_a", ptr %.46)
	call void @llvm.memset.p0.i64(ptr %"links", i8 0, i64 32, i1 false)
	store i64 0, ptr %".47"
	br label %.48
.48:
	%.51 = load i64, ptr %".47"
	%.52 = icmp ult i64 %.51, 2
	br i1 %.52, label %.49, label %.50
.49:
	%.53 = load ptr, ptr %".39"
	%.54 = getelementptr inbounds { ptr, ptr }, ptr %.53, i64 %.51
	%.55 = call zeroext i1 @"put Map<Rec<0>, Rec<0>?>"(ptr %"links", ptr %.54)
	%.56 = add i64 %.51, 1
	store i64 %.56, ptr %".47"
	br label %.48
.50:
	%.57 = load ptr, ptr %".39"
	call void @"short fa_release"(ptr %.57)
	%.58 = call ptr @fa_allocate(i64 40)
	store ptr %.58, ptr %"first"
	store ptr @.2, ptr %.58
	%.59 = getelementptr inbounds i8, ptr %.58, i64 8
	call void @llvm.memcpy.p0.p0.i64(ptr %.59, ptr %"links", i64 32, i1 false)
	%.61 = call ptr @"short fa_allocate_items"(i64 2, i64 16)
	store ptr %.61, ptr %".60"
	%.62 = getelementptr inbounds i8, ptr %".60", i64 8
	store i64 2, ptr %.62
	%.63 = getelementptr inbounds i8, ptr %".60", i64 16
	store i64 2, ptr %.63
	%.64 = load ptr, ptr %".60"
	%.65 = getelementptr inbounds { ptr, ptr }, ptr %.64, i64 0
	call void @"copy (Rec<0>, Rec<0>?) to (Rec<0>, Rec<0>?)"(ptr %"to_a", ptr %.65)
	%.66 = load ptr, ptr %".60"
	%.67 = getelementptr inbounds { ptr, ptr }, ptr %.66, i64 1
	call void @"copy (Rec<0>, Rec<0>?) to (Rec<0>, Rec<0>?)"(ptr %"to_none", ptr %.67)
	call void @llvm.memset.p0.i64(ptr %"links", i8 0, i64 32, i1 false)
	store i64 0, ptr %".68"
	br label %.69
.69:
	%.72 = load i64, ptr %".68"
	%.73 = icmp ult i64 %.72, 2
	br i1 %.73, label %.70, label %.71
.70:
	%.74 = load ptr, ptr %".60"
	%.75 = getelementptr inbounds { ptr, ptr }, ptr %.74, i64 %.72
	%.76 = call zeroext i1 @"put Map<Rec<0>, Rec<0>?>"(ptr %"links", ptr %.75)
	%.77 = add i64 %.72, 1
	store i64 %.77, ptr %".68"
	br label %.69
.71:
	%.78 = load ptr, ptr %".60"
	call void @"short fa_release"(ptr %.78)
	%.79 = call ptr @fa_allocate(i64 40)
	store ptr %.79, ptr %"second"
	store ptr @.2, ptr %.79
	%.80 = getelementptr inbounds i8, ptr %.79, i64 8
	call void @llvm.memcpy.p0.p0.i64(ptr %.80, ptr %"links", i64 32, i1 false)
	%.81 = call zeroext i1 @"equal Rec<0> and Rec<0>"(ptr %"first", ptr %"second")
	store i1 %.81, ptr %"same"
	call void @"move Rec<0> to Rec<0>?"(ptr %"b", ptr %".82")
	%.83 = getelementptr inbounds i8, ptr %"to_none", i64 8
	call void @"release Rec<0>?"(ptr %.83)
	call void @llvm.memcpy.p0.p0.i64(ptr %.83, ptr %".82", i64 8, i1 false)
	%.85 = call ptr @"short fa_allocate_items"(i64 2, i64 16)
	store ptr %.85, ptr %".84"
	%.86 = getelementptr inbounds i8, ptr %".84", i64 8
	store i64 2, ptr %.86
	%.87 = getelementptr inbounds i8, ptr %".84", i64 16
	store i64 2, ptr %.87
	%.88 = load ptr, ptr %".84"
	%.89 = getelementptr inbounds { ptr, ptr }, ptr %.88, i64 0
	call void @llvm.memcpy.p0.p0.i64(ptr %.89, ptr %"to_none", i64 16, i1 false)
	%.90 = load ptr, ptr %".84"
	%.91 = getelementptr inbounds { ptr, ptr }, ptr %.90, i64 1
	call void @llvm.memcpy.p0.p0.i64(ptr %.91, ptr %"to_a", i64 16, i1 false)
	call void @llvm.memset.p0.i64(ptr %"links", i8 0, i64 32, i1 false)
	store i64 0, ptr %".92"
	br label %.93
.93:
	%.96 = load i64, ptr %".92"
	%.97 = icmp ult i64 %.96, 2
	br i1 %.97, label %.94, label %.95
.94:
	%.98 = load ptr, ptr %".84"
	%.99 = getelementptr inbounds { ptr, ptr }, ptr %.98, i64 %.96
	%.100 = call zeroext i1 @"put Map<Rec<0>, Rec<0>?>"(ptr %"links", ptr %.99)
	%.101 = add i64 %.96, 1
	store i64 %.101, ptr %".92"
	br label %.93
.95:
	%.102 = load ptr, ptr %".84"
	call void @"short fa_release"(ptr %.102)
	%.103 = call ptr @fa_allocate(i64 40)
	store ptr %.103, ptr %"third"
	store ptr @.2, ptr %.103
	%.104 = getelementptr inbounds i8, ptr %.103, i64 8
	call void @llvm.memcpy.p0.p0.i64(ptr %.104, ptr %"links", i64 32, i1 false)
	%.105 = call zeroext i1 @"equal Rec<0> and Rec<0>"(ptr %"first", ptr %"third")
	store i1 %.105, ptr %"changed"
	%.107 = call ptr @"short fa_allocate_items"(i64 3, i64 8)
	store ptr %.107, ptr %".106"
	%.108 = getelementptr inbounds i8, ptr %".106", i64 8
	store i64 3, ptr %.108
	%.109 = getelementptr inbounds i8, ptr %".106", i64 16
	store i64 3, ptr %.109
	%.110 = load ptr, ptr %".106"
	%.111 = getelementptr inbounds ptr, ptr %.110, i64 0
	call void @llvm.memcpy.p0.p0.i64(ptr %.111, ptr %"first", i64 8, i1 false)
	%.112 = load ptr, ptr %".106"
	%.113 = getelementptr inbounds ptr, ptr %.112, i64 1
	call void @llvm.memcpy.p0.p0.i64(ptr %.113, ptr %"second", i64 8, i1 false)
	%.114 = load ptr, ptr %".106"
	%.115 = getelementptr inbounds ptr, ptr %.114, i64 2
	call void @llvm.memcpy.p0.p0.i64(ptr %.115, ptr %"third", i64 8, i1 false)
	call void @llvm.memset.p0.i64(ptr %"keys", i8 0, i64 32, i1 false)
	store i64 0, ptr %".116"
	br label %.117
.117:
	%.120 = load i64, ptr %".116"
	%.121 = icmp ult i64 %.120, 3
	br i1 %.121, label %.118, label %.119
.118:
	%.122 = load ptr, ptr %".106"
	%.123 = getelementptr inbounds ptr, ptr %.122, i64 %.120
	%.124 = call zeroext i1 @"put Set<Rec<0>>"(ptr %"keys", ptr %.123)
	%.125 = add i64 %.120, 1
	store i64 %.125, ptr %".116"
	br label %.117
.119:
	%.126 = load ptr, ptr %".106"
	call void @"short fa_release"(ptr %.126)
	%.127 = getelementptr inbounds i8, ptr %"keys", i64 8
	%.128 = load i64, ptr %.127
	store i64 %.128, ptr %"count"
	%.129 = load i1, ptr %"same"
	%.130 = select i1 %.129, ptr @.3, ptr @.4
	call void @fa_print_text(ptr %.130)
	call void @fa_print_literal(ptr @.5, i64 1)
	%.131 = load i1, ptr %"changed"
	%.132 = select i1 %.131, ptr @.3, ptr @.4
	call void @fa_print_text(ptr %.132)
	call void @fa_print_literal(ptr @.5, i64 1)
	%.133 = load i64, ptr %"count"
	call void @fa_print_integer(i64 %.133)
	call void @fa_write_line(i1 zeroext false)
	call void @"release Set<Rec<0>>"(ptr %"keys")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
