package test

import (
	"encoding/json"
	"os"
	"strings"
	"testing"

	"vsc-node/lib/test_utils"
	ledgerDb "vsc-node/modules/db/vsc/ledger"
	stateEngine "vsc-node/modules/state-processing"

	"github.com/stretchr/testify/assert"
	"github.com/stretchr/testify/require"
)

// wasmPath is the wasm-opt'd artifact — the one that is actually deployable.
// Override with RUST_WASM to test a different build.
func wasmPath() string {
	if p := os.Getenv("RUST_WASM"); p != "" {
		return p
	}
	return "../artifacts/main.wasm"
}

func newTest(t *testing.T) test_utils.ContractTest {
	t.Helper()
	code, err := os.ReadFile(wasmPath())
	require.NoError(t, err, "run ./build.sh first")

	ct := test_utils.NewContractTest()
	ct.Deposit("hive:someone", 5000, ledgerDb.AssetHive)
	ct.Deposit("hive:someone", 5000, ledgerDb.AssetHbd)
	ct.RegisterContract("vscmycontract", "hive:someowner", code)
	// The env's block.height comes from the harness's own block counter, not
	// from TxSelf, and starts at 0. sdkprobe asserts block.height > 0 to
	// prove the env really came from the host, so advance it.
	ct.IncrementBlocks(10)
	return ct
}

func txSelf() stateEngine.TxSelf {
	return stateEngine.TxSelf{
		TxId:    "sometxid",
		BlockId: "abcdef",
		// A real call always has a non-zero height; sdkprobe asserts
		// block.height > 0 to prove the env really came from the host.
		BlockHeight:          1000,
		Index:                69,
		OpIndex:              0,
		Timestamp:            "2025-09-03T00:00:00",
		RequiredAuths:        []string{"hive:someone"},
		RequiredPostingAuths: []string{},
	}
}

func call(ct *test_utils.ContractTest, action, payload string) test_utils.ContractTestCallResult {
	return ct.Call(stateEngine.TxVscCallContract{
		Self:       txSelf(),
		ContractId: "vscmycontract",
		Action:     action,
		Payload:    json.RawMessage([]byte(payload)),
		RcLimit:    20000,
	})
}

// TestEntrypoint is the minimum proof: a string crosses into the guest and
// comes back out. NOTE the payload is passed RAW here — the ContractTest
// harness does not json-unquote it the way the production path does
// (contract_test_utils.go:305 vs transactions.go), which is why the contract
// normalises with unquote().
func TestEntrypoint(t *testing.T) {
	ct := newTest(t)
	res := call(&ct, "entrypoint", `abc`)
	assert.True(t, res.Success, "ret=%s err=%v", res.Ret, res.Err)
	assert.Equal(t, "abc", res.Ret)
}

// TestSdkProbe exercises the host functions, so a wrapper whose host function
// is missing shows up here rather than in production. A missing import makes
// the module fail to INSTANTIATE, so this failing usually means the SDK is
// ahead of the node, not that the logic is wrong.
func TestSdkProbe(t *testing.T) {
	ct := newTest(t)
	res := call(&ct, "sdkprobe", `{}`)
	require.True(t, res.Success, "ret=%s err=%v", res.Ret, res.Err)

	parts := strings.Split(res.Ret, "|")
	require.Len(t, parts, 5, "ret=%s", res.Ret)

	// keccak256("abc") known-answer
	assert.Equal(t,
		"4e03657aea45a94fc7d47ba826c8d667c0d1e6e33a64a036ec44f58fa12d6c45",
		parts[0])
	// system.verify_address classifies a hive account as a user address
	assert.Equal(t, "user:hive", parts[1])
	// db round trip through the u64 helpers
	assert.Equal(t, "4096", parts[2])
	// ephem_db round trip
	assert.Equal(t, "ok", parts[3])
	// system.get_env returned a usable env (DOTTED keys)
	assert.Equal(t, "env_ok=true", parts[4])
}

// TestCounterPersists proves state survives across separate calls.
func TestCounterPersists(t *testing.T) {
	ct := newTest(t)

	res := call(&ct, "bump_counter", `7`)
	require.True(t, res.Success, "ret=%s err=%v", res.Ret, res.Err)
	assert.Equal(t, "7", res.Ret)

	res = call(&ct, "bump_counter", `5`)
	require.True(t, res.Success, "ret=%s err=%v", res.Ret, res.Err)
	assert.Equal(t, "12", res.Ret)

	res = call(&ct, "read_counter", `{}`)
	require.True(t, res.Success, "ret=%s err=%v", res.Ret, res.Err)
	assert.Equal(t, "12", res.Ret)
}

// TestAbort proves the env.abort path reaches the host.
func TestAbort(t *testing.T) {
	ct := newTest(t)
	res := call(&ct, "abort_me", `boom`)
	assert.False(t, res.Success)
	t.Logf("abort: err=%q errmsg=%q ret=%q", string(res.Err), res.ErrMsg, res.Ret)
	assert.Equal(t, "runtime_abort", string(res.Err))
}

// TestRevert proves env.revert reaches the host carrying the contract's own
// error symbol, which the runtime passes through verbatim
// (runtime_ipc/wasm.go:367-380).
func TestRevert(t *testing.T) {
	ct := newTest(t)
	res := call(&ct, "revert_me", `nope`)
	assert.False(t, res.Success)
	assert.Equal(t, "contract_error", string(res.Err))
}

// TestAllocIsReserved guards the node's entrypoint denylist: `alloc` is
// exported for the HOST to call, and must not be reachable as a user action
// (pentest finding F30).
func TestAllocIsReserved(t *testing.T) {
	ct := newTest(t)
	res := call(&ct, "alloc", `16`)
	assert.False(t, res.Success)
	t.Logf("alloc: err=%q errmsg=%q ret=%q", string(res.Err), res.ErrMsg, res.Ret)
	assert.Contains(t, res.ErrMsg+res.Ret, "reserved")
}

// TestWhoami shows the typed env accessors resolve the dotted keys.
func TestWhoami(t *testing.T) {
	ct := newTest(t)
	res := call(&ct, "whoami", `{}`)
	require.True(t, res.Success, "ret=%s err=%v", res.Ret, res.Err)
	t.Logf("whoami -> %s", res.Ret)
	assert.Contains(t, res.Ret, "contract=vscmycontract")
	assert.Contains(t, res.Ret, "owner=hive:someowner")
}
