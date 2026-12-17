local t = {}
for i=1,100 do t[i] = 101-i end
table.sort(t)
assert(t[100] == 100)
local function fib(n)
  if n < 2 then return n end
  return fib(n-1) + fib(n-2)
end
assert(fib(12) == 144)
assert(string.format("%.3f", math.sqrt(2)) == "1.414")
assert(os.date("!%Y-%m-%d", 0) == "1970-01-01")
assert(string.match("rustcc=42", "%d+") == "42")
assert(not pcall(function() error("caught") end))
print(_VERSION .. " workload OK")
