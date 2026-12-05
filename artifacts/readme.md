### Artifacts

Contains compiled *.wasm files for contract deployment or testing.

`main.wasm` here is the **wasm-opt'd** artifact — that is the one you deploy
and the one the tests load. The raw `cargo build` output under
`target/wasm32-unknown-unknown/release/` is NOT deployable: the node's
admission guard refuses it. See the repo readme.
