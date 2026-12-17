package test

import (
	"os"
	"testing"

	"vsc-node/lib/test_utils"
	ledgerDb "vsc-node/modules/db/vsc/ledger"
	stateEngine "vsc-node/modules/state-processing"

	"github.com/stretchr/testify/assert"
)

// A real drand Quicknet beacon: the group public key (compressed G2), round
// 5000000's signature (compressed G1), and the message that round signs —
// SHA-256 of the round number in 8 big-endian bytes. Fetched from api.drand.sh,
// chain 52db9ba70e0cc0f6eaf7803dd07447a1f5477735fd3f661792ba94600c84e971.
const (
	quicknetPubkey = "83cf0f2896adee7eb8b5f01fcad3912212c437e0073e911fb90022d3e760183c" +
		"8c4b450b6a0a6c3ac6a5776a2d1064510d1fec758c921cc22b0e17e63aaf4bcb" +
		"5ed66304de9cf809bd274ca73bab4af5a6e9c76a4bc09e76eae8991ef5ece45a"
	round5000000Msg = "a944c631bf5ec94a11363615c3db2dcef9f87d161b50ad75295a459632ac271a"
	round5000000Sig = "a597f735255263bf239b481d8065e0ef91eed416290da51e3ee6f128a9be29b4" +
		"429525552c32fbbdb0dee406743a863b"
	round4999999Msg = "a7f4102cfac597240ccf82bc1e9b77c3ba6f5180267b3577b8b38a6b3142a967"
)

// The probe lives behind the `bls-probe` cargo feature and builds to its OWN
// artifact, because a module that imports crypto.bls_verify_g1 cannot be
// instantiated below consensus 0.21.0 — keeping it out of artifacts/main.wasm
// leaves the template's demo contract deployable on today's networks.
func blsProbeTest(t *testing.T, gateOn bool) *test_utils.ContractTest {
	t.Helper()
	code, err := os.ReadFile("../artifacts/blsprobe.wasm")
	if err != nil {
		t.Skipf("artifacts/blsprobe.wasm is not built: %v\n"+
			"build it with: MAGI_RUST_FEATURES=bls-probe MAGI_RUST_OUT=artifacts/blsprobe.wasm ./build.sh", err)
	}

	ct := test_utils.NewContractTest()
	ct.BlsVerifyG1 = gateOn
	ct.Deposit("hive:someone", 5000, ledgerDb.AssetHive)
	ct.RegisterContract("vscmycontract", "hive:someowner", code)
	ct.IncrementBlocks(10)
	return &ct
}

func callBlsProbe(ct *test_utils.ContractTest, payload string) test_utils.ContractTestCallResult {
	return ct.Call(stateEngine.TxVscCallContract{
		Self: stateEngine.TxSelf{
			TxId:                 "blsprobetxid",
			BlockId:              "abcdef",
			BlockHeight:          1000,
			Index:                0,
			OpIndex:              0,
			Timestamp:            "2025-09-03T00:00:00",
			RequiredAuths:        []string{"hive:someone"},
			RequiredPostingAuths: []string{},
		},
		ContractId: "vscmycontract",
		Action:     "bls_probe",
		// The payload reaches the entrypoint verbatim (as in contract_test.go),
		// so it is the bare "pubkey|msg|sig" string, not a JSON string.
		Payload: []byte(payload),
		RcLimit: 100000,
	})
}

// The wrapper reaches crypto.bls_verify_g1 and the host agrees with the live
// beacon. A wrapper whose host function were missing would not return false —
// the module would not instantiate — so a "true" here proves the whole path:
// the #[link_name], the i32 pointer marshalling, and the host's agreement with
// drand.
func TestBlsProbe_VerifiesARealBeacon(t *testing.T) {
	ct := blsProbeTest(t, true)
	res := callBlsProbe(ct, quicknetPubkey+"|"+round5000000Msg+"|"+round5000000Sig)
	assert.True(t, res.Success, "bls_probe call failed: %s", res.Ret)
	assert.Equal(t, "true", res.Ret, "a real Quicknet beacon did not verify")
}

// The signature is bound to its round: the same signature against another
// round's message is "false", not "true". This is why the SDK wrapper takes a
// message and not a round number — only the contract can say which round it
// meant.
func TestBlsProbe_RejectsTheWrongRound(t *testing.T) {
	ct := blsProbeTest(t, true)
	res := callBlsProbe(ct, quicknetPubkey+"|"+round4999999Msg+"|"+round5000000Sig)
	assert.True(t, res.Success, "bls_probe call failed: %s", res.Ret)
	assert.Equal(t, "false", res.Ret, "a signature verified against the wrong round")
}

// THE DEPLOYMENT CONSTRAINT, made visible: below consensus 0.21.0 the host does
// not offer crypto.bls_verify_g1, and a module importing it does not get an
// error it can handle — it fails to INSTANTIATE, so every entrypoint of the
// contract fails, not just the one that uses BLS. This is why a contract must
// not ship this import until its target network is on 0.21.0, and why the node
// filters the import table by the gate rather than letting the function exist
// unconditionally.
func TestBlsProbe_ModuleDoesNotLoadBelowTheGate(t *testing.T) {
	ct := blsProbeTest(t, false)
	res := callBlsProbe(ct, quicknetPubkey+"|"+round5000000Msg+"|"+round5000000Sig)
	assert.False(t, res.Success, "the module instantiated without crypto.bls_verify_g1 in the host surface")
	assert.Equal(t, "wasm_init_error", string(res.Err), "want an instantiation failure, not a contract-level error")
	assert.Contains(t, res.ErrMsg, "unknown import", "unexpected refusal: %q", res.ErrMsg)
	assert.Empty(t, res.Ret, "a module that did not load returned a value")

	// And the damage is not limited to the entrypoint that uses BLS: the
	// module never loads, so an entrypoint with nothing to do with signatures
	// fails too. That is the whole of the consensus hazard — one unavailable
	// import makes the entire contract unusable on that node while its peers
	// run it normally.
	other := ct.Call(stateEngine.TxVscCallContract{
		Self: stateEngine.TxSelf{
			TxId:          "sdkprobe-below-gate",
			BlockId:       "abcdef",
			BlockHeight:   1000,
			Timestamp:     "2025-09-03T00:00:00",
			RequiredAuths: []string{"hive:someone"},
		},
		ContractId: "vscmycontract",
		Action:     "sdkprobe",
		Payload:    []byte(`""`),
		RcLimit:    100000,
	})
	assert.False(t, other.Success, "an unrelated entrypoint still ran")
	assert.Contains(t, other.ErrMsg, "unknown import")
}
