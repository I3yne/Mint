# Arena composition example

`Enemy` owns replicated `hp`; the `Health` mixin reads it and calls the
host's `SetHp` function to write it. The host write is replication-instrumented;
a component may not write that required replicated field directly. Build with
`mint build examples/arena` and use the generated server class in a game.
