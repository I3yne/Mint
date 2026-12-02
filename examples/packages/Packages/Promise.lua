-- Link file in the layout `wally install` writes for a same-index dependency
-- (UpliftGames/wally, ref main, src/installation.rs):
--   return require(script.Parent._Index["<scope>_<name>@<version>"]["<name>"])
-- Hand-made for this example; not produced by `wally install`.
return require(script.Parent._Index["evaera_promise@2.0.1"].promise)
