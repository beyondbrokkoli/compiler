-- seal_kill_base_rebind — Card 46's kill × proof matrix, the
-- BaseRebound row (the decl-shadow spelling): a LocalDecl shadowing
-- the claimed base's name mid-loop kills BOTH proofs — the exit
-- seals would resolve the shadow, not the filled table. Measured at
-- f5e4619: default fast=1 seal=0 bseal=0 (the mints survive the
-- kill — only the proofs die; the Reserve target still takes them),
-- --len=run fast=0 seal=0 bseal=0 (no proof, no Stamp promotion —
-- the checked lane). The ASSIGNMENT rebind spelling (`t = {}` under
-- the loop) never reaches this cell: the walker's mutated-name law
-- refuses the plan outright (no reserve, no claim — measured). The
-- default lane keeps the catalogued reserve split (8 vs the Luas'
-- 7).
local t = {}
local i = 0
while i < 8 do
  t[i] = i
  local t = {}
  i = i + 1
end
print(#t)
