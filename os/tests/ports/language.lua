-- What the language does, with nothing that changes from one machine to another.
print(_VERSION, math.type(1), math.type(1.0), math.type("1"))

-- Numbers: integers of 64 bits that wrap, and floats.
print(7 // 2, -7 // 2, 7 % -3, -7 % 3, 7 / 2, 2^10, 7.5 // 2, -7.5 % 2)
print(math.maxinteger + 1 == math.mininteger, math.mininteger // -1, 1 << 63, 1 << 64, -1 >> 60)
print(0x7fffffffffffffff, 0xff.8p1, 1e15, 1e100, 0.1, 1 / 3, 123456789012345678)
print(5 & 3, 5 | 3, 5 ~ 3, ~5, "10" + 5, "0x10" * 2, 10 .. 20)
print(1 / 0, -1 / 0, 0 / 0 ~= 0 / 0, 3 == 3.0, 1 < 1.5, math.ult(1, -1))
print(math.floor(-3.5), math.ceil(-3.5), math.tointeger(3.0), math.tointeger(3.5), math.fmod(-7, 3))
print(string.format("%.14g %.3f %5d|%-5d|%05d %x %X %o %e %g", math.pi, math.exp(1), 42, 42, 42, 255, 255, 8, 12345.678, 1e-10))
print(string.format("%a %q %q %s %10.4s| %c %i %%", 0.5, 1 / 3, "a\n\"b\"\0c", nil, "abcdefgh", 65, 7))
print(math.sin(1), math.cos(1), math.log(10), math.log(8, 2), math.sqrt(2), math.atan(1, 2), math.exp(-1))
print(tonumber("  0x1p4  "), tonumber("1e1"), tonumber("z", 36), tonumber("8", 8), tonumber("1 2"), tonumber(""))

-- Strings and patterns.
print(("hello world"):find("o w"), ("hello"):find("l+"), ("a.b"):find(".", 1, true), ("key = value"):match("^(%w+)%s*=%s*(%w+)$"))
print(("abc"):gsub("%w", "%0%0"), ("hello world"):gsub("o", { o = "0" }), ("x y"):gsub("%a", string.upper))
print(("THE (quick) fox"):find("%((%a+)%)"), ("f(a(b)c)d"):match("%b()"), ("THE fox"):gsub("%f[%a]%a+", string.lower))
print(#"\u{e7}\u{20ac}", "\x41\65\z
       B", ("abc"):rep(3, "-"), ("abc"):reverse(), ("abc"):byte(1, -1))
for w in ("one two  three"):gmatch("%S+") do io.write("[", w, "]") end print()
print(string.pack("<i4 z s1", 100, "hi", "abc"):byte(1, -1))
print(string.unpack("<i4 z s1", string.pack("<i4 z s1", -2, "hi", "abc")))
print(string.unpack("<d >f", string.pack("<d >f", 0.1, 0.5)))
print(utf8.char(97, 231, 8364, 128512), utf8.len("a\u{e7}\u{20ac}"), utf8.codepoint("\u{20ac}", 1), utf8.offset("a\u{e7}b", 3), utf8.len("\xff"))

-- Tables.
local t = { 5, 2, 8, 1, 9, 3 }
table.sort(t) print(table.concat(t, " "))
table.sort(t, function(a, b) return a > b end) print(table.concat(t, " "))
table.insert(t, 1, 0) table.insert(t, 7) print(table.remove(t), table.remove(t, 1), #t, table.unpack(t, 2, 4))
print(select("#", nil, nil), select(-1, 1, 2, 3), table.pack(1, nil, 3).n, next({}), rawlen({ 1, 2 }))
print(table.concat(table.move({ 1, 2, 3 }, 1, 3, 2), ","))
local big = {}
for i = 1, 5000 do big[i] = (i * 7919) % 5003 end
table.sort(big)
for i = 2, #big do assert(big[i - 1] < big[i]) end
print(#big, big[1], big[5000])

-- Closures, goto, varargs, attributes.
local function counter() local n = 0 return function() n = n + 1 return n end end
local c, d = counter(), counter()
print(c(), c(), d(), (function(...) return select("#", ...), ... end)(1, nil, 3))
for i = 1, 3 do
  for j = 1, 3 do
    if j == 2 then goto continue end
    io.write(i, ":", j, " ")
    ::continue::
  end
end
print()
do
  local x <const> = 10
  local y <close> = setmetatable({}, { __close = function(_, e) print("closed", e) end })
  print("open", x)
end

-- Metatables.
local V = {}
V.__index = V
V.__add = function(a, b) return setmetatable({ a[1] + b[1] }, V) end
V.__eq = function(a, b) return a[1] == b[1] end
V.__lt = function(a, b) return a[1] < b[1] end
V.__le = function(a, b) return a[1] <= b[1] end
V.__tostring = function(a) return "V(" .. a[1] .. ")" end
V.__len = function() return 42 end
V.__call = function(self, x) return self[1] * x end
V.__concat = function(a, b) return tostring(a) .. "&" .. tostring(b) end
V.__name = "Vector"
local a, b = setmetatable({ 1 }, V), setmetatable({ 2 }, V)
print(tostring(a + b), a == b, a < b, a >= b, #a, a(10), a .. b)
local log = setmetatable({}, { __newindex = function(s, k, v) rawset(s, k, v * 2) end, __index = function(_, k) return k .. "?" end })
log.x = 21 print(log.x, log.y)

-- Errors.
print(pcall(error, { code = 7 }) == false, select(2, pcall(error, "message", 0)))
print(pcall(function() local x = nil; return x.field end))
print(pcall(function() return 1 + {} end))
print(pcall(function() return #5 end))
print(pcall(function() return 1 < "2" end))
print(pcall(function() return 1 // 0 end))
print(pcall(string.rep, "x", -1))
print(pcall(string.format, "%d", 1.5))
print(select(2, xpcall(function() error("deep") end, function(m) return "handled: " .. m end)))
-- On a small machine the memory ends before the stack may not grow.
local endless = select(2, pcall(function() local function f() return f() + 1 end return f() end))
print(endless:match("stack overflow") ~= nil or endless == "not enough memory")
print(load("x ="))
print(load("return 1 +* 2", "=chunk"))
print(load("local a <const> = 1; a = 2", "=chunk"))
print(load("return ...", "c", "t", {})(1, 2))
print(#string.dump(function() return 1 end) > 10, load(string.dump(function(x) return x * 2 end))(21))

-- Coroutines.
local co = coroutine.wrap(function(x) for i = 1, 3 do x = coroutine.yield(x * i) end return "end" end)
print(co(1), co(2), co(3), co(4))
local dead = coroutine.create(function() error("inside") end)
print(coroutine.resume(dead)) print(coroutine.status(dead), coroutine.resume(dead))
print(coroutine.isyieldable(), pcall(coroutine.yield))
local function primes()
  local function numbers() for i = 2, math.huge do coroutine.yield(i) end end
  local function filter(p, g) return coroutine.wrap(function() for n in g do if n % p ~= 0 then coroutine.yield(n) end end end) end
  return coroutine.wrap(function()
    local g = coroutine.wrap(numbers)
    while true do local p = g() coroutine.yield(p) g = filter(p, g) end
  end)
end
local next_prime = primes()
for _ = 1, 20 do io.write(next_prime(), " ") end print()

-- Memory that nobody holds goes, and says so.
local gone = 0
for i = 1, 200 do setmetatable({}, { __gc = function() gone = gone + 1 end }) end
collectgarbage() collectgarbage()
local weak = setmetatable({}, { __mode = "v" })
weak[1] = {} weak[2] = print
collectgarbage()
print(gone, weak[1], weak[2] == print)
collectgarbage("generational")
local s = 0
for i = 1, 20000 do local x = { i } s = s + #x end
print(s, collectgarbage("incremental"))
