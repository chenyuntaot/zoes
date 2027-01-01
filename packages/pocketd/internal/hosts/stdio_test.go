package hosts

import (
	"net"
	"os"
	"path/filepath"
	"runtime"
	"sync/atomic"
	"testing"
	"time"
)

func TestStdioForwardConnectsToPocketdAndClosesOnStop(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("fake ssh is a shell script")
	}
	for _, test := range []struct {
		name   string
		target string
		owner  Owner
	}{
		{name: "remote Unix socket", target: "/home/dev/.zoes/pocketd.sock"},
		{name: "paired owner port", target: "127.0.0.1:4519", owner: Owner{Port: 4519, Token: "paired-token"}},
	} {
		t.Run(test.name, func(t *testing.T) {
			dir, err := os.MkdirTemp(socketBase(), "stdio")
			if err != nil {
				t.Fatal(err)
			}
			t.Cleanup(func() { os.RemoveAll(dir) })
			const ssh = `#!/bin/sh
set -eu
target=
while [ "$#" -gt 0 ]; do
    case "$1" in
        -L) exit 1 ;;
        -W) target="$2"; shift ;;
    esac
    shift
done
[ "$target" = "$TEST_TARGET" ]
IFS= read -r request
if [ -n "$TEST_TOKEN" ]; then
    case "$request" in *'"op":"auth"'*'"token":"'"$TEST_TOKEN"'"'*) ;; *) exit 1 ;; esac
    printf '%s\n' '{"ev":"ok"}'
    IFS= read -r request
fi
case "$request" in *'"op":"status"'*) ;; *) exit 1 ;; esac
printf '%s\n' '{"status":{"version":"stdio"}}'
`
			if err := os.WriteFile(filepath.Join(dir, "ssh"), []byte(ssh), 0o700); err != nil {
				t.Fatal(err)
			}
			m := &Manager{
				paths: Paths{Home: dir},
				env: func() []string {
					return []string{"PATH=" + dir, "TEST_TARGET=" + test.target, "TEST_TOKEN=" + test.owner.Token}
				},
			}
			h := addressHost(22, "dev", "")
			socket := m.paths.Socket(h.ID)
			var refused atomic.Bool
			stop, err := m.startStdioForward(t.Context(), h, Probe{Home: "/home/dev/", Dir: ".zoes"}, socket, test.owner, &refused)
			if err != nil {
				t.Fatal(err)
			}
			defer stop()
			st, err := status(socket, test.owner.Token, 5*time.Second)
			if err != nil || st.Version != "stdio" {
				t.Fatalf("SSH stdio did not reach pocketd: %+v %v", st, err)
			}
			stop()
			if conn, err := net.Dial("unix", socket); err == nil {
				conn.Close()
				t.Fatal("the socket still accepts connections after stopping the host")
			}
		})
	}
}
