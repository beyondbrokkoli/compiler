local a = { {1}, {1} }
local r = a[1]
local id = function(t) return t end
local f = function(t) t[1] = {0, 7} end
f(id(a))
local z = {9}
print(r[1])
