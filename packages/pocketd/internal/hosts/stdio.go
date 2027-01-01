package hosts

import (
	"context"
	"net"
	"strconv"
	"strings"
	"sync/atomic"

	"pocketd/internal/ops"
)

// Win32-OpenSSH can't listen on a native Windows Unix socket. Keep the socket
// in pocketd and use an SSH stdio forward for each connection to it.
func (m *Manager) startStdioForward(ctx context.Context, h Host, p Probe, local string, owner Owner, refused *atomic.Bool) (func(), error) {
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
	go m.serveStdioForward(ctx, h, listener, target, refused)
	return func() {
		cancel()
		listener.Close()
	}, nil
}

func (m *Manager) serveStdioForward(ctx context.Context, h Host, listener net.Listener, target string, refused *atomic.Bool) {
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
			cmd, err := m.command(ctx, argv)
			if err != nil {
				return
			}
			var stderr strings.Builder
			cmd.Stdin, cmd.Stdout, cmd.Stderr = conn, conn, &stderr
			if cmd.Run() != nil && refusesSocketForward(stderr.String()) {
				refused.Store(true)
			}
		}()
	}
}
