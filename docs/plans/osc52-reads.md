# Clipboard reads by terminal programs (OSC 52)

Status: **Implemented on the fork with a global opt-in.** Based on v0.23.1.

## Why reads are off

Commit `5e20f002` introduced the refusal alongside foreground copies on
2026-11-05. [Terminal documentation](../terminal.md#clipboard-osc-52) promises
that queries go unanswered. Unlike a keyboard paste, a query can come from
anything that prints terminal output. Focus alone does not mean the user meant
to send the contents of a password manager or another app to that host.

The [Mac changelog](https://www.superlogical.com/rex/changelog) describes
asking before an OSC 52 read and a setting to allow or deny it. The
[product principle](../../PRODUCT.md) favors parity with confirmation;
[the firm rules](../parity-rules.md) do not single out clipboard reads.
That supports proposing consent, not silently turning on reads.

## Transport experiment

On a disposable Rex 1.1.0-preview.2 server at API revisions 41 and 64,
a raw PTY's OSC 52 query arrived unchanged on the data stream, without a
control event or automatic reply. `terminal.clipboard_read` fetches an
existing server copy; it is unrelated. `terminal.write` delivered a synthetic
reply byte for byte, even after the intended wait interval. There is no
request ID or process-level expiry. Clients can only bound the risk of late
or duplicate replies, not eliminate it.

The [global setting](../terminal.md#clipboard-osc-52) defaults to Deny all.
Ghostty parses live queries; only a focused pane can request a text reply.
The worker rechecks the target and a 500 ms deadline before sending. It
never retries. Test with `scripts/terminal-selection-x11.py` on private X11.
