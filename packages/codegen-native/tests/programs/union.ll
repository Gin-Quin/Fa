declare void @fa_print_integer(i64) nounwind
declare ptr @fa_text_copy(ptr) nounwind
declare void @fa_text_release(ptr) nounwind
declare void @fa_write_line(i1 zeroext) nounwind

define internal void @"copy Int8 to Int53 | String | None"(ptr %.first, ptr %.second) #0 {
	store i8 0, ptr %.second
	%.1 = getelementptr inbounds i8, ptr %.second, i64 8
	%.2 = load i8, ptr %.first
	%.3 = sext i8 %.2 to i64
	store i64 %.3, ptr %.1
	ret void
}

define internal void @"copy String to Int53 | String | None"(ptr %.first, ptr %.second) #0 {
	store i8 1, ptr %.second
	%.1 = getelementptr inbounds i8, ptr %.second, i64 8
	%.2 = load ptr, ptr %.first
	%.3 = call ptr @fa_text_copy(ptr %.2)
	store ptr %.3, ptr %.1
	ret void
}

define internal void @"copy Int8 | String to Int53 | String | None"(ptr %.first, ptr %.second) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	call void @"copy Int8 to Int53 | String | None"(ptr %.2, ptr %.second)
	br label %.3
.5:
	call void @"copy String to Int53 | String | None"(ptr %.2, ptr %.second)
	br label %.3
.3:
	ret void
}

define internal void @"copy Int53 | String | None to Int53"(ptr %.first, ptr %.second) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.7 [ i8 0, label %.4 i8 1, label %.5 i8 2, label %.6 ]
.7:
	unreachable
.4:
	%.8 = load i64, ptr %.2
	store i64 %.8, ptr %.second
	br label %.3
.5:
	unreachable
.6:
	unreachable
.3:
	ret void
}

define internal void @"release Int53 | String | None"(ptr %.first) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.7 [ i8 0, label %.4 i8 1, label %.5 i8 2, label %.6 ]
.7:
	unreachable
.4:
	br label %.3
.5:
	%.8 = load ptr, ptr %.2
	call void @fa_text_release(ptr %.8)
	br label %.3
.6:
	br label %.3
.3:
	ret void
}

define internal void @"release Int8 | String"(ptr %.first) #0 {
	%.1 = load i8, ptr %.first
	%.2 = getelementptr inbounds i8, ptr %.first, i64 8
	switch i8 %.1, label %.6 [ i8 0, label %.4 i8 1, label %.5 ]
.6:
	unreachable
.4:
	br label %.3
.5:
	%.7 = load ptr, ptr %.2
	call void @fa_text_release(ptr %.7)
	br label %.3
.3:
	ret void
}

define internal void @"fa.main"() #0 {
	%"value" = alloca { i8, [1 x i64] }, align 8
	%"wider" = alloca { i8, [1 x i64] }, align 8
	%"%0" = alloca i1, align 1
	%"%1" = alloca i64, align 8
	store i8 0, ptr %"value"
	%.1 = getelementptr inbounds i8, ptr %"value", i64 8
	store i8 3, ptr %.1
	call void @"copy Int8 | String to Int53 | String | None"(ptr %"value", ptr %"wider")
	%.2 = load i8, ptr %"wider"
	%.3 = icmp eq i8 %.2, 0
	store i1 %.3, ptr %"%0"
	%.4 = load i1, ptr %"%0"
	br i1 %.4, label %.5, label %.6
.5:
	call void @"copy Int53 | String | None to Int53"(ptr %"wider", ptr %"%1")
	%.8 = load i64, ptr %"%1"
	call void @fa_print_integer(i64 %.8)
	call void @fa_write_line(i1 zeroext false)
	br label %.7
.6:
	br label %.7
.7:
	call void @"release Int53 | String | None"(ptr %"wider")
	call void @"release Int8 | String"(ptr %"value")
	ret void
}

define i32 @fa_entry() #0 {
	call void @"fa.main"()
	ret i32 0
}

attributes #0 = { nounwind "probe-stack"="inline-asm" }
