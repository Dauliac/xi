# The `xi.agent/v1` Envelope

The machine-readable output contract. Reference: describes what exists, does
not instruct. For the commands that emit it, see
[CLI Reference: Agentic](cli.md#agentic).

Every `xi agent` subcommand writes one or more JSON envelopes to stdout. This
page specifies that envelope.

Xi's human-readable output is written for a person to read. Its exact bytes
are not a contract and change without notice. This envelope is the contract.

## Transport

One envelope is serialised as a single line of JSON, terminated by `\n`. A
command that emits several envelopes therefore produces valid JSON Lines
(JSONL): parse one object per line, and each line is complete on its own.

stdout carries envelopes and nothing else. Human-readable progress is written
to stderr, so redirecting stdout alone yields a clean stream.

## Members

| Member        | Type              | Always present | Description                                                 |
| ------------- | ----------------- | -------------- | ----------------------------------------------------------- |
| `schema`      | string            | yes            | Always the literal `xi.agent/v1`                            |
| `command`     | string            | yes            | Which invocation produced this envelope                     |
| `generated`   | string (RFC 3339) | yes            | When the envelope was produced, UTC                         |
| `duration_ms` | integer           | yes            | How long the invocation took, in milliseconds               |
| `data`        | object or `null`  | yes            | The payload, shaped by `command`. `null` on a hard failure  |
| `errors`      | array             | no             | Diagnostics. Omitted entirely when empty                    |
| `warnings`    | array             | no             | Diagnostics. Omitted entirely when empty                    |

Members appear in the order listed above.

`duration_ms` is the only envelope member spelled with an underscore.

Key conventions inside `data` depend on the payload. Most payloads are
structs whose keys are kebab-case, such as `entered-command` in the
`devshell` payload. The `validate --run` events documented below are the
exception: their keys are snake_case.

`errors` and `warnings` are omitted rather than emitted as `[]`. A consumer
must treat an absent member as an empty list.

### `command` values

For the seven subcommands below, `command` is the bare subcommand name:
`context`, `outputs`, `devshell`, `stage`, `manifest`, `validate`, `install`.
It does not include the `xi agent` prefix.

Other xi surfaces that adopt this envelope use their dotted argv path instead,
such as `develop.status`. Those values are distinct from the seven above, so a
consumer can switch on `command` without ambiguity.

## Outcomes

Three combinations of `data` and `errors` are produced:

| Outcome | `data`     | `errors`  | Meaning                                              |
| ------- | ---------- | --------- | ----------------------------------------------------- |
| Success | payload    | omitted   | The invocation completed                             |
| Partial | payload    | non-empty | A payload was produced, with diagnostics alongside it |
| Failure | `null`     | non-empty | No payload could be produced                         |

A consumer that checks only for the presence of `errors` will misread the
partial outcome. Check `data` for `null` to distinguish failure from partial
success.

## Diagnostic

Entries in `errors` and `warnings` share one shape:

| Field     | Type   | Always present | Description                           |
| --------- | ------ | -------------- | ------------------------------------- |
| `code`    | string | yes            | Stable identifier for the condition   |
| `message` | string | yes            | Human-readable description            |
| `source`  | string | no             | Where the condition arose             |
| `hint`    | string | no             | Suggested remedy                      |

`source` and `hint` are omitted when unset.

## Example

A successful envelope, formatted here for readability. On the wire it is one
line:

```json
{
  "schema": "xi.agent/v1",
  "command": "manifest",
  "generated": "2026-11-17T12:34:56.789Z",
  "duration_ms": 42,
  "data": {
    "root": "/home/you/project",
    "files": [
      { "path": "flake.nix", "kind": "flake-root" },
      { "path": "modules/web.nix", "imported-by": ["flake.nix"], "kind": "module" }
    ]
  }
}
```

Note `imported-by`, which is kebab-case, and which is omitted when empty.

A hard failure:

```json
{
  "schema": "xi.agent/v1",
  "command": "outputs",
  "generated": "2026-11-17T12:34:56.789Z",
  "duration_ms": 7,
  "data": null,
  "errors": [
    {
      "code": "workspace.not-a-flake",
      "message": "no flake.nix at /home/you/project"
    }
  ]
}
```

## The `validate --run` stream

Most subcommands emit exactly one envelope. `xi agent validate --run` is the
exception: it emits one envelope per validation event, all carrying
`"command": "validate"`.

Each event payload is discriminated by its `event` member:

| `event`    | Payload fields                                              |
| ---------- | ----------------------------------------------------------- |
| `started`  | `id`, `at` (RFC 3339)                                       |
| `progress` | `id`, `message`                                             |
| `finished` | `id`, `status`, `duration_ms`, `error` (omitted when unset) |
| `complete` | `total_ms`, `all_blocking_passed`                           |

These field names are snake_case, unlike the kebab-case keys used by the
other payloads. The `event` tag and the `status` value are kebab-case.

`status` is one of `passed`, `failed`, `skipped`, `blocked`.

A `complete` event is emitted last and carries the overall verdict in
`all_blocking_passed`. The process exit status reflects the same verdict, so a
consumer may use either.

Without `--run`, `xi agent validate` emits a single envelope containing the
plan rather than executing it.

## Versioning

The `schema` member carries a major version only. Within `xi.agent/v1`:

- New members may be added inside `data`.
- New `command` values may be introduced.
- Renaming or re-typing any of the five required members, or adding a second
  version member or a discriminator beside `command`, would require `v2`.

A consumer should ignore members it does not recognise.
