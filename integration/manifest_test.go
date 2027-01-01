// This test is overlaid into Meshine's userd_test package by test-meshine.sh.
package userd_test

import (
	"context"
	"encoding/json"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"testing"
	"time"

	"github.com/stretchr/testify/require"
	"github.com/xconnio/deskconn/internal/common"
	xconnd "github.com/xconnio/deskconn/internal/connectivity"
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

// Run the actual adapters against an isolated daemon. The pipe substitutes for
// each client's session store and encrypted call, with only two reads allowed.
func TestLiveResourceMonitor(t *testing.T) {
	for _, client := range []string{"node", "dart"} {
		t.Run(client, func(t *testing.T) {
			router, listener, callee, err := xconnd.StartAppLayer(common.LocalRealm, filepath.Join(t.TempDir(), "app.sock"))
			require.NoError(t, err)
			defer router.Close()
			defer listener.Close()
			daemon := userd.NewDeskconn(false, t.TempDir())
			require.NoError(t, daemon.Register(callee))
			connect := func() *xconn.Session {
				s, err := connectAs(router, common.LocalRealm, "alice", common.RoleOwner)
				require.NoError(t, err)
				return s
			}
			caller := connect()
			defer func() { _ = caller.Close() }()
			screen, err := os.ReadFile(filepath.Join(os.Getenv("EXAMPLES"), "system.yaml"))
			require.NoError(t, err)
			require.NoError(t, registerManifest(caller, map[string]string{
				"app.yaml": `app: {id: runtime-system, name: Resource Monitor}
api: {key_exchange: com.deskconn.example.key.exchange}
entry_screen: main
screens: [main.yaml]
uses: {system: io.meshine.system/1}
`, "main.yaml": "id: main\n" + string(screen),
			}))
			ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
			defer cancel()
			root := filepath.Dir(filepath.Dir(os.Getenv("EXAMPLES")))
			cmd := exec.CommandContext(ctx, "node", "integration/live.mjs")
			cmd.Dir = filepath.Join(root, "web")
			if client == "dart" {
				cmd = exec.CommandContext(ctx, "dart", "integration/live.dart")
				cmd.Dir = filepath.Join(root, "packages/renderer-dart")
			}
			cmd.Stderr = os.Stderr
			out, err := cmd.StdoutPipe()
			require.NoError(t, err)
			in, err := cmd.StdinPipe()
			require.NoError(t, err)
			require.NoError(t, cmd.Start())
			defer func() {
				_ = in.Close()
				if cmd.ProcessState == nil {
					cancel()
					_ = cmd.Wait()
				}
			}()
			requests, replies := json.NewDecoder(out), json.NewEncoder(in)
			var req struct {
				Procedure string
				Args      []string
			}
			require.NoError(t, requests.Decode(&req))
			require.Equal(t, common.ProcedureManifestGet, req.Procedure)
			require.Equal(t, []string{"runtime-system"}, req.Args)
			var bundle map[string]any
			decode(t, caller.Call(req.Procedure).Args(req.Args[0]).Send(), &bundle)
			require.NoError(t, replies.Encode(bundle))
			for i, enabled := range []bool{true, false, true} {
				var read struct {
					Procedure string
					Args      common.ProcessListArgs
				}
				require.NoError(t, requests.Decode(&read))
				require.Equal(t, common.ProcedureProcessList, read.Procedure)
				require.Equal(t, common.ProcessListArgs{Limit: 20, Sort: common.ProcessSortMem}, read.Args)
				if i == 2 {
					require.NoError(t, caller.Close())
					caller = connect()
				}
				require.NoError(t, setApp(caller, "resource-monitor", enabled))
				var page struct {
					Total     int `json:"total"`
					Processes []struct {
						PID  int32  `json:"pid"`
						Name string `json:"name"`
						RSS  uint64 `json:"mem_rss"`
					} `json:"processes"`
				}
				err = appCall(caller, read.Procedure, read.Args, &page)
				if enabled {
					require.NoError(t, err)
					require.NotEmpty(t, page.Processes)
					require.NoError(t, replies.Encode(page))
				} else {
					require.Error(t, err)
					require.NoError(t, replies.Encode(nil))
				}
			}
			require.NoError(t, in.Close())
			require.NoError(t, cmd.Wait())
		})
	}
}
