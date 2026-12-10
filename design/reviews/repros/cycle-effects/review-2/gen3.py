# a chain f0 .. f(k-1): f(i) calls f(i+1) and f(i-1); the effect is in f0,
# after its call of f1, so it reaches f(i) only through i back edges
import sys
k=int(sys.argv[1])
out=["mutable total = 0","function bump = (): Integer mutates total => {\n\ttotal += 1\n\ttotal\n}"]
for i in range(k):
    calls=[]
    if i+1<k: calls.append(f"f{i+1}(n - 1)")
    if i>0: calls.append(f"f{i-1}(n - 1)")
    if i==0: calls.append("bump()")
    out.append(f"function f{i} = (n: Integer): Integer => if n == 0 {{ 0 }} else {{ {' + '.join(calls)} }}")
for i in range(k):
    out.append(f"function caller{i} = (): Integer => {{\n\tlet value = f{i}(3) -- error: EFF001\n\tvalue\n}}")
print("\n".join(out))
