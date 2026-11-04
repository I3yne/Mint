-- Lune 0.10.5 requires an uncached module via a yielding async callback; that
-- cannot yield inside a metamethod. Preload the real modules for this test.
local preloadedScore = require('./out/shared/common/ScoreCard')
local preloadedChild = require('./out/server/server/ServerChild')
local preloadedChecker = require('./out/client/client/ClientChecker')
local shared = require('./out/shared/Classes')
local server = require('./out/server/Classes')
local client = require('./out/client/Classes')
assert(rawget(server, 'ServerChild') == nil)
local child = server.ServerChild
assert(rawget(server, 'ServerChild') == child)
assert(child == preloadedChild and child.new():Get() == 6)
assert(server.ScoreCard == preloadedScore and server.ScoreCard == shared.ScoreCard and client.ScoreCard == shared.ScoreCard)
assert(client.ClientChecker == preloadedChecker and server.ClientChecker == nil)
assert(shared.ServerChild == nil and shared.ClientChecker == nil)
print('lazy registry runtime check passed')
