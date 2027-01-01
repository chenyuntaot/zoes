package hosts

import (
	"context"
	"io"
	"net"
	"strconv"
	"strings"
	"sync/atomic"
	"time"

	"pocketd/internal/ops"
)

// Win32-OpenSSH can't listen on a native Windows Unix socket. Keep the socket
// in pocketd and use an SSH stdio forward for each connection to it.
func (m *Manager) startStdioForward(ctx context.Context, h Host, p Probe, local string, owner Owner, lastErr *atomic.Value) (func(), error) {
	target := remoteSocket(p.Home, p.Dir)
	if owner.valid() {
		target = net.JoinHostPort("127.0.0.1", strconv.Itoa(int(owner.Port)))
	}
	if len(local) > maxSocketPath || len(target) > maxSocketPath {
		return nil, &SSHError{FailPathTooLong}
	}
	listener, err := ops.Listen(local)
	if err != nil {
		return nil, err
	}
	ctx, cancel := context.WithCancel(ctx)
	go m.serveStdioForward(ctx, h, listener, target, lastErr)
	return func() {
		cancel()
		listener.Close()
	}, nil
}

func (m *Manager) serveStdioForward(ctx context.Context, h Host, listener net.Listener, target string, lastErr *atomic.Value) {
	argv := m.sshArgs(h, []string{"-o", "ClearAllForwardings=yes", "-W", target}, "")
	for {
		conn, err := listener.Accept()
		if err != nil {
			return
		}
		go func() {
			defer conn.Close()
			stop := context.AfterFunc(ctx, func() { conn.Close() })
			defer stop()
			ctx, cancel := context.WithCancel(ctx)
			defer cancel()
			cmd, err := m.command(ctx, argv)
			if err != nil {
				return
			}
			// With cmd.Stdin = conn, Wait would outlast ssh until the client hangs up, and the client would never see ssh end.
			stdin, err := cmd.StdinPipe()
			if err != nil {
				return
			}
			var stderr strings.Builder
			cmd.Stdout, cmd.Stderr = conn, &stderr
			if cmd.Start() != nil {
				return
			}
			go func() {
				io.Copy(stdin, conn)
				stdin.Close()
				// A pocketd that hangs never closes its end, and ssh would wait for it.
				time.AfterFunc(replyWithin, cancel)
			}()
			// Stored before conn closes, so whoever sees it close can read why. A clean end stores nothing: it may be
			// another connection's, and would hide the failure.
			if cmd.Wait() != nil && stderr.Len() > 0 {
				lastErr.Store(stderr.String())
			}
		}()
	}
}

// stdioFailure is why ssh -W never reached the host, or "" when it did and the host closed or refused the connection.
func stdioFailure(lastErr *atomic.Value) Failure {
	stderr, _ := lastErr.Load().(string)
	if stderr == "" || strings.Contains(stderr, "stdio forwarding failed") {
		return ""
	}
	return classify(stderr)
}
