// This test is overlaid into Meshine's userd_test package by test-meshine.sh.
package userd_test

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"testing"
	"time"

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

// Run the shared controllers against an isolated daemon. The pipe substitutes
// for each client's encrypted calls.
func TestLiveResourceMonitor(t *testing.T) {
	for _, client := range []string{"node", "dart"} {
		t.Run(client, func(t *testing.T) {
			callee, caller := setupManager(t)
			require.NoError(t, userd.NewDeskconn(false, t.TempDir()).Register(callee))
			screen, err := os.ReadFile(filepath.Join(os.Getenv("EXAMPLES"), "system.yaml"))
			require.NoError(t, err)
			require.NoError(t, registerManifest(caller, map[string]string{
				"app.yaml": `app: {id: processes, name: Processes}
api: {key_exchange: com.deskconn.example.key.exchange}
requires: [resource-monitor]
entry_screen: main
screens: [main.yaml]
uses: {system: io.meshine.system/1}
`, "main.yaml": "id: main\n" + string(screen),
			}))
			ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
			defer cancel()
			cmd := exec.CommandContext(ctx, "node", "integration/live.mjs")
			if client == "dart" {
				cmd = exec.CommandContext(ctx, "dart", "--packages=bindings/dart/.dart_tool/package_config.json", "integration/live.dart")
			}
			cmd.Dir = os.Getenv("RUNTIME_ROOT")
			cmd.Stderr = os.Stderr
			out, err := cmd.StdoutPipe()
			require.NoError(t, err)
			in, err := cmd.StdinPipe()
			require.NoError(t, err)
			require.NoError(t, cmd.Start())
			requests, replies := json.NewDecoder(out), json.NewEncoder(in)
			reads := 0
			for {
				var req struct {
					KeyExchange string
					Procedure   string
					Payload     any
					Shown       bool
				}
				if err := requests.Decode(&req); errors.Is(err, io.EOF) {
					break
				} else {
					require.NoError(t, err)
				}
				if req.Shown {
					// Disabling the provider ends access at the next poll.
					require.NoError(t, setApp(caller, "resource-monitor", false))
					continue
				}
				var result any
				if req.Procedure == common.ProcedureManifestGet {
					decode(t, caller.Call(req.Procedure).Args(req.Payload).Send(), &result)
				} else {
					require.Equal(t, common.ProcedureKeyExchange, req.KeyExchange)
					if req.Procedure == common.ProcedureProcessSnapshot {
						reads++
					}
					err = appCall(caller, req.Procedure, req.Payload, &result)
				}
				reply := map[string]any{"result": result}
				if err != nil {
					reply = map[string]any{"error": err.Error()}
				}
				require.NoError(t, replies.Encode(reply))
			}
			require.NoError(t, cmd.Wait())
			require.Equal(t, 1, reads)
		})
	}
}
