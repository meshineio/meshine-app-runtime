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
)

func TestRuntimeBundles(t *testing.T) {
	callee, caller := setupManager(t)
	daemon := userd.NewDeskconn(false, t.TempDir())
	require.NoError(t, daemon.Register(callee))
	for _, item := range []struct{ screen, alias string }{
		{"volume", "audio"}, {"directory", "files"}, {"sensor", "sensor"},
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
		require.NoError(t, setApp(caller, id, false))
		require.ErrorContains(t, caller.Call(common.ProcedureManifestGet).Args(id).Send().Err, "disabled")
	}
}
