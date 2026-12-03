# Contracts ahead of the pin

Contract files from kiff/tafs's `contracts/` that its main branch doesn't carry yet, so the pin in
`shared-pin.json` doesn't either. Each is copied byte for byte from the commit named here, and the
tests read it from this folder:

| File | kiff/tafs commit | Read by |
| --- | --- | --- |
| `kiff-offering-web.json` | `7b6dcc3` | `tafs-core/src/offering.rs` |
| `kiff-offering-web-billed-elsewhere.json` | `7b6dcc3` | `tafs-core/src/offering.rs` |
| `kiff-offering-web-no-plan.json` | `7b6dcc3` | `tafs-core/src/offering.rs` |
| `kiff-offering-none.json` | `7b6dcc3` | `tafs-core/src/offering.rs` |
| `tafs-ready.json` | `ed33488` | `tafs-core/src/ready.rs` |
| `tafs-ready-some.json` | `ed33488` | `tafs-core/src/ready.rs` |

Once kiff/tafs main carries them and the pin moves past that, the tests read them from
`shared/contracts/` and this folder goes.
