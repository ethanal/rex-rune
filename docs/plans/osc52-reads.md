# Clipboard reads by terminal programs (OSC 52)

Status: **Research only, based on v0.23.1.** No change to clipboard access.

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

## First experiment, before adding settings

`terminal.clipboard_read` in `vendor/rexrs/src/api/generated/terminal.rs`
fetches a copy already stored **on the server**. It cannot answer a program
asking for the desktop clipboard. Keep that path and its tests intact.

On a disposable server, have a raw-mode test program issue an OSC 52 `c;?`
query. Observe both control events and live pane data, then test a fixed
synthetic reply without touching the desktop clipboard. Check for a server
reply, duplicate delivery with two clients, and replay on reconnect. Verify
that a late reply cannot become shell input after the program stops waiting.
If no safe request and reply path exists, document the required server support
rather than simulating a user paste.

## Proposed checks if the experiment succeeds

- Ask first, with Deny focused and the destination host identified by the
  client. Only local user input can consent. Scope remembered Allow to a saved
  host, invalidate it on endpoint changes, and support explicit Deny.
- Accept only live requests from the focused visible pane. Bind consent to
  the host, session, pane instance and connection and stream generations.
  Recheck after the asynchronous read. Drop pending work on blur, target
  change, timeout, restore or reconnect. Never retry.
- Test with a fake clipboard: refusal must not read it, approval returns
  bounded text once, and neither logs nor recordings contain the reply.
  Cover fragmented queries, prompt floods, stale approvals and ordinary
  keyboard paste and OSC 52 copies separately.
