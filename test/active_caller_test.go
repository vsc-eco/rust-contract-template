package test

import (
	"encoding/json"
	"testing"

	"vsc-node/lib/test_utils"
	stateEngine "vsc-node/modules/state-processing"

	"github.com/stretchr/testify/assert"
)

// TestActiveCallerRefusesPostingOnly is the regression test for the trap that
// Env::require_active_caller exists to close.
//
// Since go-vsc-node f351a775 (2025-10-08) the node resolves `msg.caller` from
// required_posting_auths when there is no active auth, so a posting-only
// transaction reaches the contract with a valid-looking caller. A contract that
// authorizes on `caller()` alone therefore accepts the low-value key users hand
// to every dApp. require_active_caller must refuse it.
//
// Both directions are asserted: the posting-only call must FAIL and the active
// call must still SUCCEED, because a check that refused everything would pass a
// one-sided test. The failure REASON is asserted too, so the test cannot pass
// because the call broke for some unrelated reason.
func TestActiveCallerRefusesPostingOnly(t *testing.T) {
	callAs := func(ct *test_utils.ContractTest, label string, auths, posting []string) test_utils.ContractTestCallResult {
		self := txSelf()
		self.TxId = "authprobe-" + label
		self.RequiredAuths = auths
		self.RequiredPostingAuths = posting
		return ct.Call(stateEngine.TxVscCallContract{
			Self:       self,
			ContractId: "vscmycontract",
			Action:     "authprobe",
			Payload:    json.RawMessage([]byte(`""`)),
			RcLimit:    20000,
		})
	}

	ct := newTest(t)
	active := callAs(&ct, "active", []string{"hive:someone"}, []string{})
	assert.True(t, active.Success,
		"an ACTIVE-authority call must be accepted, got: %s", active.ErrMsg)
	assert.Equal(t, "hive:someone", active.Ret,
		"the active call should return the caller")

	ct2 := newTest(t)
	posting := callAs(&ct2, "posting", []string{}, []string{"hive:someone"})
	assert.False(t, posting.Success,
		"a POSTING-only call must be refused, but it was accepted and returned: %s", posting.Ret)
	assert.Contains(t, posting.ErrMsg, "active authority required",
		"the posting-only call failed, but not because of the authority check: %s", posting.ErrMsg)
}
