local a = { {1}, {1} }
local f = function(t)
  local old = t[1]
  t[1] = {0, 7}
  return old
end
local r = f(a)
local z = {9}
print(r[1])
