### examples/token

The Rust port of the Go template's `examples/token/main.go`: a minimal
fungible token with init / mint / burn / transfer / change_owner, plus
`balance_of` and `total_supply` reads.

Cargo builds one cdylib per crate, so there is no `./examples` build target
that emits a second wasm the way `go build ./examples/token` does. To try it:

```sh
cp src/lib.rs src/lib.rs.bak
cp examples/token/lib.rs src/lib.rs
./build.sh
# ... and to go back
mv src/lib.rs.bak src/lib.rs
```

State layout matches the Go version (`accs/<addr>/bal`, `supply`, `owner`,
`isInit`, all decimal text), so the two are state-compatible.
