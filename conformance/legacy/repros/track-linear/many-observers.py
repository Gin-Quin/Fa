# Prints a program where many observers read one source: N top-level `watch`
# blocks read `shared`, then each runs again after its change. Natively the
# rerun and the release cost N * N / 2 comparisons (`unsubscribe` scans the
# source's whole `observers`). Usage: python3 many-observers.py 10000 > many.fa
import sys

count = int(sys.argv[1]) if len(sys.argv) > 1 else 10000
print("state shared = 1")
for _ in range(count):
	print("watch {\n\tconsole.log(shared)\n}")
print("shared = 2\nawait Task.yield()")
