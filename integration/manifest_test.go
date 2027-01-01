// This test is overlaid into Meshine's userd_test package by test-meshine.sh.
package userd_test

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"testing"

	"github.com/stretchr/testify/require"
	"github.com/xconnio/deskconn/internal/common"
	"github.com/xconnio/deskconn/internal/userd"
	"github.com/xconnio/xconn/bindings/go"
)

func TestRuntimeBundles(t *testing.T) {
	callee, caller := setupManager(t)
	daemon := userd.NewDeskconn(false, t.TempDir())
	require.NoError(t, daemon.Register(callee))
	for _, item := range []struct{ screen, alias string }{
		{"volume", "audio"}, {"directory", "files"}, {"sensor", "sensor"}, {"processes", "processes"},
	} {
		id := "runtime-" + item.screen
		screen, err := os.ReadFile(filepath.Join(os.Getenv("EXAMPLES"), item.screen+".yaml"))
		require.NoError(t, err)
		manifest := fmt.Sprintf(`app: {id: %s, name: Demo}
api: {key_exchange: com.deskconn.example.key.exchange}
entry_screen: main
screens: [main.yaml]
uses: {%s: io.meshine.%s/1}
`, id, item.alias, item.alias)
		files := map[string]string{"app.yaml": manifest, "main.yaml": "id: main\n" + string(screen)}
		require.NoError(t, registerManifest(caller, files))
		var resolved map[string]any
		decode(t, caller.Call(common.ProcedureManifestGet).Args(id).Send(), &resolved)
		data, err := json.Marshal(resolved)
		require.NoError(t, err)
		require.NoError(t, os.WriteFile(filepath.Join(os.Getenv("BUNDLES"), id+".json"), data, 0600))
		if item.screen == "processes" {
			recordProcessSamples(t, caller)
		}
		require.NoError(t, setApp(caller, id, false))
		require.ErrorContains(t, caller.Call(common.ProcedureManifestGet).Args(id).Send().Err, "disabled")
	}

}

func recordProcessSamples(t *testing.T, caller *xconn.Session) {
	t.Helper()
	// Read through the daemon's encrypted API. Do not persist process details.
	type sample struct {
		Total  int  `json:"total"`
		Online bool `json:"online"`
		Stale  bool `json:"stale"`
	}
	var samples []sample
	for _, enabled := range []bool{true, false, true} {
		require.NoError(t, setApp(caller, "resource-monitor", enabled))
		var page struct {
			Total int `json:"total"`
		}
		err := appCall(caller, common.ProcedureProcessList, common.ProcessListArgs{Limit: 1}, &page)
		if enabled {
			require.NoError(t, err)
			require.Positive(t, page.Total)
		} else {
			require.Error(t, err)
		}
		samples = append(samples, sample{Total: page.Total, Online: err == nil, Stale: err != nil})
	}
	data, err := json.Marshal(samples)
	require.NoError(t, err)
	require.NoError(t, os.WriteFile(filepath.Join(os.Getenv("BUNDLES"), "processes.samples"), data, 0600))
}
