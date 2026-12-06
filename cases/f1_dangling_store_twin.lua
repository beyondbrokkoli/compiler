local a = { {0, 0, 0, 3, 4}, {0, 0, 0, 3, 4} }
local r = a[1]
local f = function(t) if t[1][3] < t[1][4] then t[1] = {0, 7} end end
f(a)
local z = {9}
r[1] = 42
print(z[1])
