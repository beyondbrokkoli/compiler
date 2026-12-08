-- Card 8 (S16) residual — TWO arm-gated stores to the same key. The
-- sole-store guard counts gated stores (fn_key_stores is
-- arm-depth-blind), so the keep plans for neither: a second store
-- would displace the first store's value — a row nobody holds — and
-- the slot keep would spare and detach exactly that orphan (the leak
-- param_displace_double_store's guard exists to prevent). The
-- may-displace policy never refuses (the both-skip spelling of this
-- program is correct and clean), so the firing side stays under the
-- net: the released-row fatal on every lane, deterministic under
-- Card 2's quarantine. The unconditional spelling of the same shape
-- refuses (param_displace_double_store) because its stores are
-- recorded displacements and the hazard is provable; the gated one
-- cannot refuse without false-refusing the skip spelling. A finer
-- lowering (keep the first store, plain the second) needs
-- execution-order facts in the planner and is deferred to the lead.
local a = { {0, 0, 0, 3, 4} }
local r = a[0]
local f = function(t)
  if t[0][3] < t[0][4] then t[0] = {0, 7} end
  if t[0][3] < t[0][4] then t[0] = {8, 9} end
end
f(a)
print(r[0])
