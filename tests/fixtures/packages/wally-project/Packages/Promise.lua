-- Link file in the layout Wally's installer writes (UpliftGames/wally, ref main,
-- src/installation.rs, root-to-package, same index):
--   return require(script.Parent._Index["<scope>_<name>@<version>"]["<name>"])
-- Hand-made for this fixture; not produced by `wally install`.
return require(script.Parent._Index["evaera_promise@2.0.1"].promise)
