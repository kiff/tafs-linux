# Words ahead of the pin

kiff/tafs's English for app 1.2's lines that its main branch doesn't carry yet, so the pin in
`shared-pin.json` doesn't either. Each file is copied byte for byte from the commit named here, and
`words::AHEAD`'s test checks every key the app lists, and its English, against them:

| File | kiff/tafs commit | Read by |
| --- | --- | --- |
| `en/plans.json` | `7214021` | `tafs-core/src/words.rs` |
| `en/ready.json` | `7214021` | `tafs-core/src/words.rs` |

Once kiff/tafs main carries them and the pin moves past that, the lines are the word book's and
this folder goes.
