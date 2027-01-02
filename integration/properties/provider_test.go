// Overlaid onto Remote Control to exercise its encrypted handlers without hardware.
package remotecontrol_test

import (
	"bufio"
	"context"
	"encoding/json"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/jfreymuth/pulse/proto"
	"github.com/stretchr/testify/require"
	"gopkg.in/yaml.v3"

	remotecontrol "github.com/xconnio/remotecontrol-app"
)

func TestRuntimeProperty(t *testing.T) {
	for _, client := range []string{"node", "dart"} {
		t.Run(client, func(t *testing.T) {
			sessions := setupRouterAndConnectSessions(t, 2)
			device := &mixer{proto.ChannelVolumes{32768, 16384}}
			audio := remotecontrol.AudioForTest(device)
			r := remotecontrol.New(nil, nil, audio, true)
			require.NoError(t, r.Register(sessions[0]))

			ctx, cancel := context.WithTimeout(t.Context(), 30*time.Second)
			defer cancel()
			cmd := exec.CommandContext(ctx, "node", "integration/properties/client.mjs")
			if client == "dart" {
				cmd = exec.CommandContext(ctx, "dart", "--packages=bindings/dart/.dart_tool/package_config.json", "integration/properties/client.dart")
			}
			cmd.Dir = os.Getenv("RUNTIME_ROOT")
			cmd.Stderr = os.Stderr
			input, err := cmd.StdinPipe()
			require.NoError(t, err)
			output, err := cmd.StdoutPipe()
			require.NoError(t, err)
			require.NoError(t, cmd.Start())
			// This test host approves one provider on this isolated desktop.
			catalog, err := call(t, sessions[1], remotecontrol.ProcedureDescribe, nil)
			require.NoError(t, err)
			_, err = fmt.Fprintln(input, string(catalog))
			require.NoError(t, err)
			lines := bufio.NewScanner(output)
			for step := range 3 {
				require.True(t, lines.Scan())
				var request struct {
					Capability string
					Route      string
					Payload    any
				}
				require.NoError(t, json.Unmarshal(lines.Bytes(), &request))
				require.Equal(t, "audio-volume", request.Capability)
				require.Equal(t, remotecontrol.ProcedureVolumeProperty, request.Route)
				require.Equal(t, step == 0, request.Payload == nil)
				if step == 2 {
					// A second controller changes the device before the next write arrives.
					require.NoError(t, audio.SetVolume(25))
				}
				reply, err := call(t, sessions[1], request.Route, request.Payload)
				require.NoError(t, err)
				_, err = fmt.Fprintln(input, string(reply))
				require.NoError(t, err)
			}
			require.NoError(t, input.Close())
			require.False(t, lines.Scan())
			require.NoError(t, lines.Err())
			require.NoError(t, cmd.Wait())
			require.Equal(t, proto.ChannelVolumes{16384, 8192}, device.channels)
		})
	}
}

func TestRuntimeActions(t *testing.T) {
	sessions := setupRouterAndConnectSessions(t, 2)
	device := &mutingMixer{mixer: mixer{proto.ChannelVolumes{32768}}}
	r := remotecontrol.New(nil, nil, remotecontrol.AudioForTest(device), true)
	require.NoError(t, r.Register(sessions[0]))

	ctx, cancel := context.WithTimeout(t.Context(), 30*time.Second)
	defer cancel()
	cmd := exec.CommandContext(ctx, "node", "integration/properties/actions.mjs")
	cmd.Dir = os.Getenv("RUNTIME_ROOT")
	cmd.Stderr = os.Stderr
	input, err := cmd.StdinPipe()
	require.NoError(t, err)
	output, err := cmd.StdoutPipe()
	require.NoError(t, err)
	require.NoError(t, cmd.Start())
	var actions []string
	lines := bufio.NewScanner(output)
	for lines.Scan() {
		var request struct {
			Route   string
			Payload any
		}
		require.NoError(t, json.Unmarshal(lines.Bytes(), &request))
		reply, err := call(t, sessions[1], request.Route, request.Payload)
		require.NoError(t, err)
		if strings.HasSuffix(request.Route, ".method") {
			actions = append(actions, request.Route)
			require.Equal(t, len(actions) == 1, device.muted)
		}
		if len(reply) == 0 {
			reply = []byte("null")
		}
		_, err = fmt.Fprintln(input, string(reply))
		require.NoError(t, err)
	}
	require.NoError(t, cmd.Wait())
	require.Equal(t, []string{remotecontrol.ProcedureMuteMethod, remotecontrol.ProcedureUnmuteMethod}, actions)
}

func TestRuntimeSample(t *testing.T) {
	sessions := setupRouterAndConnectSessions(t, 2)
	device := &mutingMixer{mixer: mixer{proto.ChannelVolumes{32768}}}
	r := remotecontrol.New(nil, nil, remotecontrol.AudioForTest(device), true)
	require.NoError(t, r.Register(sessions[0]))

	root := os.Getenv("RUNTIME_ROOT")
	read := func(name string) (value map[string]any) {
		data, err := os.ReadFile(filepath.Join(root, "examples/remote-control", name))
		require.NoError(t, err)
		require.NoError(t, yaml.Unmarshal(data, &value))
		return value
	}
	app := read("app.yaml")
	app["screens"] = map[string]any{"home": read("screens/home.yaml")}
	manifest, err := json.Marshal(app)
	require.NoError(t, err)

	ctx, cancel := context.WithTimeout(t.Context(), 30*time.Second)
	defer cancel()
	cmd := exec.CommandContext(ctx, "node", "integration/properties/sample.mjs")
	cmd.Dir = root
	cmd.Stderr = os.Stderr
	input, err := cmd.StdinPipe()
	require.NoError(t, err)
	output, err := cmd.StdoutPipe()
	require.NoError(t, err)
	require.NoError(t, cmd.Start())
	_, err = fmt.Fprintln(input, string(manifest))
	require.NoError(t, err)
	lines := bufio.NewScanner(output)
	for lines.Scan() {
		var request struct {
			Route   string
			Payload any
		}
		require.NoError(t, json.Unmarshal(lines.Bytes(), &request))
		reply, err := call(t, sessions[1], request.Route, request.Payload)
		require.NoError(t, err)
		_, err = fmt.Fprintln(input, string(reply))
		require.NoError(t, err)
	}
	require.NoError(t, cmd.Wait())
	require.True(t, device.muted)
}
