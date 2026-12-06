local x = { {1}, {2} }
local y = x[1]
local g = function() return y[1] end
print(g())
