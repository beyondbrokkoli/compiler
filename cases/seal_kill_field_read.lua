-- seal_kill_field_read — Card 46's kill × proof matrix, the
-- FieldRead row: a mid-loop Field read of the claimed base kills the
-- len seal (the read's key is the str lane's ghost key, outside the
-- guard-offset algebra Card 33's exactness spare speaks) and is
-- TOLERATED by the border proof (a read observes len, never border —
-- Card 32's law). Measured at f5e4619 (the cell's witness):
-- default fast=1 seal=0 bseal=0, --len=run fast=1 seal=0 bseal=1 —
-- the seal is gone while the proof (and its Stamp promotion and
-- border seal) stand, which is the asymmetry this pin freezes. A
-- field STORE to the base would be a different cell entirely (the
-- write ledger's sole_writer face). The default lane keeps the
-- catalogued reserve split (8 vs the Luas' 7).
local t = {}
local i = 0
while i < 8 do
  t[i] = i
  local y = t.x
  i = i + 1
end
print(#t)
