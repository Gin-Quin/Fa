// Render the same reachable blocks as generate.ts. One compilation unit per
// module in C, one package in Go (imports cannot form a cycle), modules in Rust/Zig.
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

import { type GeneratedModule, ringNames } from "./generate.ts";

export const languages = ["rust", "c", "go", "zig"] as const;

function extras(m: GeneratedModule, render: (i: number) => string) {
	return Array.from({ length: m.fields }, (_, i) => render(i)).join("");
}

function dependencies(m: GeneratedModule) {
	return [...new Set(m.blocks.flatMap((b) => b.calls.map((c) => c.name)))];
}

function rust(m: GeneratedModule) {
	return `pub struct Item { id:i64, weight:i64, label:String,${extras(m, (i) => ` extra${i}:i64,`)} }
impl Item { pub fn score(&self)->i64 { self.id * ${m.factor} + self.weight } }
enum Shape { Circle(i64), Square(i64), Empty }
enum Level { Low, Middle, High }
enum Failure<'a> { Missing(&'a str), Invalid }
${m.base ? `const BASE:i64 = ${m.base}; const TABLE:i64 = BASE * BASE;` : ""}
pub fn make(x:i64)->Item {
    Item { id:x, weight:x % ${m.weight}, label:format!("${m.name}-{x}"),${extras(m, (i) => ` extra${i}:${i},`)} }
}
${m.blocks
	.map(
		({ a, b, calls, modulus }, k) => `
fn area${k}(s:Shape)->i64 {
    match s { Shape::Circle(r)=>r*r*${a}, Shape::Square(s)=>s*s, Shape::Empty=>0 }
}
fn total${k}(items:&[Item])->i64 {
    let mut total=0;
    for item in items { total += item.weight % ${b * 7}; }
    total
}
fn lookup${k}<'a,'b>(key:&'a str, items:&'b [Item])->Result<&'b Item, Failure<'a>> {
    for item in items { if item.label==key { return Ok(item); } }
    Err(Failure::Missing(key))
}
fn safe${k}(key:&str, items:&[Item])->i64 {
    lookup${k}(key,items).map_or(-1, |item| item.weight)
}
fn first_or${k}<T:Copy>(values:&[T], fallback:T)->T { values.first().copied().unwrap_or(fallback) }
fn level${k}(v:i64)->Level {
    if v<${b} {Level::Low} else if v<${b * 10} {Level::Middle} else {Level::High}
}
pub fn compute${k}(x:i64)->i64 {
    let items = [make(x), make(x+${a}), make(x%${b})];
    let shape = if x%2==0 { Shape::Circle(x%${b}) } else { Shape::Square(x%${a}) };
    let mut r = total${k}(&items)+area${k}(shape)+safe${k}(&format!("${m.name}-{x}"),&items)+first_or${k}(&[x],0);
${calls
	.map(
		(c) => `    r += crate::${c.name}::compute${c.rank}(x%${c.modulus})%1000;
    r += crate::${c.name}::make(x).score()%100;`,
	)
	.join("\n")}
    ${m.base ? "r += TABLE;" : ""}
    r += match level${k}(r) { Level::Low=>1, Level::Middle=>2, Level::High=> -3 };
    ${!k && m.ring ? `r += crate::${m.ring}::call(x%5);` : ""}
    r % ${modulus}
}`,
	)
	.join("\n")}
pub fn run(x:i64)->i64 { ${m.blocks.map((_, k) => `compute${k}(x)`).join(" + ")} }
`;
}

function cHeader(m: GeneratedModule) {
	const n = m.name;
	return `typedef struct { long long id, weight; char label[48];${extras(m, (i) => ` long long extra${i};`)} } ${n}_item;
${n}_item ${n}_make(long long);
long long ${n}_score(${n}_item);
long long ${n}_run(long long);
${m.blocks.map((_, k) => `long long ${n}_compute${k}(long long);`).join("\n")}
`;
}

function c(m: GeneratedModule) {
	const n = m.name;
	return `#include <stdio.h>
#include <string.h>
#include "${n}.h"
${dependencies(m)
	.map((d) => `#include "${d}.h"`)
	.join("\n")}
${m.ring ? `long long ${m.ring}(long long);` : ""}
typedef long long Int;
typedef ${n}_item Item;
typedef struct { enum { Circle, Square, Empty } kind; union { Int radius, side; }; } Shape;
typedef enum { Low, Middle, High } Level;
typedef struct { const Item *value; const char *missing; } Lookup;
${m.base ? `enum { Base = ${m.base}, Table = Base * Base };` : ""}
Int ${n}_score(Item item) { return item.id * ${m.factor} + item.weight; }
Item ${n}_make(Int x) {
    Item item = { .id=x, .weight=x%${m.weight},${extras(m, (i) => ` .extra${i}=${i},`)} };
    snprintf(item.label, sizeof item.label, "${n}-%lld", x);
    return item;
}
${m.blocks
	.map(
		({ a, b, calls, modulus }, k) => `
static Int area${k}(Shape s) {
    switch(s.kind) {
        case Circle: return s.radius*s.radius*${a};
        case Square: return s.side*s.side;
        default: return 0;
    }
}
static Int total${k}(const Item *items, int count) {
    Int total=0;
    for (int i=0;i<count;i++) total+=items[i].weight%${b * 7};
    return total;
}
static Lookup lookup${k}(const char *key,const Item *items,int count) {
    for (int i=0;i<count;i++) if (!strcmp(items[i].label,key)) return (Lookup){.value=&items[i]};
    return (Lookup){.missing=key};
}
static Int safe${k}(const char *key,const Item *items,int count) {
    Lookup found=lookup${k}(key,items,count);
    return found.value ? found.value->weight : -1;
}
#define firstOr${k}(values,count,fallback) ((count) ? (values)[0] : (fallback))
static Level level${k}(Int v) { return v<${b} ? Low : v<${b * 10} ? Middle : High; }
Int ${n}_compute${k}(Int x) {
    Item items[] = { ${n}_make(x), ${n}_make(x+${a}), ${n}_make(x%${b}) };
    Shape s = x%2==0 ? (Shape){Circle,.radius=x%${b}} : (Shape){Square,.side=x%${a}};
    char key[48];
    snprintf(key,sizeof key,"${n}-%lld",x);
    Int r=total${k}(items,3)+area${k}(s)+safe${k}(key,items,3)+firstOr${k}(&x,1,0);
${calls
	.map(
		(c) => `    r += ${c.name}_compute${c.rank}(x%${c.modulus})%1000;
    r += ${c.name}_score(${c.name}_make(x))%100;`,
	)
	.join("\n")}
    ${m.base ? "r += Table;" : ""}
    switch(level${k}(r)) { case Low:r++;break; case Middle:r+=2;break; case High:r-=3; }
    ${!k && m.ring ? `r += ${m.ring}(x%5);` : ""}
    return r%${modulus};
}`,
	)
	.join("\n")}
Int ${n}_run(Int x) { return ${m.blocks.map((_, k) => `${n}_compute${k}(x)`).join(" + ")}; }
`;
}

function go(m: GeneratedModule) {
	const n = m.name;
	return `package main
import "strconv"
type ${n}Item struct { id, weight int64; label string;${extras(m, (i) => ` extra${i} int64;`)} }
func (item ${n}Item) score() int64 { return item.id*${m.factor}+item.weight }
type ${n}Shape struct { kind int; size int64 }
type ${n}Level int
const ( ${n}Low ${n}Level = iota; ${n}Middle; ${n}High )
type ${n}Missing struct { key string }
${
	m.base
		? `const ${n}Base = ${m.base}
const ${n}Table = ${n}Base * ${n}Base`
		: ""
}
func ${n}Make(x int64) ${n}Item {
    return ${n}Item{id:x,weight:x%${m.weight},label:"${n}-"+strconv.FormatInt(x,10),${extras(m, (i) => ` extra${i}:${i},`)}}
}
${m.blocks
	.map(
		({ a, b, calls, modulus }, k) => `
func ${n}Area${k}(s ${n}Shape) int64 {
    switch s.kind { case 0: return s.size*s.size*${a}; case 1:return s.size*s.size; default:return 0 }
}
func ${n}Total${k}(items []${n}Item) int64 {
    var total int64
    for _,item := range items { total += item.weight%${b * 7} }
    return total
}
func ${n}Lookup${k}(key string,items []${n}Item) (${n}Item,*${n}Missing) {
    for _,item := range items { if item.label==key { return item,nil } }
    return ${n}Item{},&${n}Missing{key}
}
func ${n}Safe${k}(key string,items []${n}Item) int64 {
    item,err := ${n}Lookup${k}(key,items)
    if err!=nil { return -1 }
    return item.weight
}
func ${n}FirstOr${k}[T any](values []T,fallback T) T {
    if len(values)>0 { return values[0] }
    return fallback
}
func ${n}Level${k}(v int64) ${n}Level {
    if v<${b} { return ${n}Low }
    if v<${b * 10} { return ${n}Middle }
    return ${n}High
}
func ${n}Compute${k}(x int64) int64 {
    items := []${n}Item{${n}Make(x),${n}Make(x+${a}),${n}Make(x%${b})}
    var shape ${n}Shape
    if x%2==0 { shape=${n}Shape{0,x%${b}} } else { shape=${n}Shape{1,x%${a}} }
    r := ${n}Total${k}(items)+${n}Area${k}(shape)+${n}Safe${k}("${n}-"+strconv.FormatInt(x,10),items)+${n}FirstOr${k}([]int64{x},0)
${calls
	.map(
		(c) => `    r += ${c.name}Compute${c.rank}(x%${c.modulus})%1000
    r += ${c.name}Make(x).score()%100`,
	)
	.join("\n")}
    ${m.base ? `r += ${n}Table` : ""}
    switch ${n}Level${k}(r) { case ${n}Low:r++; case ${n}Middle:r+=2; case ${n}High:r-=3 }
    ${!k && m.ring ? `r += ${m.ring}(x%5)` : ""}
    return r%${modulus}
}`,
	)
	.join("\n")}
func ${n}Run(x int64) int64 { return ${m.blocks.map((_, k) => `${n}Compute${k}(x)`).join(" + ")} }
`;
}

function zig(m: GeneratedModule) {
	return `const std = @import("std");
${dependencies(m)
	.map((d) => `const ${d} = @import("${d}.zig");`)
	.join("\n")}
const Item = struct {
    id:i64, weight:i64, label:[48]u8,${extras(m, (i) => ` extra${i}:i64,`)}
    pub fn score(self:Item) i64 { return self.id * ${m.factor} + self.weight; }
};
const Shape = union(enum) { circle:i64, square:i64, empty };
const Level = enum { low, middle, high };
const Failure = error{Missing,Invalid};
${m.base ? `const base = ${m.base}; const table = base * base;` : ""}
fn label(x:i64) [48]u8 {
    var buf = std.mem.zeroes([48]u8);
    _ = std.fmt.bufPrint(&buf,"${m.name}-{d}",.{x}) catch unreachable;
    return buf;
}
pub fn make(x:i64) Item {
    return .{.id=x,.weight=@mod(x,${m.weight}),.label=label(x),${extras(m, (i) => ` .extra${i}=${i},`)}};
}
${m.blocks
	.map(
		({ a, b, calls, modulus }, k) => `
fn area${k}(s:Shape) i64 {
    return switch(s) { .circle=>|r| r*r*${a}, .square=>|v| v*v, .empty=>0 };
}
fn total${k}(items:[]const Item) i64 {
    var sum:i64 = 0;
    for (items) |item| sum += @mod(item.weight,${b * 7});
    return sum;
}
fn lookup${k}(key:[]const u8,items:[]const Item) Failure!Item {
    for (items) |item| { if (std.mem.eql(u8,&item.label,key)) return item; }
    return error.Missing;
}
fn safe${k}(key:[]const u8,items:[]const Item) i64 {
    return (lookup${k}(key,items) catch return -1).weight;
}
fn firstOr${k}(comptime T:type,values:[]const T,fallback:T) T {
    return if (values.len>0) values[0] else fallback;
}
fn level${k}(v:i64) Level {
    return if (v<${b}) .low else if (v<${b * 10}) .middle else .high;
}
pub fn compute${k}(x:i64) i64 {
    const items = [_]Item{make(x),make(x+${a}),make(@mod(x,${b}))};
    const shape:Shape = if (@mod(x,2)==0) .{.circle=@mod(x,${b})} else .{.square=@mod(x,${a})};
    var r = total${k}(&items)+area${k}(shape)+safe${k}(&label(x),&items)+firstOr${k}(i64,&.{x},0);
${calls
	.map(
		(c) => `    r += @mod(${c.name}.compute${c.rank}(@mod(x,${c.modulus})),1000);
    r += @mod(${c.name}.make(x).score(),100);`,
	)
	.join("\n")}
    ${m.base ? "r += table;" : ""}
    r += switch(level${k}(r)) { .low=>@as(i64,1), .middle=>@as(i64,2), .high=>@as(i64,-3) };
    ${!k && m.ring ? `r += @import("${m.ring}.zig").call(@mod(x,5));` : ""}
    return @mod(r,${modulus});
}`,
	)
	.join("\n")}
pub fn run(x:i64) i64 { return ${m.blocks.map((_, k) => `compute${k}(x)`).join(" + ")}; }
`;
}

function entry(modules: GeneratedModule[]) {
	const lines = (f: (name: string, index: number) => string) =>
		modules.map((m) => f(m.name, m.index)).join("\n");
	return {
		rust: `#![allow(dead_code,non_snake_case)]
${lines((n) => `mod ${n};`)}
${ringNames.map((n) => `mod ${n};`).join("\n")}
fn main() {
    let mut total:i64=0;
${lines((n, i) => `    total += ${n}::run(${i})%1000;`)}
    println!("{total}");
}`,
		c: `#include <stdio.h>
${lines((n) => `long long ${n}_run(long long);`)}
int main(void) {
    long long total=0;
${lines((n, i) => `    total += ${n}_run(${i})%1000;`)}
    printf("%lld\\n",total);
}`,
		go: `package main
import "fmt"
func main() {
    var total int64
${lines((n, i) => `    total += ${n}Run(${i})%1000`)}
    fmt.Println(total)
}`,
		zig: `const std = @import("std");
pub fn main(init:std.process.Init) !void {
    var total:i64 = 0;
${lines((n, i) => `    total += @mod(@import("${n}.zig").run(${i}),1000);`)}
    var buf:[48]u8 = undefined;
    try std.Io.File.stdout().writeStreamingAll(init.io,try std.fmt.bufPrint(&buf,"{d}\\n",.{total}));
}`,
	};
}

const hello = {
	rust: 'fn main() { println!("Hello, world!"); }',
	c: '#include <stdio.h>\nint main(void) { puts("Hello, world!"); }',
	go: 'package main\nimport "fmt"\nfunc main() { fmt.Println("Hello, world!") }',
	zig: `const std = @import("std");
pub fn main(init: std.process.Init) !void {
    try std.Io.File.stdout().writeStreamingAll(init.io, "Hello, world!\\n");
}`,
};

export function nativeSources(root: string, modules: GeneratedModule[]) {
	const main = modules.length ? entry(modules) : hello;
	const render = { rust, c, go, zig };
	for (const language of languages) {
		const directory = join(root, language);
		mkdirSync(directory, { recursive: true });
		const ext = language === "rust" ? "rs" : language;
		const write = (name: string, text: string) =>
			writeFileSync(join(directory, `${name}.${ext}`), text + "\n");
		write("main", main[language]);
		if (!modules.length) continue;
		for (const m of modules) {
			write(m.name, render[language](m));
			if (language === "c") writeFileSync(join(directory, m.name + ".h"), cHeader(m));
		}
		ringNames.forEach((name, i) => {
			const next = ringNames[(i + 1) % ringNames.length];
			write(
				name,
				{
					rust: `pub fn call(x:i64)->i64 { if x<=0 {0} else {crate::${next}::call(x-1)+${i + 1}} }`,
					c: `long long ${next}(long long);
long long ${name}(long long x) { return x<=0 ? 0 : ${next}(x-1)+${i + 1}; }`,
					go: `package main
func ${name}(x int64) int64 { if x<=0 { return 0 }; return ${next}(x-1)+${i + 1} }`,
					zig: `pub fn call(x:i64) i64 { return if (x<=0) 0 else @import("${next}.zig").call(x-1)+${i + 1}; }`,
				}[language],
			);
		});
	}
}
