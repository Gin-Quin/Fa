#!/usr/bin/env python3
"""Prints a Fa file of <count> functions of one shape, to time `fa check` against the count.

many-functions.py <count> length|push|add
  length: reads the length of an array parameter into a `let` (the slow shape)
  push:   pushes to a `mutates` array parameter
  add:    adds a constant to an integer parameter"""
import sys

count, shape = int(sys.argv[1]), sys.argv[2]
for index in range(count):
	if shape == "length":
		print(f"function read{index} = (value: Array<Integer>): Integer => {{\n\tlet size = value.length\n\tsize\n}}\n")
	elif shape == "push":
		print(f"function read{index} = (value: Array<Integer>): Integer mutates value => {{\n\tvalue.push({index})\n\t{index}\n}}\n")
	else:
		print(f"function read{index} = (value: Integer): Integer => value + {index}\n")
if shape == "add":
	print('console.log("{read0(1)}")')
else:
	print('mutable values = [1]\nconsole.log("{read0(values)}")')
